# 0052 — Component-owned contracts and typed access

Accepted 2026-12-19 · Phases [32.2](../plan/32.2-unified-composition.md) · [32.4](../plan/32.4-component-capabilities.md) · [32.6](../plan/32.6-markdown-migration.md)

**3A+C.** Components and independent layout libraries supply their properties, events, attached placement contracts and mounting behavior. Applications register these contracts. Offer optional generated Rust accessors for application-facing bindings and commands. Runtime loading must work without generated accessors.

A central list of all controls would couple the compiler to every layout and widget. Check that an external component works without compiler changes and that moving controls leaves public bindings intact.
