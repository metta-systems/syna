# Phase 2 — Ordered forest and traversal cache

[Plan](README.md) · [Entity storage](01-entity-storage.md) · [Hierarchy research](../hierarchical-ecs.md)

**Goal** — Move a label between containers while preserving sibling order and correct subtree ranges.

[ADR 0006](../adr/0006-logical-forest.md) records ownership and cache semantics. The [counter](../../../examples/counter/src/main.rs) moves a label from the toolbar to the sidebar and destroys the toolbar before updating the text.

## Implementation steps

1. Build a reference forest from ordered child lists and an independent depth-first traversal. Include multiple roots, a deep chain and a wide container.
2. In `hierarchy/forest`, provide attach, detach, reorder and reparent operations. Validate live handles, destination siblings and the proposed ancestor chain before editing links. Reject cycles without changing either branch.
3. Maintain reciprocal parent, child and sibling links. Capture the old and new ancestor paths and the moved root for later invalidation. Apply the destruction policy from phase 1 to owned descendants and clear non-owning links.
4. In `hierarchy/traversal`, derive preorder entries, depths, exclusive subtree ends and entity positions. Invalidate positions on structural edits and rebuild once per batch before any indexed read.
5. Expose parent-first and descendant-first walks. Use explicit postorder where sibling order matters. Reuse the logical forest for layout until a concrete example needs different edges.

## Acceptance and measurements

- [x] Compare random edit sequences with the reference forest after each batch. Check root order, reciprocal links, unique parents, depth and every subtree interval.
- [x] Exercise first and last child moves, same-parent reorder, self-parenting, ancestor cycles, stale handles and destruction followed by slot reuse. Rejected edits leave the prior traversal intact.
- [x] For preorder `A B C D E F` with C and D under B, verify B spans `[1, 4)`. Move D elsewhere and confirm the next lookup reflects the move.
- [x] Measure repeated reparenting, rebuild time and traversal locality separately. Compare individual edits with batched edits.

## Host measurements

Run `cargo test -p syna-world --test hierarchy` for the [reference comparisons](../../../crates/syna-world/tests/hierarchy.rs). Run `cargo bench -p syna-world --bench hierarchy` for the [benchmark](../../../crates/syna-world/benches/hierarchy.rs). The [initial CSV](02-hierarchy-host.csv) records medians of seven samples on macOS arm64 with Rust 1.100.0, optimised bench profile.

Move children between two roots. Compare reading the traversal after each move with reading it once after 100 moves. The two orders use the same component insertion sequence. The shuffled case changes sibling order with seed 42.

| 100,000 children | Sequential | Shuffled |
| --- | ---: | ---: |
| Move only, shallow tree | 61 ns | 60 ns |
| Rebuild after one move | 586 µs | 1,496 µs |
| Move and rebuild per edit, batch of 1 | 590 µs | 1,500 µs |
| Move and rebuild per edit, batch of 100 | 5.8 µs | 14.9 µs |
| Sum cached depths, full scan | 35 µs | 35 µs |
| Sum component values in preorder, full scan | 1,341 µs | 1,925 µs |

Batch edits before requesting traversal. The flat depth scan stayed similar across orders, while scattered component access and rebuilding took longer. Keep the lazy rebuild for the prototype. Revisit it if real workloads need indexed reads between frequent edits. These shallow trees exclude long ancestor paths, and densely allocated handles understate the position table cost after heavy churn.
