# Syna implementation steps

Use these proposed steps alongside the [phase goals and acceptance tests](../implementation-plan.md). Each phase builds on the previous result. Start with a host prototype and carry one example through the plan so each change can be checked against the previous behaviour.

| Phase | Working result |
| --- | --- |
| [1. Entity storage](01-entity-storage.md) | Create, query and destroy a label safely |
| [2. Ordered forest](02-ordered-forest.md) | Move the label between containers |
| [3. Properties](03-properties.md) | Inherit and override its text style |
| [4. Layout and scheduling](04-layout-and-scheduling.md) | Relayout only affected regions and return to idle |
| [5. Reactive bindings](05-reactive-bindings.md) | Drive the label from a counter in one consistent update |
| [6. Render isolation](06-render-isolation.md) | Replay committed scenes offscreen and in a wgpu host window |
| [7. Vesper integration](07-vesper-integration.md) | Present independent windows and handle placement and resize requests |

## Decisions

Each phase lists open questions. Capture the user's choices in [ADR records](../adr/README.md) and link the relevant record from the phase. Treat module names, examples and benchmark candidates as proposals. Keep the option of extracting a standalone world library open until a working UI demonstrates the boundary.

## Validation across phases

- Keep reproducible mutation traces with seeds, expected state and the first divergent operation. Extend the reference model each phase. Recompute from authoritative inputs without consulting incremental caches.
- Once a Rust project exists, run the focused checks, build, test and run Clippy using repository recipes or `cargo build`, `cargo test` and `cargo clippy`.
- Compare the same workloads at 1k, 10k and 100k entities. Vary component density and dirty fraction independently. Record revision, hardware, build profile, workload, repetitions and unavailable counters. Run on the host and Raspberry Pi where possible.
- Report bytes per entity, peak memory, allocations, cache misses where available, mutation time and traversal time. Add the phase-specific measurements below as the relevant code becomes available. Keep simulated and target results separate.
