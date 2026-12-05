# Architecture and claim boundary

## Product boundary

Kinetic Loom is an interactive soft-body simulation and design application. It is not robotics control software, a safety validator, a digital-twin certification system, or an administrative console.

## Functional boundary

`kinetic-core` owns all product behavior:

1. sanitize a declarative body recipe;
2. compile nodes, active muscle links, and passive braces;
3. integrate spring forces, gravity, terrain contact, damping, and actuation;
4. generate a six-dimensional state signature;
5. retrieve a bounded recovery case using deterministic nearest-neighbor distance;
6. calculate travel, stability, efficiency, reachability, and recovery metrics.

The TypeScript layer owns DOM binding, input events, formatting, and canvas drawing. It does not recreate the simulator.

## Open-source composition

| Source project | Concrete boundary used here | Explicit non-claim |
|---|---|---|
| Ruvnet WorldGraph | Typed environmental/body graph model: nodes, links, contacts and state provenance | No WorldGraph service is embedded |
| Ruvnet RuVector | Six-dimensional state signature and nearest-case retrieval boundary | Similarity is not validation or safety evidence |
| NVIDIA Isaac Capture | Portable frame vocabulary: timestamp, body state, contacts and capture-oriented snapshots | No Isaac binary or SDK is bundled |
| Google AetherUX | Declarative recipe-to-runtime compilation boundary | No AetherUX package is bundled |
| Cloudflare Agents | Bounded recovery/resume semantics | The static demo does not run the Agents SDK |

The implementation remains original MIT-licensed Rust and TypeScript. Project names identify source concepts and compatibility targets, not sponsorship.

## Research boundary

The application demonstrates a falsifiable idea: body morphology and phase relationships can make certain recovery paths reachable without scripting a target pose. It does not establish universal robotics performance, real-hardware reachability, commercial reliability, or safe autonomous operation.
