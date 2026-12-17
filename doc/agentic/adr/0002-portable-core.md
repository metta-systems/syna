# ADR 0002 — Keep the core independent of the OS

Accepted on 2026-12-16 for the core design. The host prototype is the proposed first implementation.

## Decision

Develop identity, storage, hierarchy, properties, layout, scheduling and bindings independently of any OS. Defer platform choices until a working example shows which services the UI needs.

## Rationale

Starting with Vesper integration would make basic experiments depend on a particular runtime and evolving compositor interfaces. Designing a general platform abstraction now would require guessing what the core needs. A small host driver can exercise the mechanisms with ordinary data and reproducible inputs.

## Consequences

- [Phases 1–5](../plan/README.md) can run headlessly. The driver supplies edits, time, constraints and text metrics. The core returns observable state, changes and scheduling requests. Leave allocator policy, threading and any `no_std` requirement open.
- [Phase 6](../plan/06-render-isolation.md) adds an optional host renderer. Keep window handles and GPU objects outside the shared model and scene journal.
- [Deferred Vesper integration](../plan/phase-some-day-later.md) compares the host example with Vesper’s actual services. Revisit assumptions about allocation, timing and resource lifetimes there. Host results alone cannot establish target compatibility.

The [native graphics API decision](0001-vesper-graphics-api.md) still applies to Vesper integration.
