# Syna implementation steps

Use these proposed steps alongside the [phase goals and acceptance tests](../implementation-plan.md). Each phase builds on the previous result. Follow [ADR 0002](../adr/0002-portable-core.md) and keep the first five phases runnable headlessly from Syna alone.

## Active work — host UI foundations

Start with [phase 7](07-text.md). Carry the windowed counter through phases 7–12. The final application should use public UI components to display a bound count, increment and reset it with pointer or keyboard input, adapt to window size and animate feedback. Replay the same actions with Vello and vello_cpu. Keep rendering commands and raw window events out of application logic.

[Vesper integration](phase-some-day-later.md) is unscheduled under [ADR 0011](../adr/0011-host-ui.md). It has no automatic start after phase 12.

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
| [7. Text shaping and measurement](07-text.md) | Measure and render shared glyph runs with font fallback |
| [8. Scene extraction](08-scene-extraction.md) | Generate retained visuals from committed components |
| [9. Input dispatch](09-input-dispatch.md) | Route pointer and keyboard events to focused or captured controls |
| [10. Widgets](10-widgets.md) | Compose a bound label, buttons and a container through public APIs |
| [11. Flexible layout](11-flexible-layout.md) | Resize rows and columns with padding, gaps, alignment and flexible children |
| [11.1. Window sizing](11.1-window-sizing.md) | Negotiate intrinsic and application limits with the host |
| [12. Animation](12-animation.md) | Animate interaction feedback and return to idle |

## Decisions

Each phase lists open questions. Capture the user's choices in [ADR records](../adr/README.md) and link the relevant record from the phase. Treat module names, examples and benchmark candidates as proposals.

## Validation across phases

- Keep reproducible mutation traces with seeds, expected state and the first divergent operation. Extend the reference model each phase. Recompute from authoritative inputs without consulting incremental caches.
- Use `-p <package>` for focused Cargo checks. Validate the workspace with `cargo build --workspace`, `cargo test --workspace` and `cargo clippy --workspace --all-targets`.
- Compare the same workloads at 1k, 10k and 100k entities. Vary component density and dirty fraction independently. Record revision, hardware, build profile, workload, repetitions and unavailable counters. Start on the host. Reserve Raspberry Pi measurements for deferred integration.
- Report bytes per entity, peak memory, allocations, cache misses where available, mutation time and traversal time. Add the phase-specific measurements below as the relevant code becomes available. Keep simulated and target results separate.
