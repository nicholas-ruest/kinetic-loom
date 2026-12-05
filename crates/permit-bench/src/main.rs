#![forbid(unsafe_code)]

use permit_core::{
    Project, Provenance, Trace, aggregate_run, deterministic_draws, proposal_distribution,
    validate_project,
};
use permit_engines::{evaluate_draws, validate_engines};
use serde::Serialize;
use std::{collections::BTreeMap, env, fs, path::PathBuf};

const HELD_OUT_TRUE_MISMATCH_RATE: f64 = 0.02;
const SAMPLE_SIZE: usize = 48;
const SEEDS: u64 = 100;

#[derive(Debug, Serialize)]
struct Arm {
    name: &'static str,
    detection_rate: f64,
    mean_absolute_error: f64,
    mean_ess_ratio: f64,
}

#[derive(Debug, Serialize)]
struct Benchmark {
    fixture: &'static str,
    tuning_data: &'static str,
    held_out_data: &'static str,
    calibration_records: usize,
    frozen_stratum_rule: String,
    rule_uses_policy_outcomes: bool,
    sample_size: usize,
    seeds: u64,
    true_mismatch_rate: f64,
    baseline: Arm,
    candidate: Arm,
    detection_gain_percentage_points: f64,
    candidate_mae_regression_percentage_points: f64,
    pass_criteria: Vec<&'static str>,
    passed: bool,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let calibration = calibration_corpus();
    let frozen_surface = learn_rarest_surface(&calibration)?;
    let baseline = measure("direct_traffic_q_equals_p", 0.0, &frozen_surface)?;
    let candidate = measure("risk_stratified_measure_carrying", 0.45, &frozen_surface)?;
    let detection_gain = (candidate.detection_rate - baseline.detection_rate) * 100.0;
    let mae_regression = (candidate.mean_absolute_error - baseline.mean_absolute_error) * 100.0;
    let passed =
        detection_gain >= 20.0 && mae_regression <= 0.5 && candidate.mean_ess_ratio >= 0.20;
    let benchmark = Benchmark {
        fixture: "frozen-authz-v1",
        tuning_data: "disjoint request metadata only; no Cedar/Rego outcomes or mismatch labels",
        held_out_data: "disjoint request ids scored only after the metadata rule is frozen",
        calibration_records: calibration.len(),
        frozen_stratum_rule: format!(
            "oversample requests whose policy_surface == {frozen_surface}"
        ),
        rule_uses_policy_outcomes: false,
        sample_size: SAMPLE_SIZE,
        seeds: SEEDS,
        true_mismatch_rate: HELD_OUT_TRUE_MISMATCH_RATE,
        baseline,
        candidate,
        detection_gain_percentage_points: detection_gain,
        candidate_mae_regression_percentage_points: mae_regression,
        pass_criteria: vec![
            "candidate rare-mismatch detection gain >= 20 percentage points",
            "candidate weighted MAE no worse by > 0.5 percentage points",
            "candidate mean ESS ratio >= 0.20",
        ],
        passed,
    };
    let json = serde_json::to_string_pretty(&benchmark)?;
    if let Some(path) = env::args_os().nth(1).map(PathBuf::from) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::write(path, format!("{json}\n"))?;
    }
    println!("{json}");
    if !passed {
        std::process::exit(2);
    }
    Ok(())
}

fn measure(
    name: &'static str,
    epsilon: f64,
    frozen_surface: &str,
) -> Result<Arm, Box<dyn std::error::Error>> {
    let project = held_out_project(epsilon, frozen_surface);
    validate_project(&project)?;
    validate_engines(&project)?;
    let q = proposal_distribution(&project);
    let mut detections = 0_u64;
    let mut error_sum = 0.0;
    let mut ess_sum = 0.0;
    for seed in 1..=SEEDS {
        let draws = deterministic_draws(&q, SAMPLE_SIZE, seed)?;
        let samples = evaluate_draws(&project, &draws)?;
        let run = aggregate_run(&project, seed, SAMPLE_SIZE, samples);
        if run.raw_mismatch_count > 0 {
            detections += 1;
        }
        error_sum += (run.weighted_mismatch_rate - HELD_OUT_TRUE_MISMATCH_RATE).abs();
        ess_sum += run.ess_ratio;
    }
    Ok(Arm {
        name,
        detection_rate: detections as f64 / SEEDS as f64,
        mean_absolute_error: error_sum / SEEDS as f64,
        mean_ess_ratio: ess_sum / SEEDS as f64,
    })
}

#[derive(Clone)]
struct CalibrationTrace {
    id: &'static str,
    policy_surface: &'static str,
}

fn calibration_corpus() -> Vec<CalibrationTrace> {
    vec![
        CalibrationTrace {
            id: "cal-01",
            policy_surface: "established",
        },
        CalibrationTrace {
            id: "cal-02",
            policy_surface: "established",
        },
        CalibrationTrace {
            id: "cal-03",
            policy_surface: "established",
        },
        CalibrationTrace {
            id: "cal-04",
            policy_surface: "established",
        },
        CalibrationTrace {
            id: "cal-05",
            policy_surface: "established",
        },
        CalibrationTrace {
            id: "cal-06",
            policy_surface: "established",
        },
        CalibrationTrace {
            id: "cal-07",
            policy_surface: "principal_expansion",
        },
        CalibrationTrace {
            id: "cal-08",
            policy_surface: "principal_expansion",
        },
    ]
}

fn learn_rarest_surface(
    calibration: &[CalibrationTrace],
) -> Result<String, Box<dyn std::error::Error>> {
    let mut counts = BTreeMap::<&str, usize>::new();
    let mut ids = std::collections::BTreeSet::new();
    for trace in calibration {
        if !ids.insert(trace.id) {
            return Err("duplicate calibration id".into());
        }
        *counts.entry(trace.policy_surface).or_default() += 1;
    }
    counts
        .into_iter()
        .min_by_key(|(surface, count)| (*count, *surface))
        .map(|(surface, _)| surface.to_string())
        .ok_or_else(|| "empty calibration corpus".into())
}

fn held_out_project(epsilon: f64, frozen_surface: &str) -> Project {
    let common_surface = "established";
    let rare_surface = "principal_expansion";
    Project {
        schema_version: 1,
        name: "Frozen held-out authorization traffic v1".to_string(),
        cedar_policy: r#"permit(principal == User::"alice", action == Action::"read", resource);"#
            .to_string(),
        rego_policy: r#"package permitmirror
default allow := false
allow if {
  input.action == "Action::\"read\""
  input.principal in {"User::\"alice\"", "User::\"rare\""}
}
"#
        .to_string(),
        rego_query: "data.permitmirror.allow".to_string(),
        entities_json: "[]".to_string(),
        traces: vec![
            Trace {
                id: "heldout-common-aligned".to_string(),
                principal: "User::\"alice\"".to_string(),
                action: "Action::\"read\"".to_string(),
                resource: "Document::\"heldout\"".to_string(),
                context: serde_json::json!({"split": "heldout", "policy_surface": common_surface}),
                target_probability: 0.98,
                risk_score: if common_surface == frozen_surface {
                    1.0
                } else {
                    0.0
                },
                proposal_probability: None,
                provenance: Provenance::Synthetic,
            },
            Trace {
                id: "heldout-rare-mismatch".to_string(),
                principal: "User::\"rare\"".to_string(),
                action: "Action::\"read\"".to_string(),
                resource: "Document::\"heldout\"".to_string(),
                context: serde_json::json!({"split": "heldout", "policy_surface": rare_surface}),
                target_probability: 0.02,
                risk_score: if rare_surface == frozen_surface {
                    1.0
                } else {
                    0.0
                },
                proposal_probability: None,
                provenance: Provenance::Synthetic,
            },
        ],
        epsilon,
        min_ess_ratio: 0.20,
    }
}
