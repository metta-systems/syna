# ADR 0004 — World-local entity handles

Accepted on 2026-12-16.

## Decision

Keep `World` and `Entity` in `syna-world`. Each world owns a private registry. The handle contains a 32-bit slot index and a nonzero 32-bit generation. Callers must keep handles within the world that issued them.

## Lifetime and trade-offs

A handle is live when the slot exists, is occupied and has the same generation. Despawn vacates the slot and advances its generation before reuse. If the generation is already at its maximum, retire the slot permanently. This costs a slot on exhaustion and prevents a stale handle from matching a later occupant.

An explicit world ID could detect accidental cross-world use. We chose the eight-byte handle instead. Two worlds can issue equal handles, so a successful lookup cannot establish provenance. Keep separate mappings when transferring data between worlds.

See [phase 1](../plan/01-entity-storage.md) and the [registry](../../../crates/syna-world/src/registry.rs).
