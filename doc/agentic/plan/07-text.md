# Phase 7 — Text shaping and measurement

[Roadmap](README.md) · [Render isolation](06-render-isolation.md) · [Host decision](../adr/0011-host-ui.md)

**Goal** — Measure, wrap and draw a label from the same shaped text on both host renderers.

See [ADR 0012](../adr/0012-shaped-text.md) for the font and paragraph contract.

## Implementation steps

1. Capture the current half-em measurements in [layout](../../../crates/syna-core/src/layout.rs) and the separate glyph placement in [the CPU renderer](../../../crates/syna-render/src/cpu.rs). Preserve the phase 6 fixtures as a baseline for intentional changes.
2. Prototype Parley with explicit font bytes in [syna-text](../../../crates/syna-text/src/lib.rs). Compare its shaping, fallback, line breaking, bidirectional layout and dependency cost against the current simple Latin path. Keep system font discovery in the host.
3. Produce a reusable paragraph result with logical text ranges, lines, baselines, advances, ink bounds and positioned glyph runs per font. Feed line metrics into measurement and the same runs into Vello and vello_cpu. Keep accessibility text in logical order.
4. Separate shaping from width-dependent line layout where practical. Bound caches by memory. Track text, style, font revisions, scale and constraints. Allow colour-only edits to reuse glyph positions.
5. Exercise the counter with narrow windows and mixed scripts. Review changed bounds and reference frames before replacing any expectations.

## Baseline before shaping

On 2026-12-17, `cargo run --offline -p counter` reproduced the [phase 6 trace](06-reference/counter.csv). The eight characters in `Count: 0` occupy 72 × 18 at size 18. After incrementing, `Count: 1` occupies 64 × 16 at size 16. The repeated write runs zero passes and requests no wakeup.

The phase 6 layout counted Unicode scalar values and used a baseline of 0.8 em. The renderer independently advanced by 0.5 em and drew at 82% of the requested size. Use `é` and `e` followed by U+0301 to expose the difference between scalar count and shaped advance. The old formula assigned the second spelling twice the width.

A character-map check with `ttf-parser` found that Hack Regular from `epaint_default_fonts` 0.36.2 covers the counter and combining example. None of the four bundled faces covers the entire Arabic sample `مرحبا` or Hebrew sample `שלום`. Supply a reproducible fallback face for the mixed-direction test and verify shaping separately from coverage.

## Acceptance and measurements

- [x] Use reproducible fonts to cover combining marks, mixed right-to-left and left-to-right text, a fallback face, missing glyphs, empty text and wrapping at a boundary.
- [x] Compare cached and fresh results after width, scale and font changes. Verify both renderers use identical run positions and clips.
- [x] Report cold and warm shaping costs, line layout time, cache hits, evictions and retained bytes. Repeating an unchanged frame performs no text work.

## Host results

Run `cargo run -p counter-window -- --cpu` for CPU replay or `--offscreen` for the additional GPU checks. The [new trace](07-reference/counter.csv) records outward-rounded visual bounds of 87 × 21 and 78 × 19. Compare [initial](07-reference/counter-1.png) and [updated](07-reference/counter-2.png) frames with the preserved [phase 6 baseline](06-reference/counter.csv). The 188-pixel-wide replay wraps a Latin, Hebrew and Arabic heading. Both renderers clip the same positioned runs. The test allows one pixel of coverage difference at glyph edges.

Run `cargo bench -p syna-text --bench paragraph`. On macOS arm64 with Rust 1.100.0, optimised profile, working copy based on `f037f090`, each of 1,000 distinct mixed-script strings was laid out twice at width 300 and once at 90. The font context was shared. New strings exclude engine startup costs.

| Operation | Median | p95 |
| --- | ---: | ---: |
| New shaping and line layout | 21.75 µs | 38.21 µs |
| Same-width cache hit | 0.167 µs | 0.292 µs |
| Width-only reflow and glyph extraction | 12.33 µs | 19.50 µs |

The 256 KiB cache recorded 1,000 shapes, 2,000 line layouts, 1,000 hits, 954 evictions and 260,084 estimated bytes. The workspace lockfile gained 29 packages, including the example font dependency. The host currently supports single-face fonts. Verify allocation, toolchain and feature requirements separately during [Vesper integration](phase-some-day-later.md#verify-text-portability-before-porting).
