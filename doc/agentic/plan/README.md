# Syna implementation steps

Use these proposed steps alongside the [phase goals and acceptance tests](../implementation-plan.md). Each phase builds on the previous result. Follow [ADR 0002](../adr/0002-portable-core.md) and keep the first five phases runnable headlessly from Syna alone.

## First working example

Start with a label containing `Count: 0` and an in-memory operation log. Attach the label to a container, set its style and measure it with fixed text metrics. Change the count to 1, then repeat the same write. Inspect the resulting text, bounds and scheduled work. The first update changes the text. The repeated write leaves the scheduler idle.

Drive this example directly before adding bindings. In phase 5, run the same sequence through a signal and compare the results. In phase 6, connect a host window to the same update path. Keep storage comparisons and larger workloads reproducible separately from this small example.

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
- Use `-p <package>` for focused Cargo checks. Validate the workspace with `cargo build --workspace`, `cargo test --workspace` and `cargo clippy --workspace --all-targets`.
- Compare the same workloads at 1k, 10k and 100k entities. Vary component density and dirty fraction independently. Record revision, hardware, build profile, workload, repetitions and unavailable counters. Start on the host. Repeat on Raspberry Pi in phase 7 where possible.
- Report bytes per entity, peak memory, allocations, cache misses where available, mutation time and traversal time. Add the phase-specific measurements below as the relevant code becomes available. Keep simulated and target results separate.
