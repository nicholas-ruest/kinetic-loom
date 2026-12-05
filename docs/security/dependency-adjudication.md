# Dependency audit adjudication

Date: 2026-12-04

The production RustSec gate preserves an unfiltered `cargo audit --json` result, then runs `cargo audit --deny warnings --ignore RUSTSEC-2026-0543` together with a fail-closed compiled-target reachability check. Runtime vulnerability advisories are never ignored.

- `RUSTSEC-2026-0459` affected the initial `rusqlite 0.38` / bundled `libsqlite3-sys 0.36` resolution. The application now pins `rusqlite 0.41.0`, which resolves `libsqlite3-sys 0.39.x` with patched SQLite 3.54+.
- `RUSTSEC-2026-0543` marked `chrono` unmaintained. Cedar 4.15.0's published graph used Chrono directly. The official Cedar repository removed that use at exact commit `83cf0081995b66acaad87d652b5195fcce11c749`, which Permit Mirror pins. `cargo tree --target all -i chrono` confirms Chrono is absent from every compiled target. Cargo still locks Chrono as an **unselected optional dependency declared by `serde_with`**, and `cargo-audit` audits lockfile presence rather than feature reachability. The fixed gate therefore pairs `cargo audit --deny warnings --ignore RUSTSEC-2026-0543` with a separate fail-closed all-target reachability assertion. The exception applies only to this informational, unreachable lockfile edge; no vulnerability advisory is ignored.

The retained `evidence/rustsec-audit.json` is the unfiltered machine-readable lockfile result. Any vulnerability advisory, any other warning, or any compiled Chrono edge makes the fixed validation command nonzero.
