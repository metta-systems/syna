# ADR 0026 — Paint layers and subtree clips

Accepted on 2026-12-17 for [phase 20](../plan/20-rich-painting.md).

## Decisions

1. Share geometry, brushes and strokes in [syna-paint](../../../crates/syna-paint/src/lib.rs). This keeps core independent of the scene transaction protocol. Reuse Kurbo for curves, bounds and nonzero winding. Vello resources stay in the backends.
2. Expose ordered `PaintStyle::LAYERS` through the existing property system. A fixed property per effect would limit repeated fills and author-defined order. Draw the existing solid background first, then layers in array order, the bitmap, text decorations, glyphs and children.
3. Apply `PaintStyle::SHAPE_CLIP` to the entity and its descendants. Support rounded rectangles and closed paths from the start. Use the same local coordinates and winding rule for [pointer targeting](0014-input-dispatch.md) and rendering.

## Consequences

Layer and shape coordinates start at the arranged box origin in logical pixels. A clip creates a retained anchor even without a background. Layout and existing rectangular clips still apply. A shadow expands ink and damage, leaving layout size and pointer bounds unchanged.

Layer identity follows the entity and layer index. Paths are immutable shared arrays. Charge the layer or clip descriptor and every path element to the [transfer budget](0020-bounded-staging.md). Publish only reassembled, validated transactions.

The initial brushes use straight-alpha RGBA8 and two endpoint colors for linear and radial gradients. Strokes have round joins and caps. Shadows use a rounded box with an explicit offset in its coordinates. Per-visual opacity remains in effect until phase 21.
