# Phase 7 — Text shaping and measurement

[Roadmap](README.md) · [Render isolation](06-render-isolation.md) · [Host decision](../adr/0011-host-ui.md)

**Goal** — Measure, wrap and draw a label from the same shaped text on both host renderers.

## Implementation steps

1. Capture the current half-em measurements in [layout](../../../crates/syna-core/src/layout.rs) and the separate glyph placement in [the CPU renderer](../../../crates/syna-render/src/cpu.rs). Preserve the phase 6 fixtures as a baseline for intentional changes.
2. Prototype Parley with explicit font bytes in a proposed `syna-text` crate. Compare its shaping, fallback, line breaking, bidirectional layout and dependency cost against the current simple Latin path. Keep system font discovery in the host.
3. Produce a reusable paragraph result with logical text ranges, lines, baselines, advances, ink bounds and positioned glyph runs per font. Feed line metrics into measurement and the same runs into Vello and vello_cpu. Keep accessibility text in logical order.
4. Separate shaping from width-dependent line layout where practical. Bound caches by memory. Track text, style, font revisions, scale and constraints. Allow colour-only edits to reuse glyph positions.
5. Exercise the counter with narrow windows and mixed scripts. Review changed bounds and reference frames before replacing any expectations.

## Acceptance and measurements

- [ ] Use reproducible fonts to cover combining marks, mixed right-to-left and left-to-right text, a fallback face, missing glyphs, empty text and wrapping at a boundary.
- [ ] Compare cached and fresh results after width, scale and font changes. Verify both renderers use identical run positions and clips.
- [ ] Report cold and warm shaping costs, line layout time, cache hits, evictions and retained bytes. Repeating an unchanged frame performs no text work.

**Decisions before implementation** — Confirm crate ownership, Parley adoption criteria, font sources and licensing, missing-glyph policy and the public measurement result.
