# 0061 — Optional component capabilities and layout delivery

Accepted 2026-12-19 · [Phase 32.4](../plan/32.4-component-capabilities.md) · [Service ownership](0054-component-capabilities.md)

**1A, 2A.** Put optional interfaces in `syna-components` below declarative mounting and re-export them through `syna`. Each implemented interface registers a separate typed ECS component on the owning entity. A missing interface is an ordinary failed lookup. Extending a single base trait or enumerating all widget types in the host would couple unrelated authors to new services.

Store conversion functions in ECS and borrow the live instances during routing. This keeps editing state, accessibility providers and viewport caches with their owners. Resolve commands up the hierarchy, validate delayed requests against the exact generation and drop transient composition with its owner. Hosts supply clipboard services and choose bindings and focus restoration.

**3A.** Keep component execution outside layout traversal. Publish allocated slots after arrangement and allow one additional layout pass when a component changes geometry. Finish before input publication. Measure the pass and the whole UI update against 8.33 ms without advancing animations twice.
