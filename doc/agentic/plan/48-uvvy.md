# Phase 48 — Uvvy

D1–D8 accepted · 2026-12-28 · [Sign-off sheet](48-uvvy-decisions.md) · [Roadmap](../implementation-plan.md#48-cross-platform-uvvy-application) · [ADR 0102](../adr/0102-roadmap-order.md)

## Product test

Open the combined inbox with a Telegram chat and Matrix room of the same
name. Identify the source account on each card. Find a conversation by
title, open at the first unread message, search for a hashtag, jump to a
result and return to the original reading position. Reply using the visible
account, lose connectivity, recover and verify exactly one delivered message.
Switch accounts during the operation. Neither the draft nor the reply may
move to the other account. Restart and repeat from cached state.

Deliver that path with fixtures first and then with both live services
connected. Repeat in each direction and with a second account on the same
protocol. Expand to rich cards, organization and media. Keep the same UI
usable when one account is disconnected, lacks a feature or has been removed.
Uvvy's own service and email remain future adapters.
Calls, stories, secret chats, bots as a platform and full administration need separate scope approval. Unsupported
events must remain legible and safe. A successful internal milestone does
not establish readiness for public Telegram distribution.

## References and differences

Reviewed these source snapshots on 2026-12-27. Keep a comparison log with
the revision, platform, window size, input method, captures, behavior and
reason for each departure. Refresh pins explicitly when repeating the review.

| Interaction | Telegram Desktop · dev · ee5819bf | Telegram macOS · master · 46a3378e | Proposed Uvvy behavior |
|---|---|---|---|
| Folders and chat cards | [Dialog rows](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/dialogs/dialogs_row.cpp) | [List filters and transitions](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatListUI/Sources/ChatListUI/ChatListController.swift) and [row items](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatListUI/Sources/ChatListUI/ChatListRowItem.swift) | One reusable card with source, unread state, preview, draft and optional badges. Preserve each folder's selection and scroll. |
| Search | [Dialog search and hashtag completion](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/dialogs/dialogs_widget.cpp#L3374) | [Search locations, tags and local and remote results](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatListUI/Sources/ChatListUI/SearchController.swift) | Give each collection the same search controls. Make scope, source and incomplete results visible. |
| Reading history | [List scroll state](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/history/view/history_view_list_widget.cpp#L1106) | [Grouped photos, history entries and saved tags](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatHistoryModel/Sources/ChatHistoryModel/ChatHistoryEntry.swift#L261) | Preserve position through paging, edits and media resize. Allow a grouped album to contain independently addressable messages. |

### Handling disagreements

Follow [D2](../adr/0110-uvvy-references.md). The table identifies source
locations to compare. For every behavioral or visual disagreement, show
the user a side-by-side comparison before implementing the disputed detail.

| What to record | Evidence or decision |
|---|---|
| Interaction | Same starting data, steps, width and input method |
| Desktop and macOS | Each observed result, paired captures or source links and revisions |
| Recency and recommendation | Date of each relevant change if known, trade-offs and suggested choice. Mark uncertainty explicitly. |
| User decision | Await the user's pick, then record the choice, date and regression test |

Use the clients as interaction references. Implement original Uvvy components
and assets. Record observed behavior separately from source-based inferences.

## Application composition

    Telegram / Matrix / future accounts
        ↕ account adapters, each owning its protocol session
    domain events, commands, snapshots and opaque cursors
        ↕ ordered state updates and query results
    account and conversation stores → projected view models
        ↕ immutable display values and user intents
    shell → folder list → chat cards → message cards → composer and pickers

- **Identity.** Qualify a backend object by adapter, account and its native
  scope. Message keys include conversation. Keep topic, thread, album and
  reply relationships explicit. Never infer identity from display text,
  timestamps or numerical IDs alone. Map temporary send IDs to server IDs
  without changing the visible card key. Keep cursors and ordering per source.
- **Model.** Expose account sessions, conversations, participants, messages,
  content blocks, attachments and operations. Keep transport structs private.
  Model Matrix room membership, event relations, threads and redactions
  alongside Telegram channels, groups and topics. Keep protocol-specific
  details out of shared cards.
  Use capabilities per account, conversation, member and message. Recheck
  permissions at dispatch. A backend can supply extra detail via a registered
  presentation mapper. Unknown content gets a safe summary.
- **View models.** Compose folder, chat list, chat card, timeline, message
  card, search, draft and picker state independently. A chat card consumes
  display values and emits intents such as Open or TogglePin. Its parent
  supplies context. Resolve the destination from the intent's immutable key.
  A selected account change must never redirect queued work. Keep selection,
  drafts, focus and measurements outside recycled rows. Project only changed
  fields using [scoped providers](../adr/0086-provider-scopes.md) where useful.
- **Visuals.** Follow [D6](../adr/0114-uvvy-descriptors.md). Author the
  shell, login steps, folder controls, search fields, chat and message
  cards, composer and picker layouts in `.syna`. Bind typed view-model
  inputs and events to registered native components in Rust. Keep business
  logic and SDK handles outside descriptors. Use a virtualized viewport
  to mount only visible cards and overscan, with stable account-qualified
  keys. Check [keyed composition](../../../examples/declarative/ui/composition.syna)
  and the [native reader](../../../examples/markdown-window-syna/src/reader.syna)
  before extending Syna.
- **Async ownership.** Each Telegram account owns an async Grammers
  sender pool and an ordered stream of updates. Matrix tasks consume SDK room
  and timeline updates per account. Apply ordered changes within each
  source and fairly drain busy accounts. Isolate blocking work, I/O,
  decoding and indexing from Syna. The [window owner](../adr/0063-window-loopers.md)
  alone changes UI state. Send bounded batches through
  [Messenger](../../../crates/syna-messaging/src/lib.rs). Coalesce replaceable
  presence and progress changes. Retain ordered mutations until delivered
  or resynchronize from an authoritative snapshot after overflow. Never
  silently discard a send result, deletion or authentication change.
- **Lifetimes.** Stamp requests with account session, scope and generation.
  Cancel superseded work where possible. Ignore late query results while
  still processing authoritative events. Drop watches and media requests
  on recycle, invalidate sessions on logout and test shutdown with pending
  I/O. Use a deterministic scheduler for replay. Keep the runtime and FFI
  out of portable view models and browser builds.

Build the application in [the separate Uvvy repository](../adr/0109-uvvy-repository.md)
at `~/Projects/uvvy`. Keep [both live adapters](../adr/0111-uvvy-protocols.md)
behind [compiled-in private interfaces](../adr/0113-uvvy-adapters.md).
Follow [ADR 0094](../adr/0094-crate-dependencies.md) at the application
boundary. File any missing Syna behavior with a minimal headless reproduction,
fix it in the owning crate, then repeat the Uvvy trace. Discuss new public
APIs before adding them.

## Execution sequence

### 48.1 — Reference walkthrough and dependency probes

Capture both Telegram clients on equivalent data at wide and compact
sizes. Document folder switching, unread navigation, search dismissal,
multiselect, composer shortcuts and picker interactions. Include a keyboard
and accessibility pass. Submit each difference for D2 review.

In Uvvy, prototype a `.syna` chat card inside a native `KeyedList`.
Check that the [development session](../adr/0067-development-reload.md)
can update the template while scrolling. Compare the development and
shipping descriptions on the same fixture. If per-row reconciliation or
measurement fails, isolate the gap in Syna before expanding the template.

**Telegram probe ([D7a](../adr/0123-uvvy-grammers.md))**

Use the Rust Grammers client with one sender pool per slot. Exercise
independent cancellation, offline session storage and clean shutdown.
Check generated API coverage for the operations missing from high-level
helpers. Record packaging and platform gaps.

**Matrix probe ([D7b](../adr/0116-uvvy-matrix-sdk.md))**

Evaluate the [Matrix Rust SDK](https://github.com/matrix-org/matrix-rust-sdk)
for authentication, sync, encryption and account-local persistence. Try
[matrix-sdk-ui](https://docs.rs/matrix-sdk-ui/latest/matrix_sdk_ui/) for
room lists and timeline updates. Map inserts, moves, resets and removals
into the same view models used by Telegram. Compare the core SDK alone
if the higher-level APIs constrain ordering, paging or lifecycle. Record
compatible crate versions and feature flags, including whether the two
SDKs and candidate cache crates can link into one binary on each target.

Compare existing Rust crates before writing infrastructure,
including Tokio, serde, tracing with redaction, keyring, Unicode segmentation
and a Markdown parser compatible with Syna's existing text pipeline.

**Exit** — Build the fixture UI with neither SDK. With both enabled,
start two independent Grammers pools, stop one while the other runs and
exercise Matrix discovery against a local test endpoint without credentials.
Run concurrent requests, cancel one login and shut down cleanly. Publish
the dependency and platform matrix with unresolved blockers.

#### Linux dependency check · updated 2026-12-28

The standalone probe in `~/Projects/uvvy/probes/sdk-check` starts two
Grammers 0.12 pools without sending a Telegram request. It exercises
Matrix login discovery through loopback and checks the pre-login room
service state. Run `cargo build --locked` and `python3 check.py` there.
Matrix continues using the SDK SQLite store. The original native
Telegram probe was retired under [ADR 0123](../adr/0123-uvvy-grammers.md).

#### Native inbox prototype · 2026-12-28

The standalone checkout at `~/Projects/uvvy` currently uses its sibling
Syna checkout. It has a locked SDK-free default build, generated visual
descriptions and optional development reload. The two descriptors are
`ui/header.syna` and `ui/chat-card.syna`. This is a fixed-height list
experiment. The dark palette, type-to-filter behavior and initial badges
are provisional. Full search, chat opening and sends are separate steps.

On Ubuntu 26.04.1, the 440 × 736 window showed nine 72 px cards under
an 88 px header. The model contained 1,000 fixtures and three accounts.
The two Field notes rows selected different accounts. Filtering by
`matrix` returned 600 rows. Clearing it restored selection and fractional
scroll position. The CPU runner and Xvfb desktop used the same fixture.

On Xvfb with Mesa Vulkan, changing the name color in the descriptor
updated the visible selection and new rows after End. An unmatched brace
produced a diagnostic and an identical screenshot to the last good frame.
Correcting the file applied the next revision. A separate test submitted
a valid header change with an unknown card field and verified rejection
of both. The normal suite passed three tests and the development suite
passed four, including a comparison of generated and parsed card documents.
Clippy and formatting passed. Local captures are in `target/phase48/`
in the Syna checkout.

#### D2 review — global search results

For a query with more than five eligible global people or chat matches,
[Desktop](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/dialogs/dialogs_inner_widget.cpp#L5447-L5487)
adds the full eligible result set to the list.
[macOS](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatListUI/Sources/ChatListUI/SearchController.swift#L1306-L1327)
initially shows five and allows expansion. These are source observations.
Recency of this specific behavior is unknown. On 2026-12-28 the user chose
[Desktop’s full list](../adr/0117-uvvy-global-search.md) for 48.5.
The current prototype only filters local conversations.

#### Platform checks

| Target | Evidence and remaining work |
|---|---|
| Linux | Verify the packaged desktop with dedicated test accounts in 48.9. |
| macOS and Windows | Verify authentication redirects and credential storage on each OS. |
| Android and iOS | Verify networking, secure storage and lifecycle recovery on device. |
| Web | Review browser transport and storage support separately. |

An isolated library re-exporting `matrix_sdk::Client` and
`matrix_sdk_ui::{RoomListService, Timeline}` passed
`cargo check --target wasm32-unknown-unknown` with Rust 1.99 on 2026-12-28.
Use the following dependencies to reproduce that check. Browser storage,
login, sync and rendering have yet to run.

```toml
[dependencies]
matrix-sdk = { version = "=0.21.0", default-features = false, features = ["js", "indexeddb", "e2e-encryption"] }
matrix-sdk-ui = { version = "=0.21.0", default-features = false, features = ["js"] }
```

### 48.2 — Two simultaneous fixture accounts

Build the contract, deterministic event log, projections and command routing.
Give Telegram and Matrix overlapping display names. Reuse native IDs
across account fixtures. Include a read-only channel, a Matrix room invite,
threaded replies, a redaction, an event awaiting decryption, a disconnected
account and unsupported content. Script independent login state transitions.
Add fault injection for delays, duplicates, reordering, stale pages,
permission changes, full queues and account removal.

**Exit** — Replay seeded traces, compare incremental state with a fresh
reduction after every step and identify the first divergent event. Removing
either adapter leaves the other usable. Adding the second requires no
protocol switch inside the shared chat list, timeline or search control.

#### Offline replay · 2026-12-28

The Uvvy checkout now runs a Telegram fixture and two Matrix fixtures
in the same inbox. The adapters reuse account, conversation and message
numbers. The store qualifies them by adapter, account and session
generation. The list uses a separate stable row key. A delivery that
closes a sequence gap refreshes every affected chat, even when the
delayed packet belongs to another conversation.

The replay holds back Matrix login while Telegram continues. It checks
permission changes, replies, stale pages, redaction, removal of each
adapter and late deliveries after session replacement. For each step it
sorts and deduplicates the active source logs and folds their contiguous
prefixes again. It compares both the applied sequence and account state.
The two paths share domain rules, so the trace also checks expected
outcomes directly.

Seeds 0 through 63 and `u64::MAX` passed. Seed 48 processed 36 events
and retried 15 deliveries through a two-slot Syna mailbox. A deliberately
corrupted store reported the first mismatch at event 2 without exposing
the fixture title or text. The replay uses scripted sessions. The
interactive timeline and composer follow in 48.3 and live SDKs in 48.4.

On Linux under Xvfb, F3 changed the first Field notes preview and
increased the unread count from three to four. The other Field notes
row stayed unchanged. F2 marked Telegram offline. F4 removed it,
leaving 600 Matrix conversations with an empty filter. Local captures
are in `target/phase48/fixtures/` in Syna. The normal suite passed nine
tests and the development suite passed ten. Clippy, formatting and
CPU rendering passed. A debug smoke run checked 10,000 synthetic
messages and returned 322 hashtag matches for seed 48. Performance
comparisons remain open.

### 48.3 — First complete Syna workflow

Compose a folder rail, combined chat list, timeline and composer.
Apply [D4](../adr/0112-uvvy-inbox.md) to chat cards and search results.
Use a corner badge with an account-specific symbol and optional color.
Include the account name in accessible text and at the point of sending.
Test two accounts on the same service with color disabled.
Collapse to a
navigation stack on narrow displays. Use [the existing chat example](../../../examples/list-window/src/chat.rs)
and [viewport anchoring](../adr/0070-viewport-resize.md) as starting points.
Virtualize both lists with stable keys, variable heights and bounded overscan.
Show cached rows while refreshing. Preserve the leading message and offset
when prepending history, loading media or changing width. Follow new messages
only at the end. Otherwise show unread count and jump-to-latest.

Ship text, reply, per-conversation drafts, retry and delivery indicators.
Keep local, pending, confirmed, failed and uncertain sends distinct. Match
acknowledgements to pending messages. Reconcile uncertain delivery before
retry and require user intervention when the backend cannot resolve it.

**Exit** — Pass the product test offline at compact and wide widths with
pointer, keyboard and accessibility actions. Verify restored focus and
scroll after search, failed sends, switching folders, resize and restart.
Edit a card descriptor while a draft and selection are active. Check that
visible and recycled cards pick up a compatible edit, an invalid edit
preserves the last working view, and neither edit duplicates subscriptions,
restarts a session or resends a command.

#### Offline conversation workflow · 2026-12-28

The standalone Uvvy checkout now has a horizontal folder rail for All
chats, Unread and Drafts. These fixture filters predate [D9](../adr/0120-uvvy-organization.md). The
1060 × 748 desktop opens with two panes. Below 760 logical pixels the
inbox and conversation share one navigation stack. A separate account
symbol distinguishes the two Matrix accounts even when their badge
colors match. The composer names the sending account.

Both lists use Syna's `KeyedList` and mount only intersecting rows.
Drafts change chat height. The timeline measures wrapped text, quotes
and a delayed fixture postcard. A cached page remains visible while an
older page arrives through the window mailbox. Reading positions keep
the leading key and its fractional offset. Local hashtag search can
jump among results and return to the preceding position and focus.
The history and composer use separate focus targets and the composer
uses Syna's mounted text editor.

The fixture session keeps local sends, accepted receipts and delivery
states per conversation. A reconnect checks accepted messages before
retry. F7 simulates rejection. F8 requires an explicit receipt check.
Set `UVVY_FIXTURE_STATE` to an isolated file to exercise normal-close
restart with synthetic messages and drafts. The file is opt-in and
unencrypted. Live storage and credentials remain outside this harness.

On Linux, 17 standard and 19 development tests passed, including
keyboard, pointer and accessibility action sequences at 440 × 736 and
1060 × 748. Tests cover two-way account switching while queued, late
media, paging, resize, filtering, restart and valid and invalid card
reloads while composing. Formatting, strict Clippy and the mixed-inbox
replay passed. The desktop captures under `target/phase48/workflow/`
use Xvfb with Mesa Vulkan. Accessibility action tests use Syna's host
interface. Interactive screen reader and other platform checks remain
open for 48.9.

### 48.4 — Live Telegram and Matrix in one inbox

[D8](../adr/0118-uvvy-local-integration-tests.md) authorizes building both
integrations and testing locally. Connecting dedicated test accounts
requires separate authorization. Share Add account, progress,
cancellation and error handling. Route each challenge to the selected
adapter's login flow. Bind callbacks to a single login attempt and ignore
responses after cancellation. Isolate stores by account, keep credentials
in host secure storage and exclude secrets, queries and message bodies
from logs, reload snapshots and traces.

**Telegram** — Handle QR or phone sign-in as supported, codes, password
challenges, restart, logout and revoked sessions. Apply folder and chat
position updates, paged history, new messages, edits, deletes, read markers,
replies, sends, reconnect and rate limits. Account for paging and partial histories.

**Matrix** — Discover the homeserver and supported authentication methods.
Exercise [OAuth](https://docs.rs/matrix-sdk/latest/matrix_sdk/authentication/oauth/)
where advertised and [native login](https://docs.rs/matrix-sdk/latest/matrix_sdk/authentication/matrix/struct.MatrixAuth.html)
such as SSO or password where available. Restore the SDK session, sync rooms,
handle invitations and membership, paginate history and reconcile local
echoes with remote events. Exercise replies, edits, redactions and receipts.
Use SDK-managed encryption, verification and recovery. Test a private
encrypted room, delayed keys, unavailable history and device revocation.
Never silently downgrade an encrypted send.

**Exit** — Repeat 48.3 on each live protocol while the other receives
updates. Confirm results from independent clients, including external edits
and deletions. Cancel login, disconnect, resume and sign out of each in turn.
Verify the other account stays responsive and its drafts survive. Record
read-only and write coverage separately. Before public distribution audit
[Telegram's API terms](https://core.telegram.org/api/terms), including
app credentials, disclosure, branding, basic behavior and channel sponsorship.

#### Local integration · 2026-12-28

Use `just run` from the standalone Uvvy checkout to connect real accounts.
[ADR 0125](../adr/0125-uvvy-live-default.md) makes both adapters available
by default. Use `just fake` for the offline desktop. See
`~/Projects/uvvy/README.md` for the desktop setup and controls.

[ADR 0119](../adr/0119-uvvy-telegram-application-credentials.md) moves
Telegram application credentials out of account login. Choose QR code
or phone number. Matrix accepts a full ID or server and offers named
sign-in buttons. The rendered synthetic QR decoded back to the original
test URI. Code rotation and cancellation were tested without signing in.

Each account has a bounded command queue, cancellation and a session
generation. The UI applies normalized updates through Syna's mailbox.
Connected startup checks two slots per protocol in the background.
Linux Secret Service holds the Matrix session and keys for separate
stores. Grammers checks its saved authorization without starting a
new login flow. The first restored account opens the inbox. Empty or
failed slots leave it visible. F9 manages accounts. Closing the window
or disconnecting with F6 retains the login. Sign-out or a server
revocation forgets the affected keyring entry. Old SDK directories can
remain on disk. Connected mode skips fixture profiles and reload
snapshots. Reading positions and drafts are in memory for the session.

| Area | Local coverage | Outstanding live checks |
|---|---|---|
| Telegram | Independent Grammers pools, window-close cancellation, synthetic QR encoding, encrypted session and channel history reopen, history replacement and folder membership. | Verify sign-in, QR rotation, delivery, edits, folders, history, paging, reconnect and revocation. |
| Matrix | Loopback discovery, password login, session restore, invitation and joined-room sync, reply and send-queue confirmation, refusal of a simulated encryption downgrade, unknown token and logout. Headless checks cover the first inbox frame and empty accounts. | Verify first paint without scrolling on desktop, live sending and receiving, OAuth and SSO, encrypted private rooms, delayed keys, recovery, device verification, edits, redactions and receipts with another client. |
| Combined inbox | Synthetic simultaneous sessions, masked challenges, cancellation and stale responses, account-scoped drafts, paging, queue saturation and echo reconciliation. | Exercise both services concurrently with dedicated accounts, including restart, independent confirmation and real desktop secure storage. |

Before the Telegram adapter replacement, 17 default tests and 35 all-feature tests passed on Linux. Formatting, strict Clippy and the
36-event mixed-inbox replay passed. Under Xvfb with Mesa Vulkan, the
disconnected account picker opened at 1060 × 748, switched from Telegram
to Matrix, resized to 360 × 550 and returned to the empty inbox with F9.

#### User-reported live checks · 2026-12-28

| Protocol | Sign-in and reads | Writes |
|---|---|---|
| Telegram (retired adapter) | Signed in and received live messages. | Sent live messages. |
| Matrix | Signed in, saw the room list after scrolling and opened message history. | Untested. |

Uvvy now opens the Matrix inbox with the first room snapshot. The user
observed the blank list before this change. A desktop retest is pending.
The sign-in methods and independent client confirmation are unrecorded.

The 48.4 live exit remains open. D8 still limits agent testing to local
services and fixtures. The local adapter configuration
is experimental. Shipping, additional local persistence and public
Telegram distribution require the reviews above.

### 48.5 — Consistent search and organization

Apply [D9](../adr/0120-uvvy-organization.md) and [D10](../adr/0121-uvvy-search-scope.md).
Compose the same search field, clear action, matching rules,
scope indicator, loading state, empty state and retry into each collection.
Support keyboard invocation, IME composition, result navigation and Escape
to restore the prior selection. Search the loaded subset immediately,
indicate incomplete coverage and offer paging or permitted remote search.
Merge by stable identity. Include every eligible returned person and chat
without a five-row cap or expansion control. One failing account must not erase other results.

| Collection | Search and filters |
|---|---|
| Folders, chats and contacts | Name, handle, account, unread, pinned, muted, archived and personal label |
| Members, admins, banned and blocked people | Name, handle and role wherever visible, with the same local filtering on all lists |
| History and combined results | Text, exact hashtag tokens, sender, date, media type, thread, account and tags. Jump to context, next and previous match |
| Stickers, GIFs and emoji | Keyword, emoji, pack, recent and favorite, with remote lookup clearly identified |

Implement create, rename, reorder and membership changes for folders where
supported. Distinguish Matrix Spaces and room tags from Telegram folders
and Uvvy saved filters. Keep encrypted room content and its search local.
Respect Telegram lookup limits and never claim a complete search for inaccessible or partially loaded records.

**Exit** — Run the same table-driven tests against every collection,
including banned contacts. Cover Unicode, punctuation, false hashtag prefix
matches, stale queries, logout, denied access and zero remote requests in
local mode. Verify local labels survive restart without changing server tags.

#### Implementation · 2026-12-28

Run `just run` from `~/Projects/uvvy`. Press Ctrl+K or click Search.
Tab opens the collection picker. Ctrl+P opens the filter menu, Ctrl+G
lists sources, Ctrl+B edits a label and Ctrl+S saves a filter.
Ctrl+F steps through loaded history with Enter and Shift+Enter.
The [decision register](48-uvvy-decisions.md) records D9 and D10.

The shared query matcher and search panel live in `src/search/` in Uvvy.
The panel and keyed result cards use `ui/search.syna` and
`ui/search-hit.syna`. Each account supplies its available lookups and
whether they take search words. Local matching covers loaded records.
Explicit list fetches for members, banned or blocked people omit query text.
Matrix offers a user directory and keeps message matching local.
Telegram offers remote chat and message search with context navigation
for chats in the loaded inbox. Available pages merge by scoped identity.
Search results can be incomplete because of permissions and service limits.

Telegram folder operations include creation, rename, moving a folder up
and changing membership of the active chat. Matrix Spaces and room tags
are read-only. Saved filters, personal labels and media preferences use
a private settings file. Saved filter text is readable by the local
user. Labels use the persistent SDK profile and native item identifiers
to avoid relying on transient room handles. This adds no message index.

On Linux, 27 fixture tests and 49 all-feature tests passed. Formatting
and strict Clippy passed. Run `cargo test --locked`, `just test` and
`just clippy` from Uvvy. Checks use fixture data, a Matrix loopback server
and the original pre-login adapter. They cover all 14 collections, IME input, the sixth result,
overlapping pages, offline search, stale results, account removal,
permission failures and label persistence. Inspect the search panel
and collection picker with `UVVY_CAPTURE_DIR` set to an existing directory
when running the product tests. Live service search and folder mutations
remain unverified under D8. Sticker and GIF hits show metadata. Rich
media presentation and sending belong to 48.6 and 48.7.

### 48.6 — Rich message cards

Start with [48.6.1](#4861--system-font-fallback-and-color-emoji). Use
the same text path for existing inbox rows and new rich cards.

Compose author, reply preview, content, reactions, metadata and delivery
state from independent components. Map native text entities and optional
Markdown input into shared styled spans. Preserve entity offsets across
Unicode conversions. Treat incoming plain text literally. Support selection,
copy, links, code, spoilers and accessible descriptions. Render polls with
options, vote state, results and closure. Render galleries with thumbnails,
captions, grouped items, full-screen navigation and download progress.
Represent files, audio, video, service events and unknown payloads explicitly.
Offer edit, delete, forward and react according to capabilities.

**Exit** — Check real and fixture cards, mixed RTL text and emoji, a poll
updated during voting, an album edited in place, missing files, cancelled
downloads and failed actions. Verify no jump after delayed measurement and
no stale content, playback or selection on a recycled card.

#### 48.6.1 — System font fallback and color emoji

[ADR 0122](../adr/0122-desktop-font-fallback.md) places opt-in discovery in the winit host.

**Reported gap.** Uvvy showed squares in chat titles on Ubuntu even with
`fonts-noto-color-emoji` installed. Uvvy supplied only DejaVu Sans to the UI
layout and the timeline's separate measurement engine.
[Syna text](../../../crates/syna-text/src/lib.rs) measured ink from outlines.
The installed Noto Color Emoji 2.051 uses embedded bitmaps (CBDT/CBLC) and has no outline
table. A successful font lookup alone cannot verify the rendered result.

**Scope.** Make ordinary Unicode text work in any Syna label or editable
field, starting on Ubuntu. Keep Telegram custom emoji, animated media and
the 48.7 picker separate. Use synthetic data throughout this check.

1. **Isolate the failure.** Add a small headless Syna label and multiline
   field. Compare DejaVu alone with an explicitly supplied Noto Color Emoji
   fallback, then with the host-resolved stack. Record chosen faces, missing
   glyph count, advances, ink bounds and rendered pixels. Include an
   emoji-only title, mixed Cyrillic and Latin, Arabic with emoji, combining
   marks, `❤︎` vs `❤️` (VS15 vs VS16), `👍🏽`, `👩‍💻`, `🇺🇦` and `1️⃣`.
   Pin a licensed fixture font or subset with the required shaping tables
   and bitmap strikes so CI can reproduce the tests without desktop fonts.
2. **Resolve fonts on the host.** Follow [ADR 0012](../adr/0012-shaped-text.md).
   Preserve the app's primary face and explicit overrides. Probe Linux
   Fontconfig through an existing Rust library for emoji, symbols and
   missing scripts. Resolve once per stack revision, deduplicate faces
   and share immutable bytes. Keep OS lookup out of portable crates and
   frame or row processing. Handle absent, invalid and unsupported faces
   without losing the primary font. Keep explicit stacks deterministic
   for headless and embedded hosts. Discuss any new public API or crate
   boundary before implementing it, including face indices if collections
   are needed. Record the decision in an ADR.
3. **Shape and edit whole clusters.** Check Parley's emoji family selection
   when the primary face also covers a symbol. Honor presentation selectors
   and keep supported sequences together through fallback, wrapping,
   truncation, hit testing, caret movement, selection and deletion. Keep
   logical text and offsets intact for copy, search, IME and accessibility.
   Retain missing-glyph diagnostics for genuinely unavailable characters.
4. **Verify both renderers.** Replay the same retained scene through
   [Vello CPU](../../../crates/syna-render/src/cpu.rs) and
   [Vello on wgpu](../../../crates/syna-wgpu/src/lib.rs). Both dependencies
   already have bitmap glyph paths. Test those before adding decoding or
   scene resources. Check strike scale, bearings, baseline and line height.
   Include bitmap extents in run and paragraph ink where needed so
   [extraction](../../../crates/syna-extract/src/lib.rs) clips correctly
   and damages both old and new bounds. Preserve intrinsic colors under
   text color changes, respect opacity and avoid stale pixels after edits.
5. **Repeat in Uvvy.** Share the resolved stack across layout, timeline
   measurement and editor paths. Exercise titles, previews, search results,
   messages, replies and the composer with the same fixtures. Recycle rows,
   resize, change scale and replace the font stack. Compare against fresh
   layout and check the scroll anchor. Measure cold font loading, retained
   bytes and warm scrolling. Verify unchanged frames perform no discovery
   or shaping and that caches stay bounded.

**Exit** — Supported emoji render in color without squares, split sequences
or clipping at 1×, 1.5× and 2×. Compare CPU and GPU placement and color
coverage with documented tolerances. Record unavailable GPU checks
separately. Verify text presentation, selection and copy round trips,
and predictable fallback when the emoji font is absent. Attach synthetic
before and after captures and record font versions and backend results.

**Reproduction and checks** — Run from the Syna root.
The first two commands identify the Ubuntu system font. Use
the pinned font for automated comparisons.

```sh
fc-match -f '%{family} %{file}\n' emoji
dpkg-query -W fonts-noto-color-emoji
cargo test -p syna-host-winit fonts:: -- --include-ignored
SYNA_CAPTURE_EMOJI=1 cargo test -p counter-window --test emoji -- --include-ignored
cargo test -p syna-text -p syna-text-field -p syna-extract -p syna-render -p syna-wgpu
cargo bench -p syna-text --bench paragraph
just build
just test
just clippy
(cd ../uvvy && cargo test --locked && cargo run --locked --features fake -- --fake-data --headless)
(cd ../uvvy && cargo test --locked desktop_inbox_and_message -- --ignored --nocapture)
(cd ../uvvy && just --no-dotenv test && just --no-dotenv clippy && just --no-dotenv build)
```

#### Implementation · 2026-12-28

The [winit helper](../../../crates/syna-host-winit/src/fonts.rs) extends
Uvvy's desktop stack once at startup. Layout, editing and message measurement
share the bytes. Headless workloads use explicit fonts. The text engine
selects color families for emoji clusters, measures bitmap bearings and
retains the regular fallback stack for code. Both renderers composite
partially transparent glyph runs in a layer so bitmap glyphs fade too.

| DejaVu only | With the [pinned Noto Color Emoji 2.051 subset](../../../crates/syna-text/tests/fonts/README.md) |
| --- | --- |
| ![Missing glyphs at 2×](48-reference/dejavu.png) | ![Color clusters at 2×](48-reference/emoji.png) |

The [retained scene test](../../../examples/counter-window/tests/emoji.rs)
passed at 1×, 1.5× and 2× on CPU and software wgpu. It compares visible
color bounds within two physical pixels and chromatic coverage within 10%
after accounting for straight versus premultiplied alpha. It checks full,
half and zero opacity. The [shaping tests](../../../crates/syna-text/tests/emoji.rs)
cover presentation selectors, hits, advances, bitmap ink and mixed-direction
reflow. The multiline field exercises IME, clipboard and cluster deletion.
One Ubuntu debug run resolved 13 faces (14,986,080 bytes) in 172 ms and
took 254 ms for ten scrolls with synthetic rows. The optimized Syna paragraph
benchmark measured median cold layout of 92 µs, a 617 ns cache hit and
32 µs reflow. Timings depend on the machine and build profile.

Uvvy maps Telegram UTF-16 entities, Matrix HTML and explicit Markdown
input to UTF-8 spans. Plain messages stay literal. See the synthetic
[message cards and poll](48-reference/rich-cards.png) and
[album viewer](48-reference/album.png). In Uvvy, run `cargo run --locked`
and scroll up in Field notes. Use Ctrl+C to copy, Ctrl+Shift+S to toggle
spoilers, Ctrl+Shift+R for 👍 and Alt plus the option number to vote.
Click links to copy their targets. Ctrl+O opens a photo. Arrows navigate
and Escape cancels. Ctrl+Shift+F starts a same-account forward and confirms
it in the destination. Telegram uses native forwarding. Matrix sends a text
copy. Run the rich card product test with `UVVY_CAPTURE_DIR` pointing to an
existing directory to regenerate the two Uvvy screenshots.

The initial Linux checks passed 32 fixture tests and 65 all-feature tests. The desktop
font probe, headless run, connected build, formatting and strict Clippy
also passed in Uvvy. Regression cases include a poll closing during a
vote, rejected reactions, stale downloads, same-ID album edits, hidden
spoilers and cross-account forwarding attempts. The Syna checks covered
the affected packages, the renderer comparison and dependency boundaries.

#### 48.6.2 — Inline previews and albums

The [chat capture](48-reference/rich-cards.png) shows an album before
opening the viewer. Uvvy projects adjacent Telegram album members into
one message card. The descriptor repeats keyed tiles. Measurement, pointer
hits and painting use the same rectangles, computed from message dimensions
before the first download. Each tile retains its message identity for
captions, search, replies, accessibility and opening the viewer.

Visible tiles request up to three previews concurrently. Leaving the
viewport cancels outstanding requests. A room switch clears the in-memory
cache. Edits invalidate replaced sources even when the message ID and
caption stay unchanged. JPEG, PNG and WebP previews are limited to 16 MiB
encoded and five megapixels decoded. Telegram supplies photos, link
images and attachment thumbnails. Matrix uses the SDK for both plain and
encrypted media. Only server-provided group identities form albums.

On Linux, 33 fixture tests, 73 all-feature tests and the separately run
desktop font check passed. The checks exercise the Matrix SDK thumbnail
endpoint on loopback, Telegram rendition selection, out-of-order completions,
scrolling, album edits, replacement and cancellation. Playback, animated media, composition,
uploads and pickers remain separate work. Live account verification
remains open under D8. Physical GPU testing and font collections are
also outstanding.

#### 48.6.3 — Responsive conversation layouts

Compare the synthetic [split conversation](48-reference/conversation.png)
and [360 px conversation](48-reference/narrow.png). The reference for the
62 px chat rows and 46 px avatars is Telegram Desktop’s
[dialog stylesheet](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/dialogs/dialogs.style#L86-L97).
Its [chat stylesheet](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/ui/chat/chat.style#L12-L49)
informed the 430 px bubble limit and message padding.

Two local Telegram Desktop window captures on 2026-12-28 showed the
empty conversation pane and an open channel. The client area measured
954 × 859 px excluding the title bar and shadow. The table compares
captured pixels with Uvvy’s synthetic [inbox](48-reference/desktop-inbox.png)
and [conversation](48-reference/desktop-chat.png) at that size.
The Telegram screenshots were discarded.

| Region | Installed Telegram Desktop | Uvvy |
|---|---|---|
| Navigation | 72 px vertical folder rail with counts | 72 px rail with account-scoped shortcuts and counters |
| Inbox | 315 px white list, 54 px search header | 315 px white list, 54 px search header |
| Chat rows | 46 px avatars, 62 px basic rows, 72 px tagged rows | Same measurements, plus corner account badges and a 22 px draft line when needed |
| No selection | Wallpaper and centered prompt beside the list | Original gradient and line drawings, centered prompt |
| Open channel | 567 px pane, 54 px header plus divider, 46 px broadcast bar | 566 px conversation beside a 1 px divider, 55 px header, 46 px composer |
| Media | 430 px white card, edge-to-edge media, caption, reactions and time below it, 40 px comment row | 430 px maximum, edge-to-edge media, caption, reactions and time below it. No channel comment row yet. |

The captures do not establish private-chat composer or outgoing bubble
geometry. Uvvy uses pale green outgoing messages, a reply control, account
badge, emoji picker and send button. Attachment composition and audio
input remain separate work.

The descriptors use Syna rows, columns, grids, stacks and wrapping
layouts. The chat list takes 33% of the window, clamped to 270–420 px,
beside the rail. Below 760 px the conversation replaces the inbox.
The application positions panes and overlays in Rust. Syna’s after-layout
callback fits text fields and the gallery bitmap into descriptor slots.
The editor keeps its draft and selection through live changes to button width.

The [folder test](48-reference/folders.png) uses two accounts with
identically named folders. Short windows retain the folder browser when
shortcuts no longer fit. Three concurrent requests at most fetch visible
Telegram profile pictures and Matrix room thumbnails. The in-memory avatar
cache uses session and room identity. Replacing a photo, leaving the
viewport or signing out cancels pending requests. Initials remain as a fallback.

On Linux, 37 fixture tests, 79 all-feature tests and the separate desktop
font check passed. The resize test covers 360, 440, 759, 760, 1060 and
1440 px. Avatar cancellation and stale completions were tested with
synthetic account data. Live service verification remains open under D8.
To regenerate the captures, run the Uvvy product tests with
`UVVY_CAPTURE_DIR` set to an existing directory and
`UVVY_CAPTURE_DESKTOP_FONTS=1`.

#### 48.6.4 — Message quotes, reactions and context menu

The [narrow fixture](48-reference/quotes.png) shows a photo reply and two
rows of reactions. The quote reserves a 40 px inset with an accent,
author, single-line excerpt and optional 32 px crop. Clicking it reveals
the loaded parent, including an individual album member. A missing parent
has an unavailable label. Spoiler previews remain concealed. Reactions
wrap independently of text selection and preserve the original message key.
Small groups of Telegram reactors can use available account-scoped portraits.
Other chips show counts.

[Desktop attaches a reaction selector](https://github.com/telegramdesktop/tdesktop/blob/ee5819bf3913f9e61cb4135c07bb37f58798711e/Telegram/SourceFiles/history/view/history_view_list_widget.cpp#L4769-L4810)
to a menu built from the clicked item, selected text and media.
[macOS also checks reaction availability](https://github.com/TelegramMessenger/telegram-macos/blob/46a3378ec05122a2adddd6ba32e0419f6c770a26/packages/ChatUI/Sources/ChatUI/AddReactionManager.swift#L198-L247).
Uvvy’s [message menu](48-reference/menu.png) has six quick reactions.
See [ADR 0124](../adr/0124-uvvy-message-menu.md) for grouping and the
[recipient shortcuts](48-reference/forward-menu.png).

| Context | Uvvy behavior |
|---|---|
| Writable message | Toggle a reaction or target the composer reply at the clicked message. |
| Text and links | Select text, copy a selection or message text, copy a single visible link or an available service permalink. Protected content restricts copying and forwarding. |
| Photo, quote or spoiler | Open the clicked photo, go to the original message or toggle spoiler visibility. |
| Eligible destination | Choose a writable chat in the same session and confirm there. Telegram forwards the original and Matrix sends a text copy. |
| Own connected message | Edit plain text or open the existing deletion confirmation. |

Telegram also has contextual commands for pinning, moderation, translation,
poll administration, multi-message selection, saving media and inspecting
who reacted. Those and service-specific reaction pickers remain open.
On 2026-12-29, 41 fixture tests and 85 all-feature tests passed. The
separate Ubuntu emoji check, Clippy and the live-feature build passed.
Synthetic input covered right-click, keyboard access, individual album
photos, changing permissions, confirmation before forwarding or deleting
and removal of one reaction while keeping another. Live checks remain
open under D8.

### 48.7 — Composer, media and expressive input

Add formatting preview, attachment selection, uploads, gallery composition,
poll creation, sticker packs, GIFs and emoji. Share search, recents and
favorites where supported. Bound decoding and texture memory. Pause hidden
animations, respect reduced motion and scope downloads to the correct
account. Protect unsent drafts on navigation and failed uploads.

**Exit** — Send supported types in each private test conversation. Verify
from the second client and retry interrupted transfers without duplicating messages.
Test keyboard-only use, accessible names and switching to a backend without
polls or stickers while the picker is open.

### 48.8 — Measure local storage and search

Start the benchmark harness in 48.2 and collect the first live baseline
in 48.4. [ADR 0123](../adr/0123-uvvy-grammers.md) establishes the primary
Telegram store. Decide on additional persistence only after D11.
The [Matrix SDK](https://docs.rs/matrix-sdk/latest/matrix_sdk/) manages its
own state and encryption stores. Use each SDK’s public interfaces. Keep
decrypted Matrix content out of secondary persistent indexes.
Accelerate what the user sees first with a bounded in-memory window,
prefetched neighbors and incremental projections.

| Candidate | Question |
|---|---|
| Uvvy Telegram and Matrix local history and supported search, measured separately | What does the user wait for with no duplicate storage? Separate remote work and unavailable offline queries. |
| Same path plus bounded RAM | Does caching visible and adjacent pages eliminate the delay? |
| [rusqlite](https://docs.rs/rusqlite/) with [SQLite FTS5](https://www.sqlite.org/fts5.html) | What does a shared local projection with full-text search cost? |
| [Tantivy](https://docs.rs/tantivy/) for text, optionally [redb](https://docs.rs/redb/) for ordered keys | Can a specialized index justify its extra storage, write and recovery costs? Add the key store only if ordered reads are a bottleneck. |

Use the same seeded multilingual conversations at 1k, 10k and 100k messages,
then 1M for storage stress. Test cold launch, warm reopen, paging 50 messages,
jump to unread, hashtag and combined full-text queries, incremental imports,
edits and deletions during search. Compare equivalent results to a reference
scan. Benchmark both live adapters separately on authorized data of recorded
size. Never compare a remote request to local lookup as a database speedup.

Run release builds with fixed seeds, hardware and cache conditions. Separate
first run, warm-up and steady state. Record command, revisions, repetitions,
p50/p95/p99 time to first useful paint and complete results, indexing lag,
frame misses, CPU, RSS, disk size, write volume and rebuild time. Suggested
adoption gate for a second index is at least 25% lower p95 on a named slow
workflow across three runs, equivalent results and no material regression
in startup, scrolling or memory. Agree on absolute budgets from baseline
measurements before selecting storage.

Test crash recovery, migration, corruption and rebuild. Partition by account.
Purge local derivatives on deletion, expiry and logout. Exclude sensitive
and disappearing content from secondary storage. Verify all persistent
copies including index files and journals against the approved encryption
and retention policy. Keep the simpler path if the evidence is inconclusive.

### 48.9 — Package and verify across hosts

[ADR 0125](../adr/0125-uvvy-live-default.md) covers the three native desktop
release builds in Uvvy's GitHub Actions workflow. On Linux, `just windows`
builds the Windows GNU release and `just windows-test` runs offline smoke
checks under Wine using a separate debug build.

Uvvy inherits [Syna's target-specific GPU backends](../adr/0126-wgpu-targets.md)
through `syna-wgpu`. Check the application dependency tree as well as Syna's
when updating Vello or wgpu, since Cargo combines features across dependencies.

After D12, run the product test from clean Linux, macOS and Windows
installs with both adapters packaged and development watchers excluded.
Check clipboard, IME, shortcuts, screen readers,
scale, focus, resume, credential storage, updates and removal of local state.
Replay on Android, iOS and web with narrow layouts, virtual keyboard and
lifecycle transitions. Record per target which adapters ran, what failed,
a minimal reproduction and the phase responsible. Do not silently substitute
a relay for an unavailable native library.

**Exit** — Publish the workflow matrix and paired captures, the dependency
and storage reports, replay seeds and exact commands. Track desktop input
in phase 50, sustained 120 Hz measurements in 51, mobile blockers in 52 and
browser blockers in 53. Keep missing live coverage explicit. Re-run affected
checks after fixes. Phase 49 remains independent of messaging services.

## Reproduction contract

From the Syna root run `just check-deps`, `just build`, `just test` and
`just clippy` for framework changes, plus `just l10n` for localized changes.
Run the existing prototype from `~/Projects/uvvy` with the sibling
`~/Projects/syna` checkout present.

```sh
cargo test --locked
cargo test --locked --features dev
cargo test --locked --features dev product_test
cargo clippy --locked --all-targets --features dev -- -D warnings
cargo fmt --check
cargo run --locked --features fake -- --fake-data --headless
cargo run --locked --features fake -- --fake-data --replay mixed-inbox --seed 48
cargo run --locked --release --features fake -- --fake-data --bench-cache --messages 10000 --seed 48
UVVY_FIXTURE_STATE="$PWD/target/fixture-state.json" just fake
SYNA_DEV=1 cargo run --locked --features dev,fake -- --fake-data
```

For 48.4, follow Uvvy's Linux SDK setup first. The all-feature tests
need permission to bind a local loopback socket. They use no live accounts.

```sh
just build
just test
just clippy
```

`--fake-data --headless` writes `inbox.png`. The replay exits on the first
divergence. The benchmark checks 50-message pages and a linear hashtag
scan over synthetic multilingual data in RAM. Extend it with SDK
baselines once dedicated accounts are authorized for 48.4 and storage
candidates in 48.8.

Record a sanitized trace and the first divergent event on failure. Keep
smoke, replay and benchmark fixtures independent of user accounts. Enable
live checks separately with a dedicated profile and no secrets in arguments.
