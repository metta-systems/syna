# 0120 — Keep account organization and local preferences separate

Accepted 2026-12-28 · [Phase 48.5](../plan/48-uvvy.md#485--consistent-search-and-organization) · [D9](../plan/48-uvvy-decisions.md)

The user chose native folders and tags within each account, plus Uvvy saved
filters across accounts and personal labels for chats and messages. A native-only
model would leave organization dependent on each protocol. Show the origin of
each grouping and reserve server mutations for explicit native actions.

Use persistent account and item identities for labels. Reopening an account
must preserve its labels even if the SDK assigns different runtime keys.
Check that changing a personal label leaves native tags intact. Keep textual
hashtags searchable independently.
