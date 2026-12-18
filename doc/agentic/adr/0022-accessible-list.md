# ADR 0022 — Keyed rows and portable list semantics

Accepted on 2026-12-17 for [phase 17](../plan/17-accessible-list.md).

## Decision

The user chose option A for all three questions.

1. Compose custom controls with public ECS components, containers and properties. The [chat row](../../../examples/list-window/src/chat.rs) lives in an application package. Keep a mandatory toolkit-wide `Widget` trait out of the core. Future adapters may each define one.
2. Keep the semantic model portable. Translate the visible range, total count, selection, focus, bounds and actions to AccessKit in [the host](../../../examples/list-window/src/accessibility.rs). Native dependencies stay outside the widget crate. Track Linux integration in the [future plan](../future-plan.md).
3. Identify items with stable application keys. Indices change on reorder and entity handles expire on unmount. Keep selection and saved messages by key. Pointer release also requires the same mounted generation. Applications must keep keys unique and avoid reassigning deleted keys to other items.

## Consequences

[KeyedList](../../../crates/syna-widgets/src/list.rs) uses cumulative heights to locate partially visible rows. Width changes reflow the model. Scrolling mounts only entering subtrees and drops departing bindings. The existing fixed-height label helper remains available.

The list has one keyboard stop. Wheel input preserves selection. Navigation reveals the selected key. When that item scrolls out of view, the host exposes focus on the list until the item reappears. Semantic requests resolve against current keys. Test reorder, removal, offscreen navigation and activation across remounts.

[ADR 0035](0035-accessibility.md) revises accessibility ownership for phase 27. Syna supplies the shared backend and component semantics. Applications retain window integration and command policy.
