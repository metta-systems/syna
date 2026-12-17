# Phase 18 — Overlays and routed commands

[Host plan](../implementation-plan.md#18-add-overlays-and-routed-commands) · [Input dispatch](../adr/0014-input-dispatch.md) · [Keyed list](../adr/0022-accessible-list.md)

## Starting point

[Paint geometry](../../../crates/syna-core/src/paint.rs) follows the logical parent chain. A normal row child would inherit the list clip and participate in flex layout. The [chat demo](../../../examples/list-window/src/chat.rs) handles activation by key, while the [dispatcher](../../../crates/syna-input/src/lib.rs) tracks focus and capture by entity. An open menu must respect both identities.

## Decisions under [ADR 0023](../adr/0023-overlays-and-commands.md)

- Give a logical child a window overlay placement. Exclude its subtree from the owner's flex measurement. Arrange it in window coordinates with a fresh clip and paint it above ordinary content. Use the same geometry for hit testing. Keep ownership, event routing and recursive teardown in the logical tree.
- Route typed application commands through logical ancestors in `syna-commands`. Distinguish unhandled, disabled and enabled. A disabled handler stops fallback. Recheck status at execution, including for delayed accessibility requests.
- Push a transient scope on the window focus stack. Follow the anchor through resize and scrolling while the owner remains visible. Dismiss on unmount, outside press, Escape or window focus loss. Restore focus by stable key when possible, otherwise return to the list.

## Implementation and checks

1. Reproduce clipping with a popup crossing the chat header. Verify layout, paint order, old and new damage, pointer targeting and logical bubbling. Check all window edges at fractional scale.
2. Open by secondary click, keyboard or accessibility action. Keep focus inside the menu, skip disabled items and prevent click-through. Invalidate stale capture and semantic targets when the menu closes or its owner disappears.
3. Exercise Save, Remove from saved and Delete on the demo model. Share status and execution across menu, shortcuts and AccessKit. Preserve the existing activation toggle. Delete only the targeted message and keep remaining keys stable.
4. Test disabled and stale commands through every route. Replay scrolling, resize, deletion and reopening with 100,000 messages. Check bounded live rows, animation deadlines and the counter regression suite. Record native presentation and screen-reader checks separately.

## Demo and command API

Run `cargo run --release -p list-window`. Right-click a message or press Shift+F10 or the context menu key. Arrows and Tab traverse enabled actions. Enter or Space runs the focused item. Escape or an outside press dismisses the menu. Scrolling follows the owner until it unmounts.

| Action | Shortcut | Availability |
| --- | --- | --- |
| Save | Cmd/Ctrl+S | Unsaved messages |
| Remove from saved | Cmd/Ctrl+Shift+S | Saved messages |
| Delete message | Delete | Any live message |

Actions affect the open menu's owner or the selected message when closed. Changes last for the demo session. Deletion updates the height and key indices in linear time.

Use `syna::commands` or depend on `syna-commands` directly. The [example responder](../../../examples/list-window/src/chat/menu.rs) uses shared `Command::Save` and `Command::Delete` alongside `Command::Custom(MessageCommand::RemoveSaved)`. Query `commands::status` for display and call `commands::dispatch` with the originating entity to execute.

## Validation

- [Dispatcher tests](../../../crates/syna-input/tests/routing.rs) cover clipping, overlay priority, logical bubbling, nested scopes and capture cleanup. [Host tests](../../../examples/list-window/src/main.rs) exercise menu pixels above the header boundary, resize, deletion, focus loss, disabled actions and stale AccessKit requests.
- On the Apple M3 release build, `--replay` kept at most eight rows mounted across 1k, 10k and 100k messages. With looping avatars, 600 scrolls at 100k messages took 110 µs p99 for UI updates at 640 × 760 and 98 µs at 400 × 540. Reduced motion restored idle behavior.
- `--gpu-replay` measured 200 scrolls at 100k messages. UI through offscreen Metal completion took 1.62 / 2.65 / 4.13 ms at 1× and 1.46 / 2.31 / 2.48 ms at 1.5× (p50 / p95 / p99). Separate checks compared retained output with full redraws on opening, scrolling and closing the menu within one level per channel.
- `--smoke` presented before input in 207 ms and opened the menu on message 100,000. The user confirmed [VoiceOver speech for messages](17-accessible-list.md#voiceover-numbering). Menu announcements and sustained display cadence remain unverified.
