# Phase 5 — Reactive dependency graph

[Plan](README.md) · [Scheduler](04-layout-and-scheduling.md) · [Binding research](../incremental-computation.md)

**Goal** — Bind the label to a counter and switch between summary and detail text without publishing intermediate values.

[ADR 0009](../adr/0009-reactive-bindings.md) defines the commit and failure policy. [World bindings](../../../crates/syna-world/src/property/bindings.rs) expose signals, computations and property reads. Call `World::commit` explicitly or let `Layout::update` commit before consuming changes. Handle `UpdateError::Binding` separately from scheduler non-convergence.

## Implementation steps

1. In [syna-reactive](../../../crates/syna-reactive/src/lib.rs), add property sources, independent signals and computations with input and subscriber links. Keep structural dependencies in the forest and static invalidation rules in descriptors.
2. Evaluate bindings through a read-only context. Collect actual reads, deduplicate them and replace both directions of the subscription set only on success. Remove obsolete edges when a branch changes.
3. Batch source writes and propagate potential staleness. Resolve dirty inputs before their consumers. Compare outputs using phase 3 equality and enqueue downstream work only when needed.
4. Demand layout, visible and semantic values before phase 4 publishes. Track the active evaluation stack and report the full cycle path on re-entry. Keep failed evaluations from publishing partial state.
5. On unbind, deletion or component removal, unlink both directions and invalidate affected readers. Apply the chosen missing-source policy. Expose active inputs, subscribers and revisions for diagnostics.
6. Run the [counter example](../../../examples/counter/src/main.rs) with direct writes and then with a bound signal. Capture the resolved text, bounds, dirty passes and pending wakeups after each commit.

## Reference trace

Start with summary selected, summary text `S0` and detail text `D0`. Commit once per row. Compute expected text directly from the selector and the latest two strings, independently of the graph.

| Input writes | Published text | Active inputs | Label work |
| --- | --- | --- | --- |
| Install binding | S0 | selector, summary | Initial evaluation and shaping |
| Set detail to D1 | S0 | selector, summary | None |
| Select detail | D1 | selector, detail | Evaluate and shape once |
| Set summary to D1 | D1 | selector, detail | None |
| Select summary | D1 | selector, summary | Evaluate and switch inputs without shaping |
| Set detail to D2 | D1 | selector, summary | None |
| Set summary to S1, then S2 | S2 | selector, summary | Evaluate and shape once |

Check both directions of each edge after every commit. The equal-text switch catches an implementation that skips subscription updates when equality suppresses layout work.

## Acceptance and measurements

- [x] Compare the direct and bound traces for equivalent observable output and idle behaviour without opening a window.
- [x] Toggle between summary and detail. Editing the inactive branch schedules no label work. Switching back reads its latest value.
- [x] For `B = 2A`, `C = 3A` and `D = B + C`, batch changes from A = 1 through 2 to 3. Observe only the final D = 15 after commit. Compare with fresh evaluation.
- [x] Verify cycle paths, source deletion, failed evaluation and recovery. Reused slots inherit no subscriptions.
- [x] Batch text and font changes into one shaping operation. An unchanged derived output triggers no extra layout or paint.
- [x] Measure live nodes, edges, evaluations and downstream visits during bursts and repeated branch changes. Check that obsolete subscriptions do not accumulate.

## Host results

Run `cargo run -p counter` to compare direct and bound frames. Both produce
`Count: 0` at 72 × 18 and `Count: 1` at 64 × 16. The repeated write runs
zero passes. All three frames have no pending wakeup. The [binding tests](../../../crates/syna-core/tests/bindings.rs) cover the branch trace, diamond, rollback, recovery and inherited reads.

Run `cargo bench -p syna-reactive --bench bindings`. The [raw measurements](05-bindings.csv) use the phase 5 working copy based on `f5bec7d6`, macOS arm64, Rust 1.100.0 and the optimised bench profile. Times below are medians in microseconds over five iterations after initial commit. Each row measures graph writes and commit only.

| Bindings | 100 active writes | Inactive write | Select detail | Restore summary |
| ---: | ---: | ---: | ---: | ---: |
| 1,000 | 879 | 0 | 1,136 | 1,132 |
| 10,000 | 6,806 | 0 | 8,807 | 8,825 |
| 100,000 | 104,083 | 1 | 128,124 | 124,741 |

Each binding reads a shared selector and one of two signals. Live counts stayed at N + 3 nodes and 2N edges. Each burst or switch visited and evaluated N bindings once. Inactive writes produced zero visits and evaluations. The prototype eagerly evaluates dirty computations even when detached from a visible sink. These timings exclude property publication and layout. Allocation, peak memory and hardware cache counters were unavailable.
