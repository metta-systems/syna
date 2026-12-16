# ADR 0006 — Logical ownership and traversal

Accepted on 2026-12-16.

## Decision

Keep the ordered logical forest inside `syna-world`. The [World API](../../../crates/syna-world/src/hierarchy/mod.rs) coordinates link edits with entity lifetimes and owns the lazy traversal cache.

Each logical parent owns its children. Despawning a subtree destroys descendants before their parent, including attached components. To keep a branch alive, detach it or move it to another parent first. Future visual and semantic relationships are non-owning. Layout can follow the logical tree until it needs different edges.

## Rationale and consequences

Automatic subtree destruction keeps a container’s lifetime tied to its contents. Promoting every child to a root on destruction would require callers to clean up orphaned controls. Explicit detach makes the exception visible.

New entities start as roots. Attach appends a child, detach appends a root, and reparent can insert before a specified sibling. Validate the move before editing links. Return the old and new ancestor paths for incremental invalidation.

Rebuild preorder, subtree intervals and sibling-preserving postorder on the first traversal read after edits. This lets a batch share one rebuild. The [phase 2 measurements](../plan/02-ordered-forest.md) track the cost of interleaving edits and reads.
