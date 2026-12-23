# ADR 0081 — Scrolling, navigation and Ubuntu resources

Accepted 2026-12-21 for [37.2](../plan/37-flutter-catalog.md#372--ubuntu-screen-fidelity).

**1A.** Expose composable slivers through syna-flutters. Share cumulative extents with [keyed lists](0022-accessible-list.md). The adapter must reconcile leaving children so state and provider watches are disposed. Flattening sections in application code would duplicate this work.

**2A.** Retain route elements, owner identities, field drafts, scroll positions and watches on push. Isolate input and semantics immediately. Keep outgoing paint during animated push and pop, then hide a covered route or dispose a popped route. Respect reduced motion. Measure retention before choosing eviction over preserving state.

**3A.** Use authentic Ubuntu assets and Syna painting. Prefer installed Yaru resources on Ubuntu, including Snap dependency mounts. Support bundled offline fixtures for other hosts and deterministic checks. Keep theme discovery in syna-yaru and screens independent of filesystem paths. Track missing theme and resource coverage.

Prefer Syna semantics. Translate Flutter-style authoring into existing ECS owners, placement properties, input scopes, subscriptions and animation tracks. Keep adapter state only for description identity and lifetime information that those mechanisms do not express. Document behavioral differences in the phase record.

## Resource ownership update, 2026-12-23

Keep Yaru theme discovery, font installation, styles and named icon lookup
in `syna-yaru`. Make Flutter controls optional so the declarative PDF reader
can use the same theme without the adapter. App Center owns its catalog and
navigation icon assets, attribution and offline lookup. Each application can
supply its own fallback icons. An unknown name never selects a product logo.
