# 🧬 Kinetic Loom

**Compile motion into matter.** Kinetic Loom is a complete browser application for designing soft robot morphologies, watching useful motion emerge, and testing recovery by physically disturbing the simulated body.

[Open the live application](https://nicholas-ruest.github.io/permit-mirror/)

![A soft robot body continuously morphing through reachable states](docs/assets/body-morph.svg)

![Actuation signals moving through the Rust simulation graph](docs/assets/signal-flow.svg)

The product is intentionally not a policy, compliance, or administration workbench. Its functional core is Rust compiled to WebAssembly; TypeScript is restricted to the view, browser events, and canvas rendering.

## What works

- four body morphologies compiled into spring-state graphs;
- three procedural terrains and live tuning of stiffness, cadence, and actuation;
- deterministic 60 Hz Rust simulation with contact and spring dynamics;
- pointer-driven disturbance and nearest-case recovery;
- live distance, stability, energy efficiency, reachability, and recovery telemetry;
- responsive desktop/mobile interface deployed as a public static application.

## Technical composition

Kinetic Loom turns the 2026-12-05 frontier signal—behavior as a property of reachable body dynamics—into a bounded, interactive product.

- **Ruvnet WorldGraph:** the body is represented as a typed graph of nodes, active muscles, passive braces, contacts, and reachable states.
- **Ruvnet RuVector:** a compact state signature retrieves the nearest known recovery case; similarity proposes a phase response and never certifies safety.
- **NVIDIA Isaac Capture:** frame and contact vocabulary informs the portable simulation snapshot boundary.
- **Google AetherUX:** a declarative body recipe is compiled into the runtime graph rather than hard-coding each UI arrangement.
- **Cloudflare Agents:** durable/recoverable execution semantics inform the bounded recovery cycle; this static demo does not claim to run Cloudflare's agent runtime.

These are honest compatibility and design boundaries, not bundled copies or false dependency claims. See [docs/architecture.md](docs/architecture.md).

![A disturbance followed by nearest-case physical recovery](docs/assets/recovery-loop.svg)

![The Rust-to-WASM-to-TypeScript application pipeline](docs/assets/rust-pipeline.svg)

## Run locally

Requirements: Rust 1.85, `wasm-pack`, and Node.js 22.

```bash
./scripts/build-web.sh
npm --prefix frontend run dev
```

Then open `http://127.0.0.1:4173`.

## Validate

```bash
./scripts/validate.sh
```

The gate formats and lints Rust, runs Rust and TypeScript tests, compiles the WASM package, type-checks the UI, and produces the exact static deployment artifact.

## Architecture

```text
body recipe
    │
    ▼
Rust morphology compiler ──► typed spring/state graph
    │                                  │
    ▼                                  ▼
contact simulation             state signature
    │                                  │
    └────────► metrics ◄──── nearest recovery case
                    │
                    ▼
             TypeScript canvas view
```

MIT licensed. See [LICENSE](LICENSE).
