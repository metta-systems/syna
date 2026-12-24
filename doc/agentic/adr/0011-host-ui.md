# ADR 0011 — Continue UI development on the host

Accepted on 2026-12-17.

The scheduling decision is superseded by [ADR 0101](0101-uvvy-metta.md).

## Decision

Continue on the host through [text](../plan/07-text.md), [scene extraction](../plan/08-scene-extraction.md), [input dispatch](../plan/09-input-dispatch.md), [widgets](../plan/10-widgets.md), [flexible layout](../plan/11-flexible-layout.md) and [animation](../plan/12-animation.md), in that order. Keep [Vesper integration](../future-plan.md) unscheduled.

## Rationale and consequences

The [phase 6 counter](../../../examples/counter-window/src/counter.rs) still assembles visuals manually and uses fixed glyph advances. Its window handles activation globally. Porting it now would carry these shortcuts into a second host.

Use the same application to exercise the public UI API with deterministic input, CPU replay and a GPU window. Preserve the headless checks and [backend boundary](0010-render-isolation.md). Revisit Vesper only when explicitly scheduled. The host sequence leaves library selection, crate boundaries and public APIs open for per-phase decisions.
