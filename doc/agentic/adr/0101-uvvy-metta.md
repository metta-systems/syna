# 0101 — Prioritize desktop Uvvy and Metta testing

Accepted 2026-12-24 · [Implementation plan](../implementation-plan.md)

[ADR 0102](0102-roadmap-order.md) supersedes the scheduling and expands Uvvy to all six platforms.

The user selected two goals. Develop Uvvy for desktop and integrate the
Metta host and rendering path far enough to test Syna on the target.
This schedules the integration left open in [ADR 0011](0011-host-ui.md).

Use a small counter to exercise the target independently of Uvvy services.
Start with software rendering on compositor surfaces. Neither a full GPU
backend nor mobile and web parity is a prerequisite for these goals.
Keep Uvvy product decisions and the target adapter API open until their
respective first phases establish requirements.
