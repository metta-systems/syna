# 0117 — Show all eligible global search matches

Accepted 2026-12-28 · [Phase 48 comparison](../plan/48-uvvy.md#d2-review--global-search-results) · [D2](0110-uvvy-references.md)

The user chose [Telegram Desktop’s result list](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/dialogs/dialogs_inner_widget.cpp#L5447-L5487)
over [macOS’s five-row preview](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatListUI/Sources/ChatListUI/SearchController.swift#L1306-L1327).
Include every eligible returned person or chat in the scrollable global
results. This keeps all matches directly navigable but may move message
hits farther down. Virtualize the rows. Respect service pagination and
the separately decided scope of remote queries.

In 48.5, return six eligible matches, then another page. Verify keyboard
and accessibility navigation reaches the sixth and subsequent matches
without an expansion action. Keep same-name results on different accounts.
