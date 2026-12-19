# Phase 29 — Shared headless runner

[Host plan](../implementation-plan.md#host-sequence) · [Input](../adr/0014-input-dispatch.md) · [Facade](../adr/0019-syna-facade.md) · [Inspection](../adr/0033-inspection.md) · [Accessibility](../adr/0035-accessibility.md)

**Goal** — Drive two applications with one deterministic runner. Inspect the same committed frame through its pixels, world, focus and portable accessibility tree. Run without opening a native window, acquiring a GPU or using the system clipboard.

## Starting point

- The [counter](../../../examples/counter-window/src/widgets.rs) accepts timestamped input and updates at an explicit time. The [chat](../../../examples/list-window/src/replay.rs) drives a virtual list, types and scrolls, and validates row lifetimes. Both already use CPU rendering.
- The [reader](../../../examples/markdown-window-ecs/src/reader.rs) adds a custom semantic provider, a random startup choice and a native clipboard. Inject fixed choices for deterministic runs.
- [Inspection](../../../crates/syna-inspect/src/lib.rs) supplies read-only properties. The [portable window](../../../crates/syna-a11y/src/lib.rs) owns semantic identity and focus. Reuse these paths. Keep benchmark timing and native presentation separate.

## Implementation

[ADR 0042](../adr/0042-headless-runner.md) records the packaging, script and adapter decisions. The [runner guide](../../../crates/syna-host-headless/README.md) covers the API and command syntax.

1. Confirm the runner dependency tree excludes native window and GPU backends. Keep scenario setup, domain commands and sample data in the applications.
2. Give each run a fresh app, a monotonic manual clock, a logical viewport, scale and deterministic inputs. Reject invalid extents or time travel. Advance animations explicitly and bound any wait for idle because chat avatars loop.
3. Route pointer and keyboard events through normal input paths. Resolve semantic actions against the live tree. Report absent, ambiguous and stale targets with the failing step. Preserve app-defined Enter and shortcut behavior.
4. Commit the frame, apply scene transactions, capture CPU pixels and retire consumed epochs. Snapshot ordered world and semantic trees with keyboard and semantic focus separately. Keep observations read-only. Write requested PNG and tree artifacts to a caller-selected directory.
5. Exercise counter increment, reset and resize, then chat selection, scrolling, menu dismissal and editing. Compare 1× and 1.5× outputs at matching scales. Retain the specialized performance replays.
6. Replay each script on two fresh instances. Compare each checkpoint before continuing. Inject a changed action and verify the diagnostic identifies its index, simulated time, expected state and first observed difference. Test invalid input and ensure unchanged frames produce no extra transactions once motion settles.

**Check** run both applications without a display and compare independent reruns. Confirm a deliberately broken expectation exits unsuccessfully with a reproducible trace. Run [workspace validation](README.md#validation-across-phases) and record which paths still require native testing.

## Verification

Run `just headless`. Both release binaries handle the CLI before creating an event loop. Each compares two fresh instances after every step, including semantic and keyboard focus, world properties, tree structure and CPU pixels. The [counter](../../../examples/counter-window/counter.kdl) exercises 18 steps with a settled idle check. The [chat](../../../examples/list-window/chat.kdl) exercises 22 steps with a 1,000-message list, context menu, bilingual edit, scroll and selection. Both start at 1× and resize to 1.5×. The final images under `target/headless` measure 720 × 480 and 600 × 810 respectively.

A script containing `viewport 640 360`, `advance 15` and `expect-text "Count: 99"` exited with status 1 at step 3 and 15 ms. The [runner tests](../../../crates/syna-host-headless/src/tests.rs) separately inject a divergent Enter handler, exercise invalid and stale targets, and verify pixel diagnostics.

The normal dependency tree of `syna-host-headless` excludes winit, wgpu, AccessKit and arboard. Existing desktop examples still link native backends. Clipboard integration, IME, GPU presentation and spoken navigation require native checks. Replays compare instances on one host with matching fonts and locale.

Separate CLI invocations produced byte-identical copies of all six files. Formatting, build, default and all-feature Clippy, and `just test` passed. The first all-feature run passed the isolated paint test but overlapping builds invalidated two doctest dependencies. After rebuilding, `cargo test --workspace --locked --all-features -- --skip isolated_paint_damage_matches_fresh_extraction` passed the remaining 230 tests, including the doctests. One profiling benchmark remains ignored.

## Host cost

One macOS release sample per configuration on 2026-12-18, using the existing replay flags. Time to first stdout includes replay work and startup. Peak RSS comes from child process resource usage. These samples describe the opt-in build cost and are too noisy to infer a timing regression.

| Workload | Runner feature | Binary bytes | First output | Peak RSS bytes |
| --- | --- | ---: | ---: | ---: |
| Counter `--cpu` | Off | 18,908,672 | 8.5 ms | 14,598,144 |
| Counter `--cpu` | On | 19,691,392 | 19.3 ms | 14,565,376 |
| Chat `--replay` | Off | 19,706,704 | 44.7 ms | 32,997,376 |
| Chat `--replay` | On | 20,326,224 | 65.2 ms | 33,308,672 |
