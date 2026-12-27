# 0111 — Exercise Telegram and Matrix together

Accepted 2026-12-27 · [Phase 48](../plan/48-uvvy.md) · [D3](../plan/48-uvvy-decisions.md)

Require two live protocols in phase 48. A mail fixture alone would leave
concurrent synchronization, authentication and recovery untested. Prefer
existing asynchronous Rust clients. Keep exact dependencies subject to
the [integration probes](../plan/48-uvvy-decisions.md).

Offer one account entry point with protocol-specific login steps. The
adapter owns its session and exposes the next challenge to the UI. A
failure, cancelled login or logout on one account must leave the others
usable. Demonstrate concurrent reading, searching and delivery with both
services and reproduce failure paths with offline fixtures.
