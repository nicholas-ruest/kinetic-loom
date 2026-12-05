#![forbid(unsafe_code)]

use cedar_policy::{Authorizer, Context, Decision, Entities, EntityUid, PolicySet, Request};
use permit_core::{EngineDecision, EvaluatedTrace, Project, Trace, proposal_distribution};
use regorus::Engine;
use regorus::utils::limits::ExecutionTimerConfig;
use std::{
    num::NonZeroU32,
    str::FromStr,
    time::{Duration, Instant},
};
use thiserror::Error;

#[derive(Debug, Error)]
pub enum EngineError {
    #[error("Cedar policy rejected: {0}")]
    CedarPolicy(String),
    #[error("Cedar entities rejected: {0}")]
    CedarEntities(String),
    #[error("Cedar request rejected for trace {trace_id}: {message}")]
    CedarRequest { trace_id: String, message: String },
    #[error("Cedar evaluation error for trace {trace_id}: {message}")]
    CedarEvaluation { trace_id: String, message: String },
    #[error("Rego policy rejected: {0}")]
    RegoPolicy(String),
    #[error("Rego input rejected for trace {trace_id}: {message}")]
    RegoInput { trace_id: String, message: String },
    #[error("Rego query rejected for trace {trace_id}: {message}")]
    RegoQuery { trace_id: String, message: String },
    #[error("trace {trace_id} has a target/proposal support gap")]
    SupportGap { trace_id: String },
    #[error("policy evaluation exceeded its cooperative deadline")]
    DeadlineExceeded,
}

struct CompiledProject {
    cedar: PolicySet,
    entities: Entities,
    rego: Engine,
}

pub fn validate_engines(project: &Project) -> Result<(), EngineError> {
    validate_engines_checked(project, || false)
}

pub fn validate_engines_with_deadline(
    project: &Project,
    deadline: Instant,
) -> Result<(), EngineError> {
    validate_engines_checked(project, || Instant::now() >= deadline)
}

fn validate_engines_checked<F>(
    project: &Project,
    mut deadline_exceeded: F,
) -> Result<(), EngineError>
where
    F: FnMut() -> bool,
{
    check_deadline(&mut deadline_exceeded)?;
    let mut compiled = compile(project)?;
    check_deadline(&mut deadline_exceeded)?;
    for trace in &project.traces {
        check_deadline(&mut deadline_exceeded)?;
        let _ = evaluate_cedar(&compiled.cedar, &compiled.entities, trace)?;
        check_deadline(&mut deadline_exceeded)?;
        let _ = evaluate_rego(&mut compiled.rego, &project.rego_query, trace)?;
        check_deadline(&mut deadline_exceeded)?;
    }
    Ok(())
}

pub fn evaluate_draws(
    project: &Project,
    draws: &[usize],
) -> Result<Vec<EvaluatedTrace>, EngineError> {
    evaluate_draws_checked(project, draws, || false)
}

pub fn evaluate_draws_with_deadline(
    project: &Project,
    draws: &[usize],
    deadline: Instant,
) -> Result<Vec<EvaluatedTrace>, EngineError> {
    evaluate_draws_checked(project, draws, || Instant::now() >= deadline)
}

fn evaluate_draws_checked<F>(
    project: &Project,
    draws: &[usize],
    mut deadline_exceeded: F,
) -> Result<Vec<EvaluatedTrace>, EngineError>
where
    F: FnMut() -> bool,
{
    check_deadline(&mut deadline_exceeded)?;
    let mut compiled = compile(project)?;
    check_deadline(&mut deadline_exceeded)?;
    let proposal = proposal_distribution(project);
    let mut evaluated = Vec::with_capacity(draws.len());
    for index in draws {
        check_deadline(&mut deadline_exceeded)?;
        let trace = &project.traces[*index];
        let q = proposal[*index];
        if q <= 0.0 && trace.target_probability > 0.0 {
            return Err(EngineError::SupportGap {
                trace_id: trace.id.clone(),
            });
        }
        let cedar = evaluate_cedar(&compiled.cedar, &compiled.entities, trace)?;
        check_deadline(&mut deadline_exceeded)?;
        let rego = evaluate_rego(&mut compiled.rego, &project.rego_query, trace)?;
        check_deadline(&mut deadline_exceeded)?;
        evaluated.push(EvaluatedTrace {
            trace_id: trace.id.clone(),
            mismatch: cedar.allow != rego.allow,
            cedar,
            rego,
            target_probability: trace.target_probability,
            proposal_probability: q,
            importance_weight: trace.target_probability / q,
            provenance: trace.provenance.clone(),
        });
    }
    Ok(evaluated)
}

fn check_deadline<F>(deadline_exceeded: &mut F) -> Result<(), EngineError>
where
    F: FnMut() -> bool,
{
    if deadline_exceeded() {
        Err(EngineError::DeadlineExceeded)
    } else {
        Ok(())
    }
}

fn compile(project: &Project) -> Result<CompiledProject, EngineError> {
    let cedar = PolicySet::from_str(&project.cedar_policy)
        .map_err(|error| EngineError::CedarPolicy(error.to_string()))?;
    let entities = Entities::from_json_str(&project.entities_json, None)
        .map_err(|error| EngineError::CedarEntities(error.to_string()))?;
    let mut rego = Engine::new();
    rego.set_execution_timer_config(ExecutionTimerConfig {
        limit: Duration::from_millis(25),
        check_interval: NonZeroU32::new(256).expect("256 is non-zero"),
    });
    rego.add_policy(
        "permit-mirror.rego".to_string(),
        project.rego_policy.clone(),
    )
    .map_err(|error| EngineError::RegoPolicy(error.to_string()))?;
    Ok(CompiledProject {
        cedar,
        entities,
        rego,
    })
}

fn evaluate_cedar(
    policies: &PolicySet,
    entities: &Entities,
    trace: &Trace,
) -> Result<EngineDecision, EngineError> {
    let principal =
        EntityUid::from_str(&trace.principal).map_err(|error| EngineError::CedarRequest {
            trace_id: trace.id.clone(),
            message: error.to_string(),
        })?;
    let action = EntityUid::from_str(&trace.action).map_err(|error| EngineError::CedarRequest {
        trace_id: trace.id.clone(),
        message: error.to_string(),
    })?;
    let resource =
        EntityUid::from_str(&trace.resource).map_err(|error| EngineError::CedarRequest {
            trace_id: trace.id.clone(),
            message: error.to_string(),
        })?;
    let context = Context::from_json_value(trace.context.clone(), None).map_err(|error| {
        EngineError::CedarRequest {
            trace_id: trace.id.clone(),
            message: error.to_string(),
        }
    })?;
    let request = Request::new(principal, action, resource, context, None).map_err(|error| {
        EngineError::CedarRequest {
            trace_id: trace.id.clone(),
            message: error.to_string(),
        }
    })?;
    let response = Authorizer::new().is_authorized(&request, policies, entities);
    let errors: Vec<String> = response
        .diagnostics()
        .errors()
        .map(ToString::to_string)
        .collect();
    if !errors.is_empty() {
        return Err(EngineError::CedarEvaluation {
            trace_id: trace.id.clone(),
            message: errors.join("; "),
        });
    }
    let mut reasons: Vec<String> = response
        .diagnostics()
        .reason()
        .map(ToString::to_string)
        .collect();
    reasons.sort();
    Ok(EngineDecision {
        allow: response.decision() == Decision::Allow,
        reasons,
    })
}

fn evaluate_rego(
    engine: &mut Engine,
    query: &str,
    trace: &Trace,
) -> Result<EngineDecision, EngineError> {
    let input = serde_json::json!({
        "principal": trace.principal,
        "action": trace.action,
        "resource": trace.resource,
        "context": trace.context,
    });
    engine
        .set_input_json(&input.to_string())
        .map_err(|error| EngineError::RegoInput {
            trace_id: trace.id.clone(),
            message: error.to_string(),
        })?;
    let allow = engine
        .eval_bool_query(query.to_string(), false)
        .map_err(|error| EngineError::RegoQuery {
            trace_id: trace.id.clone(),
            message: error.to_string(),
        })?;
    Ok(EngineDecision {
        allow,
        reasons: vec![query.to_string()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use permit_core::{Project, Provenance, Trace};

    fn project() -> Project {
        Project {
            schema_version: 1,
            name: "integration".to_string(),
            cedar_policy:
                r#"permit(principal == User::"alice", action == Action::"read", resource);"#
                    .to_string(),
            rego_policy: r#"package permitmirror
default allow := false
allow if {
  input.principal == "User::\"alice\""
  input.action == "Action::\"read\""
}
"#
            .to_string(),
            rego_query: "data.permitmirror.allow".to_string(),
            entities_json: "[]".to_string(),
            traces: vec![Trace {
                id: "allow".to_string(),
                principal: "User::\"alice\"".to_string(),
                action: "Action::\"read\"".to_string(),
                resource: "Document::\"one\"".to_string(),
                context: serde_json::json!({}),
                target_probability: 1.0,
                risk_score: 1.0,
                proposal_probability: None,
                provenance: Provenance::Synthetic,
            }],
            epsilon: 0.2,
            min_ess_ratio: 0.1,
        }
    }

    #[test]
    fn both_real_engines_allow() {
        let project = project();
        validate_engines(&project).unwrap();
        let evaluated = evaluate_draws(&project, &[0]).unwrap();
        assert!(evaluated[0].cedar.allow);
        assert!(evaluated[0].rego.allow);
        assert!(!evaluated[0].mismatch);
    }

    #[test]
    fn cedar_rejects_malformed_policy() {
        let mut project = project();
        project.cedar_policy = "permit(".to_string();
        assert!(matches!(
            validate_engines(&project),
            Err(EngineError::CedarPolicy(_))
        ));
    }

    #[test]
    fn rego_rejects_non_boolean_decision() {
        let mut project = project();
        project.rego_policy = "package permitmirror\nallow := 7".to_string();
        assert!(matches!(
            validate_engines(&project),
            Err(EngineError::RegoQuery { .. })
        ));
    }

    #[test]
    fn cooperative_deadline_stops_inside_draw_evaluation() {
        let project = project();
        let mut checks = 0;
        let error = evaluate_draws_checked(&project, &[0, 0], || {
            checks += 1;
            checks >= 4
        })
        .unwrap_err();

        assert!(matches!(error, EngineError::DeadlineExceeded));
        assert_eq!(checks, 4);
    }

    #[test]
    fn explicit_support_gap_is_rejected_before_policy_decisions() {
        let mut project = project();
        project.traces.push(Trace {
            id: "gap".to_string(),
            principal: "User::\"bob\"".to_string(),
            action: "Action::\"write\"".to_string(),
            resource: "Document::\"one\"".to_string(),
            context: serde_json::json!({}),
            target_probability: 0.1,
            risk_score: 1.0,
            proposal_probability: Some(0.0),
            provenance: Provenance::Synthetic,
        });
        project.traces[0].target_probability = 0.9;
        project.traces[0].proposal_probability = Some(1.0);

        assert!(matches!(
            evaluate_draws(&project, &[1]),
            Err(EngineError::SupportGap { trace_id }) if trace_id == "gap"
        ));
    }

    #[test]
    fn malformed_entities_are_rejected_by_real_cedar_parser() {
        let mut project = project();
        project.entities_json = "{not-json}".to_string();
        assert!(matches!(
            validate_engines(&project),
            Err(EngineError::CedarEntities(_))
        ));
    }
}
