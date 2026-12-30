# Uvvy decisions for sign-off

Updated 2026-12-28 · [Phase 48 execution plan](48-uvvy.md) · [Roadmap](../implementation-plan.md#48-cross-platform-uvvy-application)

The brief already sets the direction. Uvvy is a standalone multi-protocol
client. Accounts from different services can be active together. Compose
Syna cards into lists, make list search consistent, use asynchronous Rust
libraries where practical, and isolate presentation from protocol models.
Both Telegram clients inform the UX.

## Accepted on 2026-12-27

| ID | User decision | Record |
|---|---|---|
| D1 | Use the existing standalone checkout at `~/Projects/uvvy`. | [0109](../adr/0109-uvvy-repository.md) |
| D2 | Show both behaviors for every disagreement and ask the user to choose. Recommend the more recent implementation when known, often macOS. | [0110](../adr/0110-uvvy-references.md) |
| D3 | Telegram and Matrix must both work live at the same time. Prefer Rust SDKs and allow separate login flows. | [0111](../adr/0111-uvvy-protocols.md) |
| D4 | Combine accounts in one inbox. Show the originating account with color or a corner icon. | [0112](../adr/0112-uvvy-inbox.md) |
| D5 | Compile adapters into the application. | [0113](../adr/0113-uvvy-adapters.md) |
| D6 | Use native Syna with editable `.syna` descriptors for visual components. | [0114](../adr/0114-uvvy-descriptors.md) |
| D7a | Evaluate `tdlib-rs` with matching native TDLib, Tokio and one receiving worker. | [0115](../adr/0115-uvvy-telegram-sdk.md) |
| D7b | Evaluate `matrix-sdk` and `matrix-sdk-ui` for Matrix sessions, room lists and timelines behind the adapter. | [0116](../adr/0116-uvvy-matrix-sdk.md) |

## Reference choices under D2

- 2026-12-28 · [Global people and chat results](../adr/0117-uvvy-global-search.md) — Show all eligible returned matches, following Desktop.
- 2026-12-29 · [Message menus](../adr/0124-uvvy-message-menu.md) — Follow macOS for command groups and forwarding shortcuts.

## Accepted on 2026-12-28

- [D7a · Telegram replacement](../adr/0123-uvvy-grammers.md) — Use Grammers and manage primary Telegram session and history storage inside Uvvy. This replaces the original evaluation.
- [D8 · Integration checks](../adr/0118-uvvy-local-integration-tests.md) — Build both integrations and test locally only for now. Obtain separate authorization before connecting either service.

- [D9 · Organization](../adr/0120-uvvy-organization.md) — Preserve account folders and tags alongside local filters and personal labels.
- [D10 · Search scope](../adr/0121-uvvy-search-scope.md) — Match locally and require explicit opt-in for each remote source.

## Accepted on 2026-12-29

- [Desktop startup and builds](../adr/0125-uvvy-live-default.md) — Start live by default. Require both the `fake` feature and `--fake-data` for offline fixture runs. Keep D8 in force for testing.

## Open decisions

D7b covers evaluation of the Matrix SDK. D11–D12 can wait until the listed milestone.
Record approved choices in [the ADR index](../adr/README.md).

| ID | By | Question | A · recommended | Alternative |
|---|---|---|---|---|
| D11 | 48.8, before persisting extra content | What may Uvvy cache? | Start with Uvvy’s Telegram and Matrix SDK stores, bounded RAM and private local settings. Benchmark an optional rebuildable index on synthetic data. Require measured benefit, encryption and deletion tests before persisting any duplicate message text. | B — No second persistent message index, even if faster. C — Require full offline history across accounts, with a separate storage and retention design. |
| D12 | 48.9 | What is the platform acceptance target? | Package both live protocols on Linux, macOS and Windows. Exercise the same shared UI with fixtures on Android, iOS and web, probe live feasibility early and track host blockers in phases 52–53. | B — Require both live protocols on all six before closing 48. No server relay without a separate trust decision. |

Choosing D11A
authorizes a comparison, with the production storage choice left open
until results are available. D2 applies independently of these decisions.
