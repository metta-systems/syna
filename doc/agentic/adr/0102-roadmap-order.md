# 0102 — Order the remaining implementation work

Accepted 2026-12-24 · [Implementation plan](../implementation-plan.md)

The user selected a single priority order for phases 46–55. This replaces
the parallel scheduling in [ADR 0101](0101-uvvy-metta.md). Begin with SVG
images and App Center, then build cross-platform Uvvy and test Syna on
Metta. Follow with desktop verification and performance, mobile and web
hosts, A2UI interoperability, then PDF and Mermaid fidelity.

Use the desktop Uvvy workflow to identify portable UI requirements early.
Record mobile and web blockers against their host phases. Keep the first
Metta test independent of Uvvy services.
