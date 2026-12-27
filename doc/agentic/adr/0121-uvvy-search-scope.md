# 0121 — Require explicit remote search

Accepted 2026-12-28 · [Phase 48.5](../plan/48-uvvy.md#485--consistent-search-and-organization) · [D10](../plan/48-uvvy-decisions.md)

The user chose immediate local matching and explicit opt-in for each remote
account or chat. Automatically extending the search after a delay would send
unfinished queries to a service. Editing text, navigating scopes and restoring
a saved filter must stay local. Keep encrypted Matrix content local.

Identify the destination before sending. Merge pages by scoped identity,
isolate failures and discard late results after a query change or logout.
Test that local searches issue zero remote requests.
