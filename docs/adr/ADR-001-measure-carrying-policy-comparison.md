# ADR-001: Measure-carrying policy comparison

- **Status:** accepted
- **Date:** 2026-12-04
- **Deciders:** Daily Full Application Build architect and implementer
- **Tags:** authorization, evidence, importance-sampling, cedar, rego

## Context

Authorization migrations are commonly evaluated against a finite request corpus. Zero observed mismatches is frequently overread as policy equivalence even when rare principals, actions, or contexts were not sampled. The product must execute both policy languages, preserve the accepted state after invalid updates, and distinguish observed traces, authored policies, synthetic fixtures, inferred risk strata, and statistical estimates.

The December 4 Frontier Research Scout identified a narrower reusable mechanism from [Archimedes](https://arxiv.org/abs/2611.35022) and [Prefix-Conditioned Boltzmann Generators](https://arxiv.org/abs/2611.38317): proposals carry enough probability information for importance correction, overlap diagnostics, and abstention. Permit Mirror applies that statistical mechanism to policy-traffic audits. It makes no molecular, physical, or upstream-performance claim.

## Decision

Build a local-first Rust application with strict TypeScript presentation:

1. Rust owns the canonical request model, input bounds, Cedar and Rego execution, proposal distribution, deterministic sampling, importance weights, ESS, release/abstention state, SQLite transactions, API, and evidence export.
2. TypeScript owns only interaction, rendering, accessibility, responsive layout, and transport adaptation through a generated OpenAPI type contract.
3. For target mass `p_i`, proposal mass `q_i > 0`, and mismatch label `y_i`, report `sum(w_i y_i) / sum(w_i)` where `w_i = p_i / q_i` and `ESS = sum(w_i)^2 / sum(w_i^2)`.
4. The candidate proposal is `q_i = (1-epsilon)p_i + epsilon r_i`, where calibration-derived risk mass `r` and `epsilon` are frozen before held-out evaluation. The target mixture preserves support for `epsilon < 1`.
5. A support gap or ESS ratio below the project threshold produces `insufficient_coverage`. It never produces a parity release.
6. Accepted project updates are transactional. Engine parse/evaluation failure occurs before the SQLite commit, so failed input cannot replace the last accepted state.

## Interfaces

- `Project`: versioned policies, query, Cedar entities, traffic strata, target/proposal inputs, risk scores, provenance, epsilon, and ESS gate.
- `RunResult`: source hash, deterministic seed, sample count, weighted estimate, ESS, coverage state/reasons, and per-draw engine evidence.
- HTTP: `/api/project`, `/api/run`, `/api/export`, `/api/import`, `/api/runs/latest`, `/api/demo`, and `/api/contract`.
- Durable boundary: SQLite singleton accepted-project row plus append-only run rows.

## Invariants and bounds

- Policy sources: 128 KiB each; Rego query: 4 KiB; Cedar entities: 256 KiB; traces: 1–250; sample draws: 1–2,000; context: JSON object at most 16 KiB per trace. The browser also rejects imports above 1 MiB and traffic drafts above 512 KiB before reading or transport.
- Target mass and explicit proposal mass each sum to one within `1e-6`; target mass is positive and finite; proposal mass is finite and non-negative.
- IDs are unique and restricted to bounded ASCII identifiers.
- Identical versioned inputs and seed yield identical sampled indices and result ordering.
- Rego must return exactly one boolean decision. Undefined, non-boolean, parse, or evaluation results are typed failures.
- Every authored trace is evaluated by both engines before persistence; a later invalid trace cannot hide behind a valid first trace.
- Regorus enforces a 25 ms cooperative wall-clock limit per query. API validation and comparison workers receive a 10-second cooperative deadline checked before and after compilation and each engine decision; the outer request guard allows only a 250 ms shutdown grace. A timeout stops further draw work and persists neither project nor run.
- Cedar diagnostic errors are failures, not implicit denies.
- At most 100 run records are retained. Each new run transaction deletes older rows, bounding durable result expansion.
- No raw policy or context is logged by application code.

## Provenance, privacy, and security

Trace provenance is `observed` or `synthetic`; risk scores remain authored/inferred fields and run results remain estimates. Policy and traffic data stay local by default. The server binds only to loopback. Regorus is compiled without default/full-OPA features, so HTTP/network built-ins are absent. Policies are interpreted data, never passed to a shell. Static bearer authentication and enterprise identity federation are intentionally out of scope for this loopback-only release.

## Research and alternatives

- AWS Cedar was chosen because its Rust API performs real policy parsing and authorization with explicit diagnostics.
- Microsoft Regorus was chosen because it evaluates Rego in-process in Rust and can be compiled without network features.
- OPA via external process or Wasmtime was rejected for this release because process/WASM lifecycle and bundle loading enlarge the trusted/runtime surface without improving the bounded local journey.
- CEL, Keycloak, NeMo Guardrails, Pingora, DataFusion, and OpenTelemetry were evaluated but do not provide the second executable migration policy semantics needed here.
- Exhaustive enumeration was rejected as the primary workflow because production request spaces are not generally enumerable. Full enumeration remains benchmark truth for the frozen tiny fixture.
- Unweighted risk oversampling was rejected because it changes the estimand and can fabricate drift magnitude.

## Acceptance criteria

- Both real engines demonstrate allow/deny and explicit rejection paths.
- Invalid Cedar and non-boolean Rego cannot replace accepted state.
- Export/import exactly round-trips the accepted project; a real file-backed database close/reopen restores project and latest run.
- Held-out benchmark compares direct traffic sampling with the candidate under equal draw budgets and frozen seeds.
- Browser evidence covers happy path, invalid-input recovery, restart/restore, desktop, and mobile.
- The fixed validation command records SHA, dirty state, gate results, benchmark, browser artifacts, and hashes, and exits nonzero when a required gate is skipped or fails.

## Explicit non-claims

Permit Mirror does not prove policy equivalence, complete traffic coverage, correctness of the canonical mapping, future-production parity, identity-provider correctness, or absence of authorization vulnerabilities. Importance weighting corrects only for the declared target/proposal relationship. ESS measures weight concentration, not real-world representativeness. Synthetic fixtures are not production observations.

## Consequences

### Positive

- Rare-risk oversampling can improve mismatch discovery without silently changing the declared target estimate.
- Coverage failure is visible and recoverable.
- Policy engine behavior and statistical evidence remain in one typed Rust proof boundary.

### Negative

- Authors must supply defensible target mass and calibration-only risk strata.
- Cedar/Rego canonical mapping errors can dominate results.
- Exact in-process policy engines increase compile time and dependency surface.

