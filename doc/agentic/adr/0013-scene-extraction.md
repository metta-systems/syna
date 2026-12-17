# ADR 0013 — Automatic scene extraction

Accepted on 2026-12-17 for [phase 8](../plan/08-scene-extraction.md).

## Decision

Keep extraction in `syna-extract`, depending on `syna-core` and `syna-scene`.
The caller supplies the world, layout and successful frame result. Keep
the authoritative scene beside the UI and publish immutable transactions.

Pair each generational entity with a visual role. A background and individual
text runs have distinct identities. Ordering by vector position previously
transferred IDs between unrelated labels when decorations disappeared.
Use logical sibling order, drawing the background before content and children.
Apply clip and translation components to the subtree.

## Consequences

The UI can recover a rejected delta with a snapshot. Application returns
queue credit. Only an explicit retirement acknowledgement permits reuse
of a visual slot after its final GPU and compositor uses. This extends
[ADR 0010](0010-render-isolation.md) and keeps backend handles out of extraction.
