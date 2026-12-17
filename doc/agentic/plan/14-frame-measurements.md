# Phase 14 — Host frame measurements

Measured 2026-12-17 on Apple M3, 24 GiB, arm64 macOS 27.2.1, Rust 1.100.0, optimized Cargo bench and release builds. The target is **120 Hz**, or 8.33 ms per frame. The test window reported a 60 Hz monitor. These results establish CPU and offscreen budgets. Actual 120 Hz presentation needs a suitable display and presentation timestamps.

## Where the time goes

The [dispatch replay](../../../crates/syna-input/benches/dispatch.rs) preserves the [original workload](../research-coverage.md). Release the pointer over the backmost of 100,000 interactive roots and change its background. The original 11-sample median was 39.9 ms. The [new baseline](14-dispatch-host.csv) measured 24.52 ms over 101 samples. Host timing varies, so compare only the paired phase 14 measurements.

| Release through input commit | p50 ms | p95 ms | p99 ms |
| --- | ---: | ---: | ---: |
| Before | 24.52 | 25.17 | 25.24 |
| After | 20.12 | 21.62 | 23.07 |

Before optimization, median dispatch took 33 µs and publishing input geometry took 24.48 ms. A separate Xcode Instruments Time Profiler recording included Dispatcher::commit in 2,674 of 2,858 stacks and Layout::paint_geometry in 1,673. Counts overlap. The profile includes setup.

[Property resolution](../../../crates/syna-world/src/property/mod.rs) now skips registry searches when no theme overrides exist. Non-inheriting fields skip parent lookup. The [optimized replay](14-dispatch-optimized.csv) improved median time by 18%. At 10,000 controls p99 was 1.30 ms. At 100,000, geometry publication alone still took 20.07 ms at p50.

## Scaled CPU replay

[Frame measurements](14-frame-host.csv) include edits through synchronous CPU output. Each fixture has a background, a bound shaped label under a movable branch, two parent roots and the remaining entities as translated interactive roots. This stresses traversal with few painted visuals. The surface is 160 × 64 or 176 × 64. Each workload alternates between two states, checked against independent fresh worlds. Each frame also checks the applied scene against extraction.

| Workload | 10k p99 ms | 100k p50 ms | 100k p99 ms |
| --- | ---: | ---: | ---: |
| Paint | 1.54 | 18.35 | 20.32 |
| Bound label | 1.64 | 18.75 | 20.66 |
| Inherited color | 2.91 | 35.59 | 42.77 |
| Move branch | 3.24 | 50.07 | 51.39 |
| Forced unchanged commit | 1.23 | 18.41 | 20.20 |
| 32 pointer moves and paint | 1.35 | 20.08 | 21.96 |
| Resize | 6.01 | 94.22 | 107.51 |

An unchanged commit had zero layout passes, journal bytes and deadlines. The benchmark explicitly calls input commit even then. The [animation replay](14-motion-host.csv) schedules no idle frames. Active animations now request 120 Hz instead of 60 Hz. The deterministic trace had 45 timer updates without measurement or arrangement.

At 100k, reparenting caused 100,000 extraction visits and 30.56 ms median extraction. Resize spent 43.72 ms in layout and 31.07 ms in extraction. Peak requested Rust heap during resize was 110,063,332 bytes. The benchmark allocator includes process-wide Rust allocations and excludes native and GPU allocations. It adds measurement overhead.

## Rendering and presentation

[Backend replay](14-render-host.csv) alternates a bound label in a five-entity UI with one button at 320 × 180. The UI update includes widget styling, layout and input publication. The scaled trace measures layout and input separately. Binding commit is timed explicitly before layout, which also performs its regular empty commit. Extraction includes local scene application. The apply column measures the second scene.

- CPU signal change through rasterization took 0.050 ms median and 0.062 ms p99. Offscreen Metal took 1.00 ms median and 2.22 ms p99 including blocking device completion. The final retained GPU image matched a full redraw.
- The worker trace gates the first render during 32 writes. Two queued transfers and one pending write used 480 bytes. Three wakeups drained the burst to the expected scene in 24 µs p99 after release. The callback clones the scene without rasterizing.
- [Window smoke trace](14-present-host.csv) captured 21 presentation requests including startup and resize. Surface acquisition and blit encoding took 12.63/14.35/14.65 ms at p50/p95/p99. The present call took 35/53/303 µs. The small sample makes p99 the maximum. Queue submission, display scanout and compositor latency are separate. Do not add these times to the offscreen workload.

## Reproduce

Run each command separately from the repository root. The [frame benchmark](../../../examples/counter-window/benches/frame/main.rs) defaults to 101 samples after setup. Set SYNA_SAMPLES to shorten a diagnostic run. CSV percentiles use nearest ranks. Each stage is sorted independently.

```sh
cargo bench -p syna-input --bench dispatch
cargo bench -p counter-window --bench frame
SYNA_TRACE=worker cargo bench -p counter-window --bench frame
SYNA_TRACE=gpu cargo bench -p counter-window --bench frame
cargo run --release -p counter-window -- --motion
SYNA_TRACE_PRESENT=1 cargo run --release -p counter-window -- --smoke
cargo run --release -p counter-window -- --offscreen
```

For CPU sampling, launch the dispatch executable printed by Cargo in Instruments with the Time Profiler template. The window trace prints epoch, physical dimensions, acquisition plus blit encoding and present-call time in nanoseconds on stderr.

## Next measurements

For [phase 15](../implementation-plan.md), reuse input geometry across paint-only commits and check hits, focus, clipping and capture against full rebuilds. Then address structural extraction and resize costs. Repeat at 120 Hz on capable hardware and measure frame intervals, missed deadlines and displayed latency before claiming the target.
