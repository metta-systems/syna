# Phase 21 — Transforms and compositing

[Roadmap](../implementation-plan.md#native-editing-and-accessibility) · [Input](../adr/0014-input-dispatch.md) · [Motion](../adr/0018-animation.md) · [Paint](../adr/0026-rich-painting.md)

## Accepted design

[ADR 0027](../adr/0027-transforms-and-compositing.md) covers matrix order, group isolation and collapse. To rotate a subtree about a local pivot and fade the result, use the existing property system.

```rust
use syna::{core::PaintStyle, paint::Affine};

let tilt = Affine::rotate_about(-0.055, (300., 172.));
world.set(panel, PaintStyle::TRANSFORM, tilt).unwrap();
world.set(panel, PaintStyle::GROUP_OPACITY, 0.8).unwrap();
```

## Implementation steps

1. Compose each local matrix about the arranged origin, then apply authored translation and animated offset in parent space, then the parent transform. Keep measurement unchanged. Reset visual ancestry at window overlays and preserve logical event routes.
2. Share committed local-to-window mapping and its inverse across extraction, input and host queries. Test nested rotation, reflection, nonuniform scaling, shear, scrolling and translation. Keep translation-only updates inexpensive.
3. Retain transform and group boundaries even on containers without backgrounds. Keep rectangular and shaped clips in the space where they were authored. Compute conservative window damage from old and new ink, including strokes, shadows and removed descendants. Exercise rejected deltas and snapshot recovery.
4. Composite each group once in painter order on CPU and GPU. Use overlapping opaque siblings at 50% group opacity to verify the overlap stays at 50%. Verify nested groups, unchanged neighbors and partial redraws.
5. Inverse-map pointer positions for hit testing, capture, event-local coordinates and text selection. Project caret and text-run geometry into window coordinates for IME and accessibility. Apply physical scale once. Verify focus, capture and accessible bounds during collapse and recovery.
6. Extend the [document fixture](../../../examples/list-window/examples/painting.rs) with a rotated, scaled illustration and translucent siblings. Compare fresh and incremental frames at 1× and 1.5×. Test the chat editor after scrolling beneath a transformed parent.
7. Run [workspace validation](README.md#validation-across-phases). Compare the phase 20 rectangle, shadow and scrolling baselines and record group-update timings against 8.33 ms. Keep animation sampling on the UI thread.

## Verification

Run `cargo run --offline --release -p list-window --example painting -- --gpu`. Omit `-- --gpu` for CPU only. Compare `target/document-1.png` with `target/transformed-1.png` and the corresponding 1.5× images. The [fixture](../../../examples/list-window/examples/painting.rs) rotates a heading, scales and rotates a rounded illustration, nests opacity groups, collapses the illustration and restores it.

The [scene tests](../../../crates/syna-extract/tests/extraction.rs) check overlapping siblings, nested alpha, bitmap rotation, old and new ink damage, snapshot rejection and recovery, and a fixed parent clip over a sheared child. [Pointer tests](../../../crates/syna-input/tests/routing.rs) cover inverse coordinates through reflection and nonuniform scaling, capture cancellation and recovery. The [editor test](../../../examples/list-window/src/editing_tests.rs) scrolls a transformed list, checks caret and AccessKit text-run geometry at 1.5×, selects text and restores the draft after collapse.

### Rectangle baseline

On Apple M3 macOS arm64, `cargo bench --offline -p syna-extract --bench extract` still visited one entity and charged one 496-byte transaction for a solid edit at 1k, 10k and 100k entities. Initial publication validates the scene and collects damage directly. It skips painter sorting because all visible pixels are new.

Three paired runs of the phase 20 and phase 21 release benchmark binaries gave these medians at 100k entities. Each edit workload reports the median of five iterations per run.

| Workload | Phase 20 rerun | Phase 21 |
| --- | ---: | ---: |
| Initial extraction | 118.45 ms | 119.49 ms |
| One solid edit | 1.00 µs | 1.08 µs |
| 1,000 solid edits | 0.927 ms | 0.929 ms |

Before removing the first publication sort, phase 21 took 130.71 ms for initial extraction. The full 100k case still exceeds a frame. The earlier phase 20 record used a different run on the same host.

### Metal replay

Release build on the same host, based on phase 20 revision `5d1dc9a8`. Timings in milliseconds include UI work through offscreen GPU completion. They exclude readback and native presentation. The fixture timed 100 updates per effect at each scale. The chat replay timed 200 scrolls per scale.

| Workload | Scale | p50 | p95 | p99 | Phase 20 recorded p99 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Group opacity | 1× | 1.15 | 1.82 | 1.96 | — |
| Group opacity | 1.5× | 1.58 | 2.68 | 4.34 | — |
| Shadow | 1× | 1.30 | 1.77 | 2.58 | 1.65 |
| Shadow | 1.5× | 1.55 | 2.03 | 3.48 | 1.07 |
| Chat scroll | 1× | 2.33 | 3.36 | 4.03 | 2.60 |
| Chat scroll | 1.5× | 1.69 | 2.65 | 3.33 | 2.26 |

Shadow and scroll timings increased over the historical runs. These GPU measurements were unpaired. All sampled p99 values fit 8.33 ms. The native display reported 60 Hz. Both window smoke tests passed. Native IME candidate positioning and screen-reader speech under transforms remain manual checks.

An opacity-only edit emitted one 552-byte transaction. CPU frames from incremental and fresh extraction matched exactly. Retained Metal frames agreed with full redraws within one channel level. Across CPU and GPU fewer than 0.05% of pixels differed by more than 12 channel levels at each checkpoint. Workspace build, 134 tests, formatting and Clippy with warnings denied passed.
