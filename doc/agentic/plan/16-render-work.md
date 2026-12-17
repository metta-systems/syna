# Phase 16 — Rendering small edits

Completed within the existing [render isolation decision](../adr/0010-render-isolation.md). Public APIs, epoch publication and resource retirement are unchanged.

## Measurements

The [phase 14](14-frame-measurements.md) widget trace spent most of its draw time rendering a small scene. To isolate how cost grows with painted content, the [new benchmark](../../../examples/counter-window/benches/frame/painted.rs) changes one 8 × 8 cell in an 800 × 800 image with 100, 1,000 or 10,000 visible solids. Each case warms up once and records 101 edits. Tests ran on the Apple M3 host using the optimized bench profile and the phase 15 runtime at 4ae94084 as the baseline.

[Recorded results](16-render-host.csv) for 10,000 visuals, in milliseconds.

| Operation | Baseline p50 | Final p50 | Baseline p99 | Final p99 |
| --- | ---: | ---: | ---: | ---: |
| Full CPU frame | 5.038 | 1.804 | 5.294 | 1.966 |
| Retained Metal draw through completion | 3.179 | 1.472 | 6.254 | 2.233 |
| Scene clone, CPU run | 0.095 | 0.083 | 0.169 | 0.188 |
| Scene flatten, CPU run | 0.552 | 0.170 | 0.591 | 0.188 |
| GPU command encoding, serialized run | 1.155 | 0.295 | 1.254 | 0.339 |
| Scratch rendering, serialized run | 1.835 | 1.047 | 2.255 | 2.123 |
| Damage copy, serialized run | 0.210 | 0.214 | 0.515 | 0.902 |

Clone and flatten are independent probes. The diagnostic GPU run adds waits after rasterization and copy submission. Its wall times include submission and synchronization overhead. Do not sum those measurements or treat them as hardware timestamps. One redundant copy was removed, but isolated copy time did not improve. The draw measurements exclude input, extraction and display presentation.

## Changes and limits

- [Scene flattening](../../../crates/syna-scene/src/lib.rs) reserves output capacity and checks adjacent slot numbers in the ordered visual map. Two live generations of one slot still reject the whole transaction.
- [CPU rendering](../../../crates/syna-render/src/cpu.rs) fills the snapped intersection of solid bounds and clip directly. Text retains its clip layer. The CPU reference still produces a fresh image each time.
- [GPU rendering](../../../crates/syna-wgpu/src/lib.rs) skips commands outside the enclosing damage rectangle, preserving painter order for overlapping visuals. It copies individual regions and skips consecutive duplicates. Pixel bounds include a one-pixel fringe because Metal can leave RGB values under zero alpha near edges.
- Both paths still flatten the scene. The GPU retains a full-size scratch texture and clones the scene for retirement. Widely separated edits can include most of the viewport. The measured workload stayed below 8.33 ms without another cache or index. Structural edits and layout costs from [phase 15](15-incremental-ui.md) remain separate.

## Reproduce

```sh
SYNA_TRACE=painted cargo bench -p counter-window --bench frame
SYNA_TRACE=painted-gpu cargo bench -p counter-window --bench frame
SYNA_TRACE=painted-gpu SYNA_TRACE_RENDER=1 cargo bench -p counter-window --bench frame
cargo run --release -p counter-window -- --offscreen
cargo run --release -p counter-window -- --smoke
```

The diagnostic run writes epoch, copy count, encoding, scratch and copy nanoseconds to stderr. Discard epoch 2 in each group as warmup. The [nine-step replay](../../../examples/counter-window/src/damage.rs) covers overlap, recoloring, movement, clipping, removal, resize, fractional scale, rejected deltas and snapshot recovery. CPU pixels match an independent rectangle reference. Retained and full GPU images match byte-for-byte. The CPU/GPU comparison ignores RGB only where both alpha values are zero.
