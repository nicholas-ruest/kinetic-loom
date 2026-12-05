#![forbid(unsafe_code)]

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use thiserror::Error;

pub const MAX_POLICY_BYTES: usize = 128 * 1024;
pub const MAX_ENTITIES_BYTES: usize = 256 * 1024;
pub const MAX_QUERY_BYTES: usize = 4 * 1024;
pub const MAX_TRACES: usize = 250;
pub const MAX_SAMPLE_SIZE: usize = 2_000;
const PROBABILITY_TOLERANCE: f64 = 1e-6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Trace {
    pub id: String,
    pub principal: String,
    pub action: String,
    pub resource: String,
    pub context: serde_json::Value,
    pub target_probability: f64,
    pub risk_score: f64,
    pub proposal_probability: Option<f64>,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Provenance {
    Observed,
    Synthetic,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Project {
    pub schema_version: u32,
    pub name: String,
    pub cedar_policy: String,
    pub rego_policy: String,
    pub rego_query: String,
    pub entities_json: String,
    pub traces: Vec<Trace>,
    pub epsilon: f64,
    pub min_ess_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EngineDecision {
    pub allow: bool,
    pub reasons: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct EvaluatedTrace {
    pub trace_id: String,
    pub cedar: EngineDecision,
    pub rego: EngineDecision,
    pub mismatch: bool,
    pub target_probability: f64,
    pub proposal_probability: f64,
    pub importance_weight: f64,
    pub provenance: Provenance,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum CoverageState {
    Qualified,
    InsufficientCoverage,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct RunResult {
    pub schema_version: u32,
    pub project_hash: String,
    pub seed: u64,
    pub sample_size: usize,
    pub weighted_mismatch_rate: f64,
    pub raw_mismatch_count: usize,
    pub effective_sample_size: f64,
    pub ess_ratio: f64,
    pub coverage_state: CoverageState,
    pub coverage_reasons: Vec<String>,
    pub samples: Vec<EvaluatedTrace>,
}

#[derive(Debug, Error, Clone, PartialEq)]
pub enum ValidationError {
    #[error("schema_version must be exactly 1")]
    UnsupportedSchemaVersion,
    #[error("{field} exceeds its {limit}-byte limit")]
    TooLarge { field: &'static str, limit: usize },
    #[error("name must contain 1 to 80 characters")]
    InvalidName,
    #[error("traces must contain 1 to {MAX_TRACES} records")]
    InvalidTraceCount,
    #[error("trace id {0:?} is duplicated or invalid")]
    InvalidTraceId(String),
    #[error("trace {trace_id} has an invalid {field}")]
    InvalidTraceField {
        trace_id: String,
        field: &'static str,
    },
    #[error("target probabilities must sum to 1 (received {0:.8})")]
    TargetMass(f64),
    #[error("proposal probabilities must be provided for every trace or none")]
    PartialProposal,
    #[error("proposal probabilities must sum to 1 (received {0:.8})")]
    ProposalMass(f64),
    #[error("epsilon must be finite and between 0 and 0.95")]
    InvalidEpsilon,
    #[error("min_ess_ratio must be finite and between 0.01 and 1")]
    InvalidEssRatio,
    #[error("sample_size must contain 1 to {MAX_SAMPLE_SIZE} draws")]
    InvalidSampleSize,
}

pub fn validate_project(project: &Project) -> Result<(), ValidationError> {
    if project.schema_version != 1 {
        return Err(ValidationError::UnsupportedSchemaVersion);
    }
    if project.name.trim().is_empty() || project.name.chars().count() > 80 {
        return Err(ValidationError::InvalidName);
    }
    for (field, value, limit) in [
        ("cedar_policy", &project.cedar_policy, MAX_POLICY_BYTES),
        ("rego_policy", &project.rego_policy, MAX_POLICY_BYTES),
        ("rego_query", &project.rego_query, MAX_QUERY_BYTES),
        ("entities_json", &project.entities_json, MAX_ENTITIES_BYTES),
    ] {
        if value.len() > limit {
            return Err(ValidationError::TooLarge { field, limit });
        }
    }
    if project.traces.is_empty() || project.traces.len() > MAX_TRACES {
        return Err(ValidationError::InvalidTraceCount);
    }
    if !project.epsilon.is_finite() || !(0.0..=0.95).contains(&project.epsilon) {
        return Err(ValidationError::InvalidEpsilon);
    }
    if !project.min_ess_ratio.is_finite() || !(0.01..=1.0).contains(&project.min_ess_ratio) {
        return Err(ValidationError::InvalidEssRatio);
    }
    let mut ids = HashSet::with_capacity(project.traces.len());
    let mut target_sum = 0.0;
    let explicit = project
        .traces
        .iter()
        .filter(|trace| trace.proposal_probability.is_some())
        .count();
    if explicit != 0 && explicit != project.traces.len() {
        return Err(ValidationError::PartialProposal);
    }
    let mut proposal_sum = 0.0;
    for trace in &project.traces {
        if trace.id.is_empty()
            || trace.id.len() > 100
            || !ids.insert(trace.id.clone())
            || !trace
                .id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        {
            return Err(ValidationError::InvalidTraceId(trace.id.clone()));
        }
        for (field, value) in [
            ("principal", &trace.principal),
            ("action", &trace.action),
            ("resource", &trace.resource),
        ] {
            if value.is_empty() || value.len() > 256 {
                return Err(ValidationError::InvalidTraceField {
                    trace_id: trace.id.clone(),
                    field,
                });
            }
        }
        if !trace.context.is_object() || trace.context.to_string().len() > 16 * 1024 {
            return Err(ValidationError::InvalidTraceField {
                trace_id: trace.id.clone(),
                field: "context",
            });
        }
        if !trace.target_probability.is_finite() || trace.target_probability <= 0.0 {
            return Err(ValidationError::InvalidTraceField {
                trace_id: trace.id.clone(),
                field: "target_probability",
            });
        }
        if !trace.risk_score.is_finite() || trace.risk_score < 0.0 {
            return Err(ValidationError::InvalidTraceField {
                trace_id: trace.id.clone(),
                field: "risk_score",
            });
        }
        if let Some(q) = trace.proposal_probability {
            if !q.is_finite() || q < 0.0 {
                return Err(ValidationError::InvalidTraceField {
                    trace_id: trace.id.clone(),
                    field: "proposal_probability",
                });
            }
            proposal_sum += q;
        }
        target_sum += trace.target_probability;
    }
    if (target_sum - 1.0).abs() > PROBABILITY_TOLERANCE {
        return Err(ValidationError::TargetMass(target_sum));
    }
    if explicit > 0 && (proposal_sum - 1.0).abs() > PROBABILITY_TOLERANCE {
        return Err(ValidationError::ProposalMass(proposal_sum));
    }
    Ok(())
}

pub fn proposal_distribution(project: &Project) -> Vec<f64> {
    if project.traces[0].proposal_probability.is_some() {
        return project
            .traces
            .iter()
            .map(|trace| trace.proposal_probability.unwrap_or_default())
            .collect();
    }
    let risk_sum: f64 = project.traces.iter().map(|trace| trace.risk_score).sum();
    project
        .traces
        .iter()
        .map(|trace| {
            let risk_mass = if risk_sum > 0.0 {
                trace.risk_score / risk_sum
            } else {
                trace.target_probability
            };
            (1.0 - project.epsilon) * trace.target_probability + project.epsilon * risk_mass
        })
        .collect()
}

pub fn deterministic_draws(
    probabilities: &[f64],
    sample_size: usize,
    seed: u64,
) -> Result<Vec<usize>, ValidationError> {
    if sample_size == 0 || sample_size > MAX_SAMPLE_SIZE {
        return Err(ValidationError::InvalidSampleSize);
    }
    let mut state = seed.max(1);
    let mut draws = Vec::with_capacity(sample_size);
    for _ in 0..sample_size {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        let unit = (state as f64) / (u64::MAX as f64);
        let mut cumulative = 0.0;
        let mut chosen = probabilities.len().saturating_sub(1);
        for (index, probability) in probabilities.iter().enumerate() {
            cumulative += probability;
            if unit <= cumulative {
                chosen = index;
                break;
            }
        }
        draws.push(chosen);
    }
    Ok(draws)
}

pub fn aggregate_run(
    project: &Project,
    seed: u64,
    sample_size: usize,
    samples: Vec<EvaluatedTrace>,
) -> RunResult {
    let project_hash = project_hash(project);
    let mut reasons = Vec::new();
    let support_gap = project
        .traces
        .iter()
        .zip(proposal_distribution(project))
        .any(|(trace, q)| trace.target_probability > 0.0 && q <= 0.0);
    if support_gap {
        reasons.push("proposal support does not cover target traffic".to_string());
    }
    let weight_sum: f64 = samples.iter().map(|sample| sample.importance_weight).sum();
    let weight_square_sum: f64 = samples
        .iter()
        .map(|sample| sample.importance_weight.powi(2))
        .sum();
    let ess = if weight_square_sum > 0.0 {
        weight_sum.powi(2) / weight_square_sum
    } else {
        0.0
    };
    let ess_ratio = if sample_size > 0 {
        ess / sample_size as f64
    } else {
        0.0
    };
    if ess_ratio + f64::EPSILON < project.min_ess_ratio {
        reasons.push(format!(
            "effective sample ratio {ess_ratio:.3} is below the frozen {:.3} gate",
            project.min_ess_ratio
        ));
    }
    let mismatch_weight: f64 = samples
        .iter()
        .filter(|sample| sample.mismatch)
        .map(|sample| sample.importance_weight)
        .sum();
    let weighted_mismatch_rate = if weight_sum > 0.0 {
        mismatch_weight / weight_sum
    } else {
        0.0
    };
    RunResult {
        schema_version: 1,
        project_hash,
        seed,
        sample_size,
        weighted_mismatch_rate,
        raw_mismatch_count: samples.iter().filter(|sample| sample.mismatch).count(),
        effective_sample_size: ess,
        ess_ratio,
        coverage_state: if reasons.is_empty() {
            CoverageState::Qualified
        } else {
            CoverageState::InsufficientCoverage
        },
        coverage_reasons: reasons,
        samples,
    }
}

pub fn project_hash(project: &Project) -> String {
    let bytes = serde_json::to_vec(project).expect("Project serialization is infallible");
    format!("{:x}", Sha256::digest(bytes))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn project() -> Project {
        Project {
            schema_version: 1,
            name: "test".to_string(),
            cedar_policy: "permit(principal, action, resource);".to_string(),
            rego_policy: "package permitmirror\ndefault allow := false".to_string(),
            rego_query: "data.permitmirror.allow".to_string(),
            entities_json: "[]".to_string(),
            traces: vec![
                Trace {
                    id: "a".to_string(),
                    principal: "User::\"a\"".to_string(),
                    action: "Action::\"read\"".to_string(),
                    resource: "Document::\"one\"".to_string(),
                    context: serde_json::json!({}),
                    target_probability: 0.9,
                    risk_score: 1.0,
                    proposal_probability: None,
                    provenance: Provenance::Synthetic,
                },
                Trace {
                    id: "b".to_string(),
                    principal: "User::\"b\"".to_string(),
                    action: "Action::\"read\"".to_string(),
                    resource: "Document::\"two\"".to_string(),
                    context: serde_json::json!({}),
                    target_probability: 0.1,
                    risk_score: 9.0,
                    proposal_probability: None,
                    provenance: Provenance::Synthetic,
                },
            ],
            epsilon: 0.5,
            min_ess_ratio: 0.1,
        }
    }

    #[test]
    fn candidate_proposal_preserves_support_and_normalizes() {
        let project = project();
        validate_project(&project).unwrap();
        let q = proposal_distribution(&project);
        assert!((q.iter().sum::<f64>() - 1.0).abs() < 1e-9);
        assert!(q.iter().all(|probability| *probability > 0.0));
        assert!(q[1] > project.traces[1].target_probability);
    }

    #[test]
    fn draws_are_deterministic() {
        let q = proposal_distribution(&project());
        assert_eq!(
            deterministic_draws(&q, 32, 42).unwrap(),
            deterministic_draws(&q, 32, 42).unwrap()
        );
    }

    #[test]
    fn invalid_state_is_rejected() {
        let mut project = project();
        project.traces[0].target_probability = 0.8;
        assert!(matches!(
            validate_project(&project),
            Err(ValidationError::TargetMass(_))
        ));
    }

    #[test]
    fn support_gap_and_low_ess_abstain_instead_of_qualifying() {
        let mut support_gap = project();
        support_gap.traces[0].proposal_probability = Some(1.0);
        support_gap.traces[1].proposal_probability = Some(0.0);
        validate_project(&support_gap).unwrap();
        let result = aggregate_run(&support_gap, 7, 1, Vec::new());
        assert_eq!(result.coverage_state, CoverageState::InsufficientCoverage);
        assert!(
            result
                .coverage_reasons
                .iter()
                .any(|reason| reason.contains("support does not cover"))
        );

        let mut low_ess = project();
        low_ess.min_ess_ratio = 0.8;
        let samples = vec![
            EvaluatedTrace {
                trace_id: "a".to_string(),
                cedar: EngineDecision {
                    allow: true,
                    reasons: Vec::new(),
                },
                rego: EngineDecision {
                    allow: true,
                    reasons: Vec::new(),
                },
                mismatch: false,
                target_probability: 0.9,
                proposal_probability: 0.99,
                importance_weight: 0.01,
                provenance: Provenance::Synthetic,
            },
            EvaluatedTrace {
                trace_id: "b".to_string(),
                cedar: EngineDecision {
                    allow: false,
                    reasons: Vec::new(),
                },
                rego: EngineDecision {
                    allow: true,
                    reasons: Vec::new(),
                },
                mismatch: true,
                target_probability: 0.1,
                proposal_probability: 0.01,
                importance_weight: 10.0,
                provenance: Provenance::Synthetic,
            },
        ];
        let result = aggregate_run(&low_ess, 9, 2, samples);
        assert_eq!(result.coverage_state, CoverageState::InsufficientCoverage);
        assert!(result.ess_ratio < low_ess.min_ess_ratio);
        assert!(
            result
                .coverage_reasons
                .iter()
                .any(|reason| reason.contains("effective sample ratio"))
        );
    }
}
