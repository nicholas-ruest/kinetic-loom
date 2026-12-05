# Permit Mirror

**Find authorization policy drift—and know when you have not sampled enough to say.**

Permit Mirror is a local-first full web application for teams migrating between AWS Cedar and Rego. It executes both policies against representative request traffic, deliberately oversamples frozen high-risk strata, carries exact proposal probabilities into an importance-corrected mismatch estimate, and abstains when effective sample size or proposal support is insufficient.

This is not a CLI with a dashboard. The primary journey—load policies and traffic, validate both engines, run a deterministic comparison, inspect mismatches and coverage, recover from invalid input, and restore/export durable state—is available through the responsive browser application.

## Why use it?

- Find rare semantic differences before a migration reaches production.
- Keep risk-focused sampling without silently changing the target traffic estimate.
- Replace “zero differences observed” with a coverage-qualified result or an explicit abstention.
- Preserve accepted policy evidence across invalid edits and restarts.
- Edit Cedar, Rego, entities, decision query, traffic contexts/probabilities/provenance, and import/export exact project JSON in one workbench.

## Real application

Desktop evidence (generated and visually inspected by the validation run):

![Permit Mirror desktop comparison](evidence/screenshots/desktop-happy.png)

Mobile restore evidence:

![Permit Mirror mobile restored state](evidence/screenshots/mobile-restored.png)

## Architecture and language boundary

```mermaid
flowchart LR
  UI[Strict TypeScript React UI\npresentation + interaction] -->|generated OpenAPI types| API[Axum API\nbounds + workflow]
  API --> STORE[(SQLite\naccepted state + runs)]
  API --> CORE[Rust core\nq distribution + deterministic draws\nweights + ESS + coverage gate]
  CORE --> CEDAR[AWS Cedar 4.15\nauthorization]
  CORE --> REGO[Microsoft Regorus 0.15\nboolean decision]
  CEDAR --> EVIDENCE[Versioned run evidence]
  REGO --> EVIDENCE
  STORE --> EVIDENCE
```

Rust owns all domain rules, policy semantics, input validation, proposal construction, deterministic sampling, weights, ESS, coverage decisions, persistence, HTTP behavior, and provenance. TypeScript owns rendering, accessibility, responsive interaction, and thin HTTP adaptation only. `frontend/src/generated/api.ts` is generated from the committed, package-contained Rust contract at `crates/permit-api/openapi.json`; contract drift fails validation.

Handwritten JavaScript inventory: `frontend/eslint.config.js` only, because ESLint's flat configuration is executed by Node. It contains tool configuration, not product behavior. Vite and Playwright configurations are strict TypeScript.

## Frontier mechanism and falsifiable evidence

The December 4 Frontier Scout identified probability-carrying, correctable proposals in [Archimedes](https://arxiv.org/abs/2611.35022) and [Prefix-Conditioned Boltzmann Generators](https://arxiv.org/abs/2611.38317). Permit Mirror implements the narrower statistical mechanism for policy traffic; it does not transfer molecular or physical claims.

For target traffic mass `p_i`, proposal mass `q_i`, mismatch `y_i`, and `w_i = p_i/q_i`:

```text
mismatch estimate = sum(w_i y_i) / sum(w_i)
ESS               = sum(w_i)^2 / sum(w_i^2)
candidate q_i     = (1 - epsilon)p_i + epsilon r_i
```

The support-preserving mixture, finite non-negative weights, deterministic seeded draws, and frozen ESS threshold are enforced in Rust. Complexity is `O(n + k(E_cedar + E_rego))` for `n` traffic strata and `k` draws. Failure modes include support gaps, weight concentration, corpus shift, mapping mistakes, engine asymmetry, and calibration overfit; these cause typed rejection or `insufficient_coverage`, never a parity claim.

Run the frozen baseline/candidate ablation:

```bash
cargo run --release -p permit-bench -- evidence/benchmark.json
```

It learns and freezes a label-independent `policy_surface` stratum rule from a disjoint calibration corpus before any held-out engine result is read. It then uses equal 48-draw budgets and 100 frozen seeds. It fails unless candidate rare-mismatch detection improves by 20 percentage points, weighted MAE regresses by no more than 0.5 points, and mean ESS ratio remains at least 0.20. See [the pre-registration](docs/benchmark.md) and retained `evidence/benchmark.json`.

## Substantive enterprise integrations

- **AWS Cedar** (exact official commit `83cf0081995b66acaad87d652b5195fcce11c749`, Apache-2.0) is the real source-policy runtime. It parses policies/entities, constructs requests, returns allow/deny, and exposes evaluation diagnostics. The pinned official commit removes the unmaintained Chrono dependency present in the 4.15 published graph; malformed policy and diagnostic-error paths are tested.
- **Microsoft Regorus 0.15.0** (`regorus-v0.15.0`, compound permissive license) is the real Rego runtime. It is built without full-OPA/network features and must return one boolean at the configured query. Parse, undefined, and non-boolean results fail closed.

The complete ten-candidate, six-organization comparison with official sources, maintenance signals, licenses, pins, and rejection reasons is in [enterprise-oss-evaluation.md](docs/research/enterprise-oss-evaluation.md). A citation or unused dependency does not count as an integration; only Cedar and Regorus are selected.

## Local setup

Prerequisites: Rust 1.99.1, Node 22, npm 10, `cargo-audit`, and Chromium for Playwright.

```bash
npm --prefix frontend ci
npm --prefix frontend run generate:api
npm --prefix frontend run build
cargo run --release -p permit-api
```

Open <http://127.0.0.1:8080>. The server intentionally binds only to loopback. To run browser tests:

```bash
npx --prefix frontend playwright install chromium
npm --prefix frontend run e2e
```

## Exact verification

```bash
./scripts/validate.sh
```

The fixed gate runs formatting, strict Clippy, all Rust tests, release build, warning-free docs, workspace packaging, RustSec, forbidden-unsafe scan, held-out benchmark, frozen frontend install, generated-contract drift, strict typecheck, lint, unit tests, production build, production dependency audit, and mandatory desktop/mobile Playwright journeys. A skipped or failed required gate makes the command nonzero. Logs, commit/dirty state, benchmark, screenshots, and artifact hashes are retained under `evidence/`.

RustSec has one documented informational-only adjudication: Chrono remains in the lockfile solely as an unselected optional `serde_with` edge. The gate separately proves it is absent from all compiled targets and does not ignore vulnerability advisories; see [dependency-adjudication.md](docs/security/dependency-adjudication.md).

Development-only audit findings are retained separately in `evidence/logs/frontend-dev-audit.log`; they are not disguised as shipped runtime risk.

## State, privacy, and recovery

- SQLite stores one transactionally accepted project and the latest 100 versioned runs; older runs are deleted in the same transaction as each new run.
- Invalid policy/import input is rejected before commit and cannot replace the accepted project.
- Every trace is executed by both engines before persistence. Export/import JSON exactly round-trips the core project; tests kill and restart the Rust process against the same file-backed database and verify project plus latest-run recovery.
- Traces are labelled `observed` or `synthetic`; inferred risk and statistical estimates remain separate fields.
- Policy source and request context stay local. Application code does not log them.
- Inputs are bounded by bytes, count, type, JSON shape, probability mass, 250 traffic strata, and 2,000 sample draws. The browser rejects oversized policies, query, entities, traffic drafts, and imports before transport. Regorus has a 25 ms cooperative limit per evaluation; API workers also check a 10-second cooperative deadline throughout validation and draw evaluation, stop further work after expiry, and never commit timed-out state.

## Limitations and explicit non-claims

Permit Mirror does **not** prove policy equivalence, complete traffic coverage, correctness of the Cedar/Rego request mapping, future-production parity, identity-provider correctness, or absence of authorization vulnerabilities. Importance weighting corrects only the declared target/proposal relationship. ESS measures weight concentration, not real-world representativeness. Synthetic fixtures are not live traffic. The local loopback boundary is not enterprise authentication. No production deployment is included.

See [ADR-001](docs/adr/ADR-001-measure-carrying-policy-comparison.md), [concept scorecard](docs/concept-scorecard.md), and [benchmark contract](docs/benchmark.md).
