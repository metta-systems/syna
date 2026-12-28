# 0123 — Use Grammers and an account-local Telegram store

Accepted 2026-12-28 · [Phase 48](../plan/48-uvvy.md) · [D7a](../plan/48-uvvy-decisions.md)

This supersedes [0115](0115-uvvy-telegram-sdk.md). The user reported a
native assertion on window close and chose to remove the C++ Telegram
dependency and own local storage in Uvvy. Waiting for the old library's
shutdown could have addressed a lifecycle race but would retain the native
runtime. The assertion alone does not establish a specific cause.

Use [Grammers](https://docs.rs/grammers-client/0.12.0/grammers_client/)
behind Uvvy's Telegram adapter. Each account owns a sender pool. Use
generated Telegram API calls for QR login, votes, folders and unsupported
high-level lookups. Closing a window disconnects the pool and retains the
login. A confirmed sign-out or server expiration invalidates the slot.
Switching implementations requires a fresh login. Keep [application
credentials](0119-uvvy-telegram-application-credentials.md) separate.

Implement the [session interface](https://docs.rs/grammers-session/0.12.0/grammers_session/trait.Session.html)
and the primary inbox and history store in Uvvy. The initial storage choice
is redb, with authenticated encryption per record, opaque record keys and
an independent Secret Service key per slot. Cache the latest 200 loaded
messages per chat and page older history from the service. This is a
bounded working set. Offline history completeness and any secondary
search index remain separate decisions under D11. Matrix keeps its SDK
store and keyring namespace.

Verify independent pool shutdown, account isolation, encrypted reopen,
history replacement, paging and key removal locally. [D8](0118-uvvy-local-integration-tests.md)
still requires dedicated authorization for live checks. Earlier native
client results cannot establish interoperability with this implementation.
