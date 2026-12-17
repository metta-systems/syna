# Phase 15 — Limit work to changed UI state

[Host plan](../implementation-plan.md) · [Phase 14 measurements](14-frame-measurements.md) · [Input semantics](../adr/0014-input-dispatch.md)

Completed under [ADR 0021](../adr/0021-incremental-ui.md).

## Baseline

Apple M3, release benchmarks based on 8c822e4c. The frame budget is 8.33 ms at 120 Hz. Both [frame traces](../../../examples/counter-window/benches/frame/main.rs) use 101 samples after initial layout.

- [Unrelated buttons](15-buttons-before.csv). Each group contains one column, one button, its face and label. Alternate one column's fill while all controls are settled. At 100,000 entities, the median UI update took 47.50 ms and allocated 25,002 times despite zero measure and arrange visits. This excludes extraction and rendering.
- [Clipped bindings](15-bindings-host.csv). Retain every 20-pixel row and bind its color to the same signal. Exactly 20 rows intersect the 400-pixel viewport. With 100,000 rows, changing the signal reevaluated all 100,000 bindings in 112.01 ms median. The timed interval covers binding commit only. Keep the existing evaluation policy while measuring UI invalidation separately.
- [Hierarchy](15-hierarchy-host.csv). Moving one of 100,000 children required a median preorder rebuild of 0.32 ms in sequential order or 0.93 ms shuffled. The [phase 14](14-frame-measurements.md) branch move spent 30.56 ms in extraction on a different tree. Prioritize unnecessary scans before adding a structural index.

## Reproduce

```sh
SYNA_TRACE=buttons cargo bench -p counter-window --bench frame
SYNA_TRACE=bindings cargo bench -p counter-window --bench frame
cargo bench -p syna-world --bench hierarchy
cargo bench -p syna-input --bench dispatch
cargo bench -p counter-window --bench frame
```

## Results

The [dispatch trace](15-dispatch-host.csv) at 100k controls fell from [20.12 ms](14-dispatch-optimized.csv) to 0.032 ms median for release through commit. The worst-case hit still visits 100,000 candidates. Publishing the unchanged geometry visited zero entries.

The [button trace](15-buttons-host.csv) went from 25,002 allocations to one. Median UI update time fell from 47.50 ms to 292 ns. This measures the update after writing one existing background color. It excludes extraction, rasterization and presentation. All 101 measured updates visited zero widgets and zero geometry entries at each scale. Sub-microsecond results are sensitive to clock resolution.

[Scaled replay](15-frame-host.csv) uses the [phase 14 workloads](14-frame-measurements.md) with one additional counter for geometry visits. Each row has 101 samples. Times below include CPU rasterization when a journal was emitted.

| 100k entities | Phase 14 p99 ms | Phase 15 p99 ms | Geometry visits per commit |
| --- | ---: | ---: | ---: |
| Paint | 20.32 | 0.051 | 0 |
| Bound label, unchanged size | 20.66 | 0.064 | 0 |
| Inherited color | 42.77 | 12.35 | 0 |
| Reparent | 51.39 | 67.43 | 100,000 |
| Forced unchanged commit | 20.20 | 0.003 | 0 |
| 32 pointer moves and paint | 21.96 | 1.15 | 0 |
| Resize | 107.51 | 94.81 | 100,000 |

All 10k cases stayed below 8.33 ms at p99. At 100k, theme propagation, moves and resize remain over budget. Reparenting p99 increased in this run while the median stayed near 50 ms. Both move and resize still traverse the full tree for extraction and hit testing. The measured timings cannot establish displayed frame rates.

## Correctness

- Compare cached dispatch with forced publication after clipping, translation, reorder, reparenting, focus and capture changes, removal and resizing. Check direct Interactive edits and layout replacement separately.
- Check keyboard focus, bound button names, inherited palettes, animation completion and reveal teardown. The deterministic motion replay matches the phase 14 trace and returns to idle.
- Run the workspace tests, Clippy, host window smoke test and offscreen Metal replay. The scaled benchmark checks both alternating states against fresh worlds.
