# Frozen held-out benchmark

The benchmark is deliberately small enough to audit. A disjoint eight-request calibration corpus contains request metadata only: request id and `policy_surface`. It contains no Cedar/Rego outcomes or mismatch labels. A deterministic calibration step counts each surface and freezes the least frequent surface (`principal_expansion`) as the oversampling stratum. Only after that rule is frozen is it applied to separately identified held-out requests. The held-out target contains a 2% request in that surface for which Rego allows and Cedar denies; full enumeration therefore gives an exact mismatch rate of 0.02.

- Baseline: direct target sampling, `q = p`.
- Candidate: `q = 0.55p + 0.45r`, where risk mass is assigned by the frozen metadata rule `policy_surface == principal_expansion`. The rule never reads held-out engine results or mismatch labels.
- Equal budget: 48 draws for each of 100 fixed seeds.
- Metrics: probability of detecting at least one mismatch, mean absolute error from the full held-out truth, mean ESS ratio.
- Pre-registered pass: detection gain at least 20 percentage points; candidate weighted MAE no worse than baseline by more than 0.5 percentage points; candidate mean ESS ratio at least 0.20.

Run `cargo run --release -p permit-bench -- evidence/benchmark.json`. The binary exits 2 if any criterion fails and retains the measured values. No threshold is changed after the run.

This synthetic benchmark can falsify the bounded claim that a measure-carrying, label-independent metadata proposal improves discovery under this frozen workload. It does not establish production traffic representativeness, causal usefulness of the chosen metadata, or universal sampling benefit.
