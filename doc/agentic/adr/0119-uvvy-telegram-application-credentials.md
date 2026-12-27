# 0119 — Configure Telegram application credentials through the environment

Accepted 2026-12-28 · [Phase 48.4](../plan/48-uvvy.md#484--live-telegram-and-matrix-in-one-inbox)

The user chose environment configuration for Telegram's application ID
and hash. [Telegram's registration instructions](https://core.telegram.org/api/obtaining_api_id)
describe how to obtain the pair. Both QR and phone authorization need it.
Prompting each user for the application's registration confused account
login with developer setup.

Uvvy reads `TELEGRAM_API_ID` and `TELEGRAM_API_HASH` together. The
Justfile supports a private, ignored `.env` next to the manifest. A
missing or invalid pair shows setup instructions and leaves Matrix usable.
Account session data remains in separate per-account stores.

Embedding is an explicit build option, `UVVY_EMBED_TELEGRAM=1`. Build
artifacts can expose embedded values. A complete runtime pair overrides
the embedded pair. Keep personal credentials out of both mechanisms.
Test missing and malformed pairs, synthetic QR rotation and cancellation
locally under [D8](0118-uvvy-local-integration-tests.md). Live sign-in
and shipping checks remain open.
