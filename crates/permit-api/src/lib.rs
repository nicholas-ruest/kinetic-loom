#![forbid(unsafe_code)]

use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, State},
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use permit_core::{
    Project, RunResult, Trace, aggregate_run, deterministic_draws, proposal_distribution,
    validate_project,
};
use permit_engines::{EngineError, evaluate_draws_with_deadline, validate_engines_with_deadline};
#[cfg(test)]
use permit_engines::{evaluate_draws, validate_engines};
use rusqlite::{Connection, OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{
    path::Path,
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};
use tower_http::{
    services::{ServeDir, ServeFile},
    trace::TraceLayer,
};

#[derive(Clone)]
pub struct AppState {
    db: Arc<Mutex<Connection>>,
}

const MAX_RETAINED_RUNS: usize = 100;
const MAX_ENGINE_WALL_TIME: Duration = Duration::from_secs(10);
const ENGINE_SHUTDOWN_GRACE: Duration = Duration::from_millis(250);

impl AppState {
    pub fn open(path: impl AsRef<Path>) -> anyhow::Result<Self> {
        let connection = Connection::open(path)?;
        Self::from_connection(connection)
    }

    pub fn in_memory() -> anyhow::Result<Self> {
        Self::from_connection(Connection::open_in_memory()?)
    }

    fn from_connection(connection: Connection) -> anyhow::Result<Self> {
        connection.execute_batch(
            "PRAGMA journal_mode = WAL;
             PRAGMA foreign_keys = ON;
             CREATE TABLE IF NOT EXISTS project_state (
               singleton INTEGER PRIMARY KEY CHECK (singleton = 1),
               schema_version INTEGER NOT NULL,
               project_json TEXT NOT NULL,
               accepted_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );
             CREATE TABLE IF NOT EXISTS runs (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               project_hash TEXT NOT NULL,
               run_json TEXT NOT NULL,
               created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
             );",
        )?;
        Ok(Self {
            db: Arc::new(Mutex::new(connection)),
        })
    }

    fn project(&self) -> Result<Option<Project>, ApiError> {
        let connection = self
            .db
            .lock()
            .map_err(|_| ApiError::internal("database lock poisoned"))?;
        let json: Option<String> = connection
            .query_row(
                "SELECT project_json FROM project_state WHERE singleton = 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(ApiError::database)?;
        json.map(|value| serde_json::from_str(&value).map_err(ApiError::database))
            .transpose()
    }

    fn save_project(&self, project: &Project) -> Result<(), ApiError> {
        let json = serde_json::to_string(project).map_err(ApiError::database)?;
        let mut connection = self
            .db
            .lock()
            .map_err(|_| ApiError::internal("database lock poisoned"))?;
        let transaction = connection.transaction().map_err(ApiError::database)?;
        transaction
            .execute(
                "INSERT INTO project_state(singleton, schema_version, project_json)
                 VALUES(1, ?1, ?2)
                 ON CONFLICT(singleton) DO UPDATE SET
                   schema_version = excluded.schema_version,
                   project_json = excluded.project_json,
                   accepted_at = CURRENT_TIMESTAMP",
                params![project.schema_version, json],
            )
            .map_err(ApiError::database)?;
        transaction.commit().map_err(ApiError::database)
    }

    fn save_run(&self, run: &RunResult) -> Result<(), ApiError> {
        let json = serde_json::to_string(run).map_err(ApiError::database)?;
        let mut connection = self
            .db
            .lock()
            .map_err(|_| ApiError::internal("database lock poisoned"))?;
        let transaction = connection.transaction().map_err(ApiError::database)?;
        transaction
            .execute(
                "INSERT INTO runs(project_hash, run_json) VALUES(?1, ?2)",
                params![run.project_hash, json],
            )
            .map_err(ApiError::database)?;
        transaction
            .execute(
                "DELETE FROM runs WHERE id NOT IN (
                   SELECT id FROM runs ORDER BY id DESC LIMIT ?1
                 )",
                params![MAX_RETAINED_RUNS as i64],
            )
            .map_err(ApiError::database)?;
        transaction.commit().map_err(ApiError::database)
    }

    fn latest_run(&self) -> Result<Option<RunResult>, ApiError> {
        let connection = self
            .db
            .lock()
            .map_err(|_| ApiError::internal("database lock poisoned"))?;
        let json: Option<String> = connection
            .query_row(
                "SELECT run_json FROM runs ORDER BY id DESC LIMIT 1",
                [],
                |row| row.get(0),
            )
            .optional()
            .map_err(ApiError::database)?;
        json.map(|value| serde_json::from_str(&value).map_err(ApiError::database))
            .transpose()
    }
}

#[derive(Debug, Serialize)]
pub struct ApiErrorBody {
    pub code: &'static str,
    pub message: String,
    pub recovery: &'static str,
}

#[derive(Debug)]
pub struct ApiError {
    status: StatusCode,
    body: ApiErrorBody,
}

impl ApiError {
    fn invalid(code: &'static str, message: impl ToString) -> Self {
        Self {
            status: StatusCode::UNPROCESSABLE_ENTITY,
            body: ApiErrorBody {
                code,
                message: message.to_string(),
                recovery: "Correct the rejected input; the last accepted project is unchanged.",
            },
        }
    }

    fn internal(message: impl ToString) -> Self {
        Self {
            status: StatusCode::INTERNAL_SERVER_ERROR,
            body: ApiErrorBody {
                code: "internal_error",
                message: message.to_string(),
                recovery: "Retry once. If the problem persists, preserve the database and inspect server logs.",
            },
        }
    }

    fn database(error: impl ToString) -> Self {
        Self::internal(format!(
            "durable-state operation failed: {}",
            error.to_string()
        ))
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        (self.status, Json(self.body)).into_response()
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RunRequest {
    pub seed: u64,
    pub sample_size: usize,
}

#[derive(Debug, Serialize)]
pub struct Health {
    pub status: &'static str,
    pub schema_version: u32,
}

pub fn router(state: AppState, frontend_dir: impl AsRef<Path>) -> Router {
    let frontend = frontend_dir.as_ref().to_path_buf();
    let static_files =
        ServeDir::new(&frontend).not_found_service(ServeFile::new(frontend.join("index.html")));
    Router::new()
        .route("/api/health", get(health))
        .route("/api/contract", get(contract))
        .route("/api/demo", get(demo))
        .route("/api/project", get(get_project).put(put_project))
        .route("/api/run", post(run_comparison))
        .route("/api/runs/latest", get(get_latest_run))
        .route("/api/export", get(export_project))
        .route("/api/import", post(import_project))
        .fallback_service(static_files)
        .layer(DefaultBodyLimit::max(1_048_576))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

async fn health() -> Json<Health> {
    Json(Health {
        status: "ok",
        schema_version: 1,
    })
}

async fn contract() -> impl IntoResponse {
    (
        [(header::CONTENT_TYPE, "application/json; charset=utf-8")],
        include_str!("../openapi.json"),
    )
}

async fn demo() -> Json<Project> {
    Json(demo_project())
}

async fn get_project(State(state): State<AppState>) -> Result<Json<Option<Project>>, ApiError> {
    Ok(Json(state.project()?))
}

async fn put_project(
    State(state): State<AppState>,
    Json(project): Json<Project>,
) -> Result<Json<Project>, ApiError> {
    validate_and_save_async(&state, project).await
}

async fn import_project(
    State(state): State<AppState>,
    Json(project): Json<Project>,
) -> Result<Json<Project>, ApiError> {
    validate_and_save_async(&state, project).await
}

async fn validate_and_save_async(
    state: &AppState,
    project: Project,
) -> Result<Json<Project>, ApiError> {
    validate_project(&project).map_err(|error| ApiError::invalid("project_invalid", error))?;
    let candidate = project.clone();
    let deadline = Instant::now() + MAX_ENGINE_WALL_TIME;
    let validation = tokio::time::timeout(
        MAX_ENGINE_WALL_TIME + ENGINE_SHUTDOWN_GRACE,
        tokio::task::spawn_blocking(move || validate_engines_with_deadline(&candidate, deadline)),
    )
    .await
    .map_err(|_| {
        ApiError::invalid(
            "engine_timeout",
            "Policy validation exceeded the 10-second request budget",
        )
    })?
    .map_err(|error| ApiError::internal(format!("engine worker failed: {error}")))?;
    validation.map_err(engine_error)?;
    state.save_project(&project)?;
    Ok(Json(project))
}

#[cfg(test)]
fn validate_and_save(state: &AppState, project: Project) -> Result<Json<Project>, ApiError> {
    validate_project(&project).map_err(|error| ApiError::invalid("project_invalid", error))?;
    validate_engines(&project).map_err(|error| ApiError::invalid("engine_rejected", error))?;
    state.save_project(&project)?;
    Ok(Json(project))
}

async fn export_project(State(state): State<AppState>) -> Result<Json<Project>, ApiError> {
    state
        .project()?
        .map(Json)
        .ok_or_else(|| ApiError::invalid("project_missing", "No accepted project exists"))
}

async fn run_comparison(
    State(state): State<AppState>,
    Json(request): Json<RunRequest>,
) -> Result<Json<RunResult>, ApiError> {
    let project = state
        .project()?
        .ok_or_else(|| ApiError::invalid("project_missing", "Save a project before running"))?;
    let proposal = proposal_distribution(&project);
    let draws = deterministic_draws(&proposal, request.sample_size, request.seed)
        .map_err(|error| ApiError::invalid("run_invalid", error))?;
    let candidate = project.clone();
    let deadline = Instant::now() + MAX_ENGINE_WALL_TIME;
    let samples = tokio::time::timeout(
        MAX_ENGINE_WALL_TIME + ENGINE_SHUTDOWN_GRACE,
        tokio::task::spawn_blocking(move || {
            evaluate_draws_with_deadline(&candidate, &draws, deadline)
        }),
    )
    .await
    .map_err(|_| {
        ApiError::invalid(
            "engine_timeout",
            "Policy comparison exceeded the 10-second request budget",
        )
    })?
    .map_err(|error| ApiError::internal(format!("engine worker failed: {error}")))?
    .map_err(engine_error)?;
    let result = aggregate_run(&project, request.seed, request.sample_size, samples);
    state.save_run(&result)?;
    Ok(Json(result))
}

fn engine_error(error: EngineError) -> ApiError {
    if matches!(error, EngineError::DeadlineExceeded) {
        ApiError::invalid(
            "engine_timeout",
            "Policy evaluation exceeded the 10-second cooperative deadline",
        )
    } else {
        ApiError::invalid("engine_rejected", error)
    }
}

async fn get_latest_run(
    State(state): State<AppState>,
) -> Result<Json<Option<RunResult>>, ApiError> {
    Ok(Json(state.latest_run()?))
}

pub fn demo_project() -> Project {
    let traces = [
        ("alice-read", "alice", "read", 0.70, 1.0),
        ("alice-write", "alice", "write", 0.20, 2.0),
        ("bob-write", "bob", "write", 0.08, 6.0),
        ("bob-read-rare", "bob", "read", 0.02, 20.0),
    ]
    .into_iter()
    .map(|(id, user, action, probability, risk)| Trace {
        id: id.to_string(),
        principal: format!("User::\"{user}\""),
        action: format!("Action::\"{action}\""),
        resource: "Document::\"quarterly-plan\"".to_string(),
        context: serde_json::json!({"tenant": "acme"}),
        target_probability: probability,
        risk_score: risk,
        proposal_probability: None,
        provenance: permit_core::Provenance::Synthetic,
    })
    .collect();
    Project {
        schema_version: 1,
        name: "Acme policy migration rehearsal".to_string(),
        cedar_policy: r#"permit(
    principal == User::"alice",
    action == Action::"read",
    resource
);
"#
        .to_string(),
        rego_policy: r#"package permitmirror
default allow := false
allow if {
  input.action == "Action::\"read\""
  input.principal in {"User::\"alice\"", "User::\"bob\""}
}
"#
        .to_string(),
        rego_query: "data.permitmirror.allow".to_string(),
        entities_json: "[]".to_string(),
        traces,
        epsilon: 0.55,
        min_ess_ratio: 0.20,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use axum::{
        body::{Body, to_bytes},
        http::Request,
    };
    use tower::ServiceExt;

    fn contract_json() -> serde_json::Value {
        serde_json::from_str(include_str!("../openapi.json")).unwrap()
    }

    fn assert_required_fields(schema: &str, value: &serde_json::Value) {
        let contract = contract_json();
        let definition = &contract["components"]["schemas"][schema];
        assert_eq!(definition["additionalProperties"], false);
        let object = value.as_object().expect("response must be an object");
        for required in definition["required"].as_array().unwrap() {
            let field = required.as_str().unwrap();
            assert!(
                object.contains_key(field),
                "{schema} response omitted {field}"
            );
        }
        for field in object.keys() {
            assert!(
                definition["properties"].get(field).is_some(),
                "{schema} response added undocumented {field}"
            );
        }
    }

    #[test]
    fn invalid_update_does_not_replace_accepted_state() {
        let state = AppState::in_memory().unwrap();
        let accepted = demo_project();
        let _ = validate_and_save(&state, accepted.clone()).unwrap();
        let mut invalid = accepted.clone();
        invalid.cedar_policy = "permit(".to_string();
        assert!(validate_and_save(&state, invalid).is_err());
        assert_eq!(state.project().unwrap(), Some(accepted));
    }

    #[test]
    fn invalid_second_trace_does_not_replace_accepted_state() {
        let state = AppState::in_memory().unwrap();
        let accepted = demo_project();
        let _ = validate_and_save(&state, accepted.clone()).unwrap();
        let mut invalid = accepted.clone();
        invalid.traces[1].principal = "not-a-cedar-entity".to_string();
        assert!(validate_and_save(&state, invalid).is_err());
        assert_eq!(state.project().unwrap(), Some(accepted));
    }

    #[test]
    fn file_backed_database_survives_a_real_reopen() {
        let path = std::env::temp_dir().join(format!(
            "permit-mirror-restart-{}-{}.sqlite",
            std::process::id(),
            std::thread::current().name().unwrap_or("test")
        ));
        let project = demo_project();
        {
            let state = AppState::open(&path).unwrap();
            let _ = validate_and_save(&state, project.clone()).unwrap();
        }
        let reopened = AppState::open(&path).unwrap();
        assert_eq!(reopened.project().unwrap(), Some(project));
        drop(reopened);
        let _ = std::fs::remove_file(path);
    }

    #[test]
    fn retained_runs_are_bounded() {
        let state = AppState::in_memory().unwrap();
        for seed in 0..105 {
            state
                .save_run(&RunResult {
                    schema_version: 1,
                    project_hash: "bounded".to_string(),
                    seed,
                    sample_size: 1,
                    weighted_mismatch_rate: 0.0,
                    raw_mismatch_count: 0,
                    effective_sample_size: 1.0,
                    ess_ratio: 1.0,
                    coverage_state: permit_core::CoverageState::Qualified,
                    coverage_reasons: Vec::new(),
                    samples: Vec::new(),
                })
                .unwrap();
        }
        let connection = state.db.lock().unwrap();
        let count: i64 = connection
            .query_row("SELECT COUNT(*) FROM runs", [], |row| row.get(0))
            .unwrap();
        assert_eq!(count, MAX_RETAINED_RUNS as i64);
    }

    #[test]
    fn database_round_trip_is_exact() {
        let state = AppState::in_memory().unwrap();
        let project = demo_project();
        let _ = validate_and_save(&state, project.clone()).unwrap();
        assert_eq!(state.project().unwrap(), Some(project));
    }

    #[test]
    fn contract_matches_rust_project_and_run_responses() {
        let project = demo_project();
        let project_json = serde_json::to_value(&project).unwrap();
        assert_required_fields("Project", &project_json);
        for trace in project_json["traces"].as_array().unwrap() {
            assert_required_fields("Trace", trace);
        }
        let proposal = proposal_distribution(&project);
        let draws = deterministic_draws(&proposal, 8, 42).unwrap();
        let samples = evaluate_draws(&project, &draws).unwrap();
        let run = aggregate_run(&project, 42, 8, samples);
        let run_json = serde_json::to_value(run).unwrap();
        assert_required_fields("RunResult", &run_json);
        for sample in run_json["samples"].as_array().unwrap() {
            assert_required_fields("EvaluatedTrace", sample);
            assert_required_fields("EngineDecision", &sample["cedar"]);
            assert_required_fields("EngineDecision", &sample["rego"]);
        }
        let contract = contract_json();
        assert!(contract["paths"].get("/api/contract").is_some());
        assert_eq!(
            contract["components"]["schemas"]["Project"]["properties"]["schema_version"]["const"],
            1
        );
    }

    #[test]
    fn project_deserialization_denies_unknown_fields_and_wrong_version() {
        let mut unknown = serde_json::to_value(demo_project()).unwrap();
        unknown["surprise"] = serde_json::json!(true);
        assert!(serde_json::from_value::<Project>(unknown).is_err());
        let mut wrong = demo_project();
        wrong.schema_version = 2;
        assert!(matches!(
            validate_project(&wrong),
            Err(permit_core::ValidationError::UnsupportedSchemaVersion)
        ));
    }

    #[tokio::test]
    async fn contract_endpoint_serves_the_checked_document() {
        let app = router(AppState::in_memory().unwrap(), std::env::temp_dir());
        let response = app
            .oneshot(
                Request::builder()
                    .uri("/api/contract")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
        let body = to_bytes(response.into_body(), 1_048_576).await.unwrap();
        let served: serde_json::Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(served, contract_json());
    }

    #[tokio::test]
    async fn import_then_export_round_trips_exactly_over_http() {
        let app = router(AppState::in_memory().unwrap(), std::env::temp_dir());
        let project = demo_project();
        let import = app
            .clone()
            .oneshot(
                Request::builder()
                    .method("POST")
                    .uri("/api/import")
                    .header("content-type", "application/json")
                    .body(Body::from(serde_json::to_vec(&project).unwrap()))
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(import.status(), StatusCode::OK);

        let export = app
            .oneshot(
                Request::builder()
                    .uri("/api/export")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(export.status(), StatusCode::OK);
        let body = to_bytes(export.into_body(), 1_048_576).await.unwrap();
        let exported: Project = serde_json::from_slice(&body).unwrap();
        assert_eq!(exported, project);
    }
}
