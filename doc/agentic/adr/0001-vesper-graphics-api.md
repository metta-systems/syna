# ADR 0001 — Native Vesper graphics API

Accepted on 2026-12-16 for the Vesper API direction. The compatibility shim remains tentative.

## Decision

Vesper will provide its own graphics API modelled on wgpu. Its interface and semantics may differ from wgpu. A compatibility shim will likely allow wgpu clients to use the native API. Its availability, coverage and use by Syna remain open.

## Consequences for Syna

[Phase 6](../plan/06-render-isolation.md) proposes wgpu for host rendering. Keep wgpu handles and submission details inside the backend so the shared scene format can be replayed against either API.

[Deferred Vesper integration](../plan/phase-some-day-later.md) can integrate directly with Vesper or reuse the host renderer through the shim if it becomes available. Direct integration exposes native operations and requires target-specific code. The shim could reduce duplication where it preserves the operations Syna needs.

Compare both paths when feasible using the same scene traces. Check rendering, surface handoff, completion and resource lifetime before comparing copy costs and latency. Native integration can proceed independently of the shim.
