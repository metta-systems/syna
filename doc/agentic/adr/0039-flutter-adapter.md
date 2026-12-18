# ADR 0039 — Flutter compatibility through an independent adapter

Accepted 2026-12-18 for [component authoring](../implementation-plan.md#31-component-authoring) and [later adapters](../implementation-plan.md#follow-up-options-for-review).

**2A.** Develop Flutter-style behavior in an independent adapter after the shared host mechanisms mature. Preserve [ECS composition](0022-accessible-list.md) and [open layout algorithms](0029-independent-layouts.md). Making Flutter the primary design driver now would constrain other frontends.

Verify that the adapter can supply its own widget helpers and layout behavior while ordinary Syna components remain usable directly. Evaluate Riverpod-style providers separately. Naming and package boundaries remain open.
