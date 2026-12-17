# ADR 0012 — Shared shaped paragraphs

Accepted on 2026-12-17 for [phase 7](../plan/07-text.md).

## Decision

Use [syna-text](../../../crates/syna-text/src/lib.rs) for shaping and line layout. Adopt Parley 0.14 after checking mixed-direction fallback, wrapping and replay on both renderers. The host enables `std` and `complex-scripts` with defaults disabled. Pass font bytes explicitly in fallback order. Keep font discovery and renderer objects outside the text crate.

The host example supplies [Hack Regular](../../../examples/counter-window/licenses/Hack-Regular.txt) and [DejaVu Sans](../../../examples/counter-window/licenses/DejaVu.txt). Display a missing character as a square where available and otherwise use the face's missing glyph. Count misses for diagnostics.

## Consequences

The fixed-advance prototype counted Unicode scalars and could not represent contextual shaping. With `Layout::set_text`, measurement and rendering share an immutable paragraph with logical byte ranges, line metrics, ink bounds and visually ordered runs. Keep accessibility text in logical order. The original headless fixture retains its deterministic metrics when no font engine is installed.

Cache shaped layouts by text, size and scale within a font stack. Reflow on width changes and reuse the result on colour changes. Replacing the engine invalidates the font revision. The cache budget estimates Parley's private buffers and excludes results held by live labels.

[Parley supports allocator-backed no_std](https://docs.rs/parley/0.14.0/parley/). Track full-stack compatibility in the [deferred Vesper plan](../plan/phase-some-day-later.md#verify-text-portability-before-porting).
