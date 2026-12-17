# Phase 9 — Input dispatch and focus

[Roadmap](README.md) · [Scene extraction](08-scene-extraction.md) · [Logical ownership](../adr/0006-logical-forest.md)

**Goal** — Route pointer and keyboard events to a specific control. Clicking empty space leaves the count unchanged.

## Implementation steps

1. Translate [winit events](../../../examples/counter-window/src/main.rs) at the host boundary. Record replayable pointer IDs, positions, buttons, key transitions, modifiers, focus changes and timestamps. Convert physical coordinates to layout units once.
2. Derive hit regions from committed geometry, clips, transforms, visibility and painter order. Resolve overlaps front to back and exclude decorative visuals. Associate each region with its owning entity.
3. Build a logical ancestor path. Dispatch capture, target and bubble phases. Distinguish stopping propagation from cancelling the default action. Validate handles if handlers remove or move nodes.
4. Track pointer capture per pointer and keyboard focus per window. Handle release, cancellation, focus loss, disabled nodes and despawn. Define Tab and Shift+Tab navigation.
5. Replace the global increment handler with a targeted action. Replay the same event trace headlessly and through the window.

## Counter replay

At 640 × 360 and scale 1, use the translated count viewport as the control. Its origin is (198, 163) and its size is 244 × 52. This keeps the target stable when the [label shrinks](07-reference/counter.csv). The heading, hint and accent rectangles are decorative.

| Input sequence | Expected result |
| --- | --- |
| Press and release at (10, 10) | Count stays at 0 |
| Press at (208, 173), drag outside and release | Press arrives at local (10, 10). Capture delivers release to the control, then ends without activation |
| Press and release at (208, 173) | Focus the control and increment once |
| Press Space, repeat, release | Increment once more |
| Press inside, lose window focus, then release | Clear capture and focus. Count stays at 2 |

Replay at scale 2 with doubled physical dimensions and pointer coordinates. Compare logical targets, local coordinates and actions. Use a separate two-control fixture for traversal, cancellation and removal during dispatch.

## Acceptance and measurements

- [x] Check phase order and local coordinates in nested, clipped, overlapping and scrolled controls at two display scales.
- [x] Drag outside a captured control, cancel, then reuse its entity slot. No later input reaches the stale target.
- [x] Verify keyboard activation, focus traversal, event cancellation and focus loss. Record hit-test visits, dispatch depth and input-to-commit latency.

## Results

Completed 2026-12-17 under [ADR 0014](../adr/0014-input-dispatch.md). Run `cargo run -p counter-window` and click the count or focus it with Tab and release Space or Enter. Mint text indicates focus. The automated window replay (`--smoke`) finished at count 2 after resize and restore on a 2× display. The headless tests check the physical-to-logical conversion at both scales and the nested route in logical coordinates. The host scales the logical render target to the physical surface, which can soften text at high DPI.

Run `cargo bench -p syna-input --bench dispatch` to reproduce the [host measurements](09-input-host.csv). Each row reports the median of 11 primary releases in an optimized macOS arm64 build. The backmost root is the only hit, forcing a scan of every interactive rectangle. Dispatch depth is one. Total time includes dispatch, a background change, layout update, extraction and input geometry refresh. It excludes rendering and presentation.

| Controls visited | Dispatch | Input to commit |
| ---: | ---: | ---: |
| 1,000 | 1.21 µs | 0.23 ms |
| 10,000 | 5.42 µs | 1.78 ms |
| 100,000 | 53.04 µs | 31.46 ms |

Hit testing scans a contiguous list front to back. Captured motion skips the scan. The dispatcher rebuilds geometry even on paint-only commits. For large trees, profile incremental refresh before adding a spatial index.
