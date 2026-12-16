# Phase 5 — Reactive dependency graph

[Plan](README.md) · [Scheduler](04-layout-and-scheduling.md) · [Binding research](../incremental-computation.md)

**Goal** — Bind the label to a counter and switch between summary and detail text without publishing intermediate values.

## Implementation steps

1. In `reactive/graph`, add property sources, independent signals and computations with input and subscriber links. Keep structural dependencies in the forest and static invalidation rules in descriptors.
2. Evaluate bindings through a read-only context. Collect actual reads, deduplicate them and replace both directions of the subscription set only on success. Remove obsolete edges when a branch changes.
3. Batch source writes and propagate potential staleness. Resolve dirty inputs before their consumers. Compare outputs using phase 3 equality and enqueue downstream work only when needed.
4. Demand layout, visible and semantic values before phase 4 publishes. Track the active evaluation stack and report the full cycle path on re-entry. Keep failed evaluations from publishing partial state.
5. On unbind, deletion or component removal, unlink both directions and invalidate affected readers. Apply the chosen missing-source policy. Expose active inputs, subscribers and revisions for diagnostics.

6. Run the [counter example](README.md#first-working-example) with direct writes and then with a bound signal. Capture the resolved text, bounds, dirty passes and pending wakeups after each commit.

## Acceptance and measurements

- [ ] Compare the direct and bound traces for equivalent observable output and idle behaviour without opening a window.
- [ ] Toggle between summary and detail. Editing the inactive branch schedules no label work. Switching back reads its latest value.
- [ ] For `B = 2A`, `C = 3A` and `D = B + C`, batch changes from A = 1 through 2 to 3. Observe only the final D = 15 after commit. Compare with fresh evaluation.
- [ ] Verify cycle paths, source deletion, failed evaluation and recovery. Reused slots inherit no subscriptions.
- [ ] Batch text and font changes into one shaping operation. An unchanged derived output triggers no extra layout or paint.
- [ ] Measure live nodes, edges, evaluations and downstream visits during bursts and repeated branch changes. Check that obsolete subscriptions do not accumulate.

**Open decisions for [ADRs](../adr/README.md)** — What should readers see after a missing source or failed binding? How do literal writes, rebinding, rollback and retry interact?
