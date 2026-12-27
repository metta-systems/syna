# 0110 — Review each Telegram client disagreement

Accepted 2026-12-27 · [Phase 48](../plan/48-uvvy.md) · [D2](../plan/48-uvvy-decisions.md)

Use both [Desktop](https://github.com/telegramdesktop/tdesktop) and
[macOS](https://github.com/TelegramMessenger/telegram-macos). Prefer the
more recent treatment of the specific interaction when recommending a
choice. The user expects this will often be macOS. A blanket preference
by platform or the date of the last repository commit could miss a newer
implementation of a particular feature.

For every disagreement, present both behaviors, evidence and consequences
to the user. Flag uncertain recency. Wait for the user’s choice on that
interaction, record it with the comparison, then test the chosen behavior.
Unrelated work may proceed. Neither client wins automatically.
