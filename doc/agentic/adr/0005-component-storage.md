# ADR 0005 — Explicit components and storage policy

Accepted on 2026-12-16.

## Decision

Types opt in by implementing `syna_world::Component`. The associated constant `STORAGE` defaults to `Storage::Sparse`. Components can select `Storage::Paged { page_size: 512 }` for a paged index or `Storage::Marker` for zero-sized membership. The page size here is illustrative.

## Rationale

An explicit implementation keeps the policy with the type. Automatic registration of every type would need a separate policy mechanism. Runtime registration would require each application to configure its world before use.

## Consequences

Each world creates a store on first insertion. Callers use the same typed operations for all policies. The registry tracks attached types so despawn can remove their values before recycling the slot. The [counter](../../../examples/counter/src/main.rs) pairs a label with a visibility marker.

The [phase 1 measurements](../plan/01-entity-storage.md) will guide policy choices for individual components.
