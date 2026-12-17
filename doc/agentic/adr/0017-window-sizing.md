# ADR 0017 — Window sizing and layout negotiation

Accepted on 2026-12-17 for [phase 11.1](../plan/11.1-window-sizing.md).

Derive minimum, preferred and maximum client sizes from a designated layout root in logical pixels. Allow applications to tighten limits and choose an initial size. Recompute limits when intrinsic inputs change. The counter prefers 640 × 360 and has no maximum.

Keep these measurements independent of the current window size and the host API. The winit adapter sets initial bounds and updates changed limits without resetting the user's preferred placement or size. Treat limits as requests. Continue to lay out and clip to the actual drawable when smaller than requested.
