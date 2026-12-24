# Phase 46 — General SVG images

[Roadmap](../implementation-plan.md) · [SVG decision](../adr/0095-svg.md) · [Portable paint](../adr/0026-rich-painting.md) · [Bounded staging](../adr/0020-bounded-staging.md)

Keep the button icon cache independent. General images must retain geometry
across zoom, display scale changes and repeated instances.

## 46.1 — Import and validation

Follow [ADR 0103](../adr/0103-vector-images.md) for sources, geometry and diagnostics.
Parse self-contained SVG behind the optional feature. Preserve intrinsic size,
viewBox alignment, nested transforms, fill rules, stroke settings, gradient
stops and clips. Bound source bytes, expansion depth, paths and stops.

**Check** Exercise nonzero viewBox origins, holes, nested clips, malformed
input, excessive expansion and external references. Verify a failed reload
leaves the previous revision usable.

## 46.2 — Assets, layout and scene transfer

Bind a revisioned asset to multiple entities. Use intrinsic dimensions for
measurement and the arranged bounds for fitting. Keep shared geometry in
source coordinates. Account for all variable payloads in transfer and recovery.

**Check** Resize one instance, replace the shared source and remove each
instance independently. Verify geometry reuse, affected bounds, old scene
lifetime and atomic recovery with a small queue.

## 46.3 — Rendering and application checks

Draw through the CPU and GPU backends. Exercise the same source through ECS
and the Flutter image adapter using a gallery-sized image.
Compare against an independent raster reference at fractional zoom and
multiple display scales. Include transformed strokes and clipped gradients.

**Check** Compare incremental damage with full repaint. Report pixel
differences, import time, repeated-frame costs and stripped release size
with and without vector support. Check the dependency graph with SVG off.

## Verification

The staging regression interrupts a large vector stream, replays a complete
snapshot through 1 KiB chunks and rejects an invalid transaction atomically.
A2UI accepts registered vector sources through the same container property
and leaves unknown keys unresolved. Run `cargo test -p syna-a2ui --test surface`.


The [image guide](../../../crates/syna-assets/README.md) describes the API,
migration and supported SVG subset. Run these checks from the workspace root.

```sh
cargo test -p syna --features svg,wgpu,reload --test svg -- --nocapture
cargo test -p syna --features svg,wgpu --test svg -- --ignored --nocapture
cargo test -p syna-render --lib staging::
cargo test -p syna-flutters --test tree fitted_vector
cargo tree -p syna -e normal --no-default-features
```

On macOS arm64, compare resvg with CPU and offscreen Metal using a 64-unit
source fitted at 1.25× and display scales of 1×, 1.5× and 2×. The gradient
fixture includes a nonzero viewBox, a clipped group, opacity and an even-odd
hole. App Center currently bundles PNGs. The Flutter gallery test therefore
uses the repository's [Open artwork](../../../doc/icons/open-lift.svg), with
a dashed seam, and swaps the vector for its bitmap on the same fitted leaf.

| Mean absolute premultiplied channel error out of 255 | 1× | 1.5× | 2× |
| --- | ---: | ---: | ---: |
| CPU gradient | 0.596 | 0.402 | 0.324 |
| CPU Open | 1.532 | 0.749 | 0.542 |
| Metal gradient | 1.246 | 0.873 | 0.665 |
| Metal Open | 1.612 | 0.803 | 0.575 |

GPU damage replay and full repaint agreed within one channel step after
premultiplication. A separate CPU test checks every pixel of a letterboxed
image with two nested clips. Reload tests switch a bitmap to SVG, reject a
mask while preserving the previous revision, then install a corrected SVG.

### Release probe

Build `cargo build --release -p syna --example image` with and without
`--features svg`. Run each binary and compare stripped copies. On macOS arm64
the bitmap-only example occupied 7,011,384 bytes. The SVG comparison build
occupied 7,989,224 bytes including both the native importer and the resvg
icon rasterizer. The default Syna runtime dependency graph excludes both
usvg and resvg.

One local run averaged 93.9 µs per SVG import over 100 repetitions. For 200
CPU frames at 256 × 256, the same artwork took 223 / 226 µs p50 / p95 from
a cached 64 × 64 bitmap and 265 / 278 µs from shared vector geometry.
These timings include frame allocation and exclude GPU presentation.
