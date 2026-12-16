# Phase 2 — Ordered forest and traversal cache

[Plan](README.md) · [Entity storage](01-entity-storage.md) · [Hierarchy research](../hierarchical-ecs.md)

**Goal** — Move a label between containers while preserving sibling order and correct subtree ranges.

## Implementation steps

1. Build a reference forest from ordered child lists and an independent depth-first traversal. Include multiple roots, a deep chain and a wide container.
2. In `hierarchy/forest`, provide attach, detach, reorder and reparent operations. Validate live handles, destination siblings and the proposed ancestor chain before editing links. Reject cycles without changing either branch.
3. Maintain reciprocal parent, child and sibling links. Capture the old and new ancestor paths and the moved root for later invalidation. Apply the destruction policy from phase 1 to owned descendants and clear non-owning links.
4. In `hierarchy/traversal`, derive preorder entries, depths, exclusive subtree ends and entity positions. Invalidate positions on structural edits and rebuild once per batch before any indexed read.
5. Expose parent-first and descendant-first walks. Use explicit postorder where sibling order matters. Reuse the logical forest for layout until a concrete example needs different edges.

## Acceptance and measurements

- [ ] Compare random edit sequences with the reference forest after each batch. Check root order, reciprocal links, unique parents, depth and every subtree interval.
- [ ] Exercise first and last child moves, same-parent reorder, self-parenting, ancestor cycles, stale handles and destruction followed by slot reuse. Rejected edits leave the prior traversal intact.
- [ ] For preorder `A B C D E F` with C and D under B, verify B spans `[1, 4)`. Move D elsewhere and confirm the next lookup reflects the move.
- [ ] Measure repeated reparenting, rebuild time and traversal locality separately. Compare individual edits with batched edits.

**Open decisions for [ADRs](../adr/README.md)** — Which relationships own children? What happens on parent destruction? When does measured rebuild cost justify a different cache strategy?
