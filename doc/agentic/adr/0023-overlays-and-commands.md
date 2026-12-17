# ADR 0023 — Window overlays, commands and focus scopes

Accepted on 2026-12-17 for [phase 18](../plan/18-overlays-and-commands.md).

## Decisions

1. **A — Window overlay placement.** Keep logical ownership in the ECS forest. A child with [LayoutStyle::OVERLAY](../../../crates/syna-core/src/container.rs) supplies a rectangle relative to its owner's layout origin. It consumes no space in normal flow. Clamp it to the window and start a fresh clip and visual transform. Paint overlays after ordinary content in logical preorder. Preserve logical ancestry for event propagation, command routing and destruction. A general second visual hierarchy remains deferred.
2. **B — Separate command crate.** The user requested shared commands and tools for application-defined commands in [syna-commands](../../../crates/syna-commands/src/lib.rs). Keep command definitions independent of input devices. Applications parameterize `Command<Custom>` with their own enum and implement `Responder<Custom>`. The same resolver handles availability and execution. Walk logical ancestors until a responder enables or disables the command. A disabled command stops fallback. Recheck on dispatch so a stale menu cannot authorize execution.
3. **A — Stack-based focus scopes.** The [window dispatcher](../../../crates/syna-input/src/lib.rs) keeps the scope root and previous focus per entry. Restrict hit targets and traversal to the active subtree. Cancel capture on scope changes. Pop to the prior eligible focus when a scope closes or disappears. Window focus loss clears the stack.

## Consequences

The [chat menu](../../../examples/list-window/src/chat/menu.rs) targets its owning message even when another message is selected. Removing a row destroys its popup. The list retains selection by key under [ADR 0022](0022-accessible-list.md). Each opening has distinct accessibility IDs so delayed actions cannot hit a replacement. Shared command names define vocabulary. Applications decide which commands they handle and provide the behavior.
