# Phase 34 — Live reload

34.0 implemented 2026-12-20 · [Authoring guide](../../declarative-ui.md#live-reload-during-development) · [Diagnostics](../adr/0056-development-diagnostics.md) · [Window messaging](../adr/0063-window-loopers.md) · [Reader ownership](../adr/0064-reader-migration.md) · [Named states](33.1-named-states.md)

## Starting point

[Screen reconciliation](../../../crates/syna-declarative/src/mount.rs) checks the initial plan before replacing the current program. Output connection and the first reactive flush can still fail after replacement. [The reader](../../../examples/markdown-window-syna/src/reader/markup.rs) loads a file at startup and checks required keys. A matching key under a different parent can still replace the entity behind a retained handle. [Fluent catalogs](../../../examples/markdown-common/src/lib.rs) are embedded.

## Implementation

1. Establish an opt-in development session. Keep reload scheduling, file watching and resource preparation reusable. Keep required reader exports and file selection in the application. Leave generated production builds independent of file watching.
2. Watch explicit paths, including rename-on-save and temporary deletion. Debounce edits, read complete snapshots on a worker and post typed updates through the existing window messenger. Coalesce pending changes and discard stale results. Stop watchers with their owning session. Allow headless tests to inject snapshots without a native event loop.
3. Stage markup, CSS or SCSS and Fluent resources together. Revalidate changes against the last accepted snapshot. Check required exports, component compatibility, source connections and reactive failures before destroying live state. Test a failure during the first flush. Publish a successful batch on the owning UI thread.
4. Retain compatible keyed controls. Explain which components would reset. Protect live editors and required handles from destructive replacement. Display accessible diagnostics separately and clear them after recovery. Keep Rust changes and generated-only artifacts on the rebuild path.
5. Exercise the Markdown reader while typing. Cover theme and locale changes, nested states, invalid edits, correction and removal. Demonstrate the opt-in launch command and document restart boundaries.

## Verification

- Compare document contents, focus, selection, undo, scroll anchor and retained handles before and after reload. Compare a successful update against a fresh mount with equivalent model state.
- Reject a mixed batch containing one bad resource. Check initial error recovery, malformed markup, invalid selectors, broken catalogs, missing exports, superseded batches and queue pressure.
- Repeat add/remove cycles. Count subscriptions, commands, animation owners and worker shutdown. Verify idle behavior and measure save-to-apply latency separately from UI commit time.
- Run workspace build, Clippy, tests, feature-specific checks and the Markdown comparison. Keep native watching and deterministic replay results separate.

## Research and follow-up

[ADR 0067](../adr/0067-development-reload.md) accepts a shared development-only crate. Check the shipping Cargo graph excludes the watcher, reload session and Rust patch runtime. Keep runtime markup support independent.

[Dioxus](https://github.com/DioxusLabs/dioxus/blob/main/notes/architecture/07-HOTRELOAD.md) separates template edits from compiled patches. Bevy separates [watched assets](https://docs.rs/bevy_asset/latest/bevy_asset/#hot-reloading-assets) from [system function refresh](https://docs.rs/bevy_ecs/latest/src/bevy_ecs/system/function_system.rs.html). Both use [Subsecond](https://docs.rs/subsecond/latest/subsecond/) for Rust patches. The experiment must work without the Dioxus CLI. Binary-crate scope and layout compatibility constrain the experiment.

Next are [34.1, live assets](34.1-live-assets.md) and [34.2, experimental Rust patches](34.2-rust-patches.md).

## Results

- [Watcher and session](../../../crates/syna-reload/src/lib.rs) tests passed with native macOS FSEvents and with the restricted environment’s polling fallback. They cover atomic replacement, deletion and recovery, queue pressure, shutdown and ECS notifications. A native rename reached the test messenger in 68 ms including the 60 ms debounce. Polling took about 250 ms. These are individual samples.
- [Reader tests](../../../examples/markdown-window-syna/src/reader/reload.rs) moved a live Markdown editor into another parent, retained the same entity, draft, focus, selection, offset and undo history, and compared the restored screen with fresh pixels. One debug UI application took 1.35 ms after preparation. File delivery and UI application were measured separately. End-to-end save-to-presentation latency remains unmeasured.
- The first reactive evaluation rejected invalid opacity derived from the live editing flag. Malformed markup, unavailable exports, CSS errors and invalid Fluent resources preserved the working batch. A corrected translation reached the label. An incompatible Find edit waited for explicit acceptance. Ten add/remove cycles kept entity and binding counts stable, removed old command routes and left no motion tracks.
- The native development reader with the inspector applied the initial batch and passed the self-closing presentation, resize and IME smoke test. The watcher tests changed files separately. No interactive inspection of the patch history or screen-reader speech was performed.
- Workspace build and Clippy, all-feature Clippy, reload-enabled reader tests, the Markdown comparison and `just check-shipping` passed. The generated release reader excludes the reload crate and its development dependencies.

### Limits

Cross-parent identity matching is part of the development reload path. It requires a unique compatible key. Sibling-local repeats keep their ordinary matching behavior. The [adapter](../../../crates/syna-declarative/src/mount/reload.rs) requires the same mounted output providers so it can validate live values before applying the plan. Required reader exports cannot be removed through reset approval. Normal runtime reconciliation remains separate.
