# Phase 38 — Riverpod-style providers

Accepted in [ADR 0086](../adr/0086-provider-scopes.md) under [ADR 0078](../adr/0078-flutter-crates.md). Keep
[syna-providers](../../../crates/syna-providers/src/lib.rs) independent of the
widget adapter. Use World signals and the existing reactive graph.

Phase 37 started with independent roots, transitive revision watches and
a full tree rebuild on provider changes. See the [provider guide](../../../crates/syna-providers/README.md)
for the current lifecycle and adapter API.

## 38.1 — Nested scopes and overrides

1. Preserve standalone roots. Resolve reads and watches through a parent
   chain. Test a derived provider that reads both shared and overridden data.
2. Decide where writes land, how to remove an override and how invalidation
   differs from removing one. Cover family members, sibling isolation and
   overrides installed after a watch begins.
3. Exercise scope teardown with pending requests. Reject stale, cross-scope
   and post-disposal completions.

**Check** Run without Flutter. Compare the observed values and invalidations
in a root, two siblings and a grandchild. Verify that changing a shadowed
value leaves the child idle and removing the override resumes inheritance.
Return graph node and edge counts to baseline.

## 38.2 — Derived values and lifetimes

1. Decide cache ownership and lifetime defaults. Share repeated derived work
   where resolution is identical. Keep untracked reads distinct from watches.
2. Exercise conditional dependencies, equal results, cycles and invalidation.
   Dispose resources once on replacement or teardown.
3. Test temporary unsubscribe and resubscribe during reconciliation. Keep
   durable application state across navigation and virtualization.

**Check** Count evaluations in a diamond dependency and after switching a
branch. Measure retained family entries after scrolling through 1k, 10k and
100k keys. Compare cold reads, repeated reads and a single changed source.

## 38.3 — Consumer integration

1. Resolve subtree overrides consistently in builds and event callbacks.
   Exercise a scoped mock in App Center without changing the Linux roadmap.
2. Compare provider-driven updates against a full rebuild. Preserve owner
   identity, focus, pending edits, scroll anchors and covered routes.
3. Verify ordinary ECS observation independently and run the Flutter adapter
   without its default `providers` feature.

**Check** Count rebuilt consumers, live watches and graph edges. Test late
search results, retry, navigation and disposal. Run workspace build, tests,
Clippy, nightly formatting and Markdown parity. Record CPU p50 and p95
separately from rendering and presentation.

## Results

[Scope tests](../../../crates/syna-providers/tests/scope.rs) cover owner writes,
late overrides, inheritance after removal, sibling and snapshot isolation,
diamond evaluation, cycle rejection and stale requests. A projection can
switch branches without changing its value. Refresh acquires the new branch
before releasing the old one. Explicit overrides and keep-alive declarations
survive their final listener. Requests support cooperative cancellation.

[Flutter](../../../crates/syna-flutters/src/tree/providers.rs) retains consumer
builders and traverses the active tree to find changed subscriptions. A dirty
consumer reconciles its subtree. Explicit structural rebuilds, scrolling and
resizing can still describe the entire screen. Provider updates do not tick
covered pages. A pop reconciles the revealed route with current state.

[App Center](../../../examples/app-center/src/checks.rs) initialized the mock
screenshot collection in the Details scope. An install progress change
described seven widgets versus 89 for a full rebuild while preserving button
focus and gallery identity. Native macOS search, retry and Back passed.
All six Markdown configurations matched across 19 captures and the command
trace. The adapter tests passed with `providers` disabled.

### Measurements

Apple M3, macOS, release build, working change `tkmyyuuqxzkm`. Run
`cargo test --release -p syna-providers -p syna-flutters profile_provider -- --ignored --nocapture`.
Each family run kept 32 subscriptions, 34 entries, 66 graph nodes and 96
edges. After unmount, zero entries and zero nodes remained.

| Family keys visited | Mount p50 / p95 | Cached read p50 / p95 |
|---|---|---|
| 1,000 | 667 / 834 ns | 167 / 208 ns |
| 10,000 | 667 / 792 ns | 166 / 208 ns |
| 100,000 | 625 / 1,417 ns | 125 / 333 ns |

For 256 writes to one of 128 consumers, selective updates took 5.71 µs p50
and 5.92 µs p95. Full reconciliation took 213.08 µs p50 and 227.75 µs p95.
These CPU samples include commits and reconciliation. They exclude layout,
GPU work and presentation. No new external dependencies were added.
