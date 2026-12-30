# 0124 — Group message commands and offer forwarding shortcuts

Accepted 2026-12-29 · [Phase 48](../plan/48-uvvy.md#4864--message-quotes-reactions-and-context-menu) · [D2](0110-uvvy-references.md)

The user chose the macOS treatment for both differences. The relative
age of these interactions could not be established from the pinned snapshots.

- [Desktop’s message commands](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/history/view/history_view_context_menu.cpp#L1381-L1418)
  place Delete before Select. [macOS groups commands](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatUI/Sources/ChatUI/ChatMessageMenuItems.swift#L1784-L1799)
  with separators. Group Uvvy’s text commands together, place forwarding
  and selection together, and separate destructive operations.
- [Desktop’s Forward command](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/history/view/history_view_context_menu.cpp#L580-L612)
  opens the recipient picker directly. [macOS also offers shortcuts](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatUI/Sources/ChatUI/ChatMessageMenuItems.swift#L1352-L1458).
  Offer recent conversations and favorites alongside access to the full
  picker. Keep Uvvy’s same-account restriction and explicit confirmation.

The narrow layout replaces the command list with recipients in the same
popup. Back restores the commands. Test a previously visited conversation,
an album member, a changed source message and a destination on another
account. Selecting a shortcut must leave the delivery queue untouched.
