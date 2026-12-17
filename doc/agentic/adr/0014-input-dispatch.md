# ADR 0014 — Input dispatch and focus

Accepted on 2026-12-17 for [phase 9](../plan/09-input-dispatch.md).

## Decision

Use one `syna-input` dispatcher per window. Translate winit input to timestamped logical events at the host boundary. Only explicitly interactive entities participate in targeting. Resolve the latest committed UI geometry using the same painter order, translations and clips as [scene extraction](0013-scene-extraction.md).

Route along the logical path in capture, target and bubble order. Keep propagation control independent of default prevention. Queue structural mutations until the route finishes. Recheck live generational handles and eligibility before activation.

Focus belongs to one control per window. Tab and Shift+Tab traverse eligible controls in logical order. Track each pointer independently and release capture on release or cancellation. Clear invalid state after disabling or removing a control and on window focus loss.

## Consequences

The UI stays responsive when rendering stalls. A pending frame can differ from the displayed image. Revisit presentation-time targeting during [animation](../plan/12-animation.md). Keep keyboard and pointer activation independent of the windowing backend so the same traces run headlessly.
