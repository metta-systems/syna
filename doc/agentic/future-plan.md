# Future plan — Toolkit adapters, accessibility and Vesper

## Toolkit and accessibility adapters

- Run a separate [typed-message workshop (2B)](adr/0080-flutter-authoring.md). Implement the same App Center interaction using an application intent enum and compare routing, replay, boilerplate and borrowing with invocation-context callbacks.

- Let toolkit adapters offer layout helpers and extension traits over [typed placement properties](adr/0029-independent-layouts.md). Keep each algorithm usable directly through the ECS.
- Follow [ADR 0078](adr/0078-flutter-crates.md) for the Flutter adapter, Yaru controls and independent providers. Keep adapter-specific widget traits outside the ECS core.
- During Linux host integration, replace the [App Center mock providers](plan/37-flutter-catalog.md) with Linux package services. Keep mock overrides available for tests.
- Near term, evaluate Linux accessibility toolkit integration independently of the Vesper schedule. Test the AccessKit Unix bridge with AT-SPI and Orca on the chat demo. Investigate reliable screen reader status for Linux and Windows under [ADR 0044](adr/0044-accessibility-preferences.md). Check focus, virtual item counts, offscreen navigation, activation and announcements before choosing any additional toolkit.

## Vesper surfaces, input and composition

Use this checklist for [phase 49](implementation-plan.md#49-metta-and-vesper-integration) under [ADR 0102](adr/0102-roadmap-order.md). Recheck interface names and target assumptions against the current Vesper checkout. Embedding, GPU integration and protocol extensions are follow-ups beyond the first interactive test.

[Host plan](implementation-plan.md) · [Render isolation](plan/06-render-isolation.md) · [Architecture](architecture.md)

**Goal** — Present the counter alongside an independent client, then demonstrate safe embedding, resize and input during animation.

## Start from the host prototype

Bring the working counter, recorded inputs and reference frames from [phase 6](plan/06-render-isolation.md). This is the first phase that needs a Vesper checkout. Compare its available services with the calls the host example actually makes. Keep new platform dependencies in the adapter and replay the headless example after any changes to shared code. See [ADR 0002](adr/0002-portable-core.md).

## Establish a no_std build

- [ ] Check each portable crate in isolation with the Vesper toolchain. Inventory remaining `std::` uses and implicit prelude dependencies such as `Vec`, `Box`, `String` and formatting macros. Explicit `core` and `alloc` imports alone do not establish compatibility.
- [ ] Verify allocator and atomic support for shared data. Decide how to provide hash collections and host services such as clocks, channels and worker threads. Keep host benchmarks and window adapters buildable.
- [ ] Inspect enabled features for each target build and link a minimal headless client before adding rendering.

## Verify text portability before porting

- [ ] Repeat the phase 7 Parley check against the actual Vesper target and toolchain. On 2026-12-17 a standalone `#![no_std]` caller of Parley 0.14.0 passed `cargo check` for both `aarch64-unknown-none` and `aarch64-unknown-none-softfloat` with `default-features = false` and `features = ["libm", "complex-scripts"]`. The host uses `std` instead of `libm`. Keep system font discovery disabled. Parley requires `alloc`. Isolate this check from the host workspace so Cargo feature unification cannot re-enable `std`. See [ADR 0012](adr/0012-shaped-text.md).
- [ ] Check the full feature graph for accidental `std` activation, including `ttf-parser`, `syna-layout`, `syna-text` and vello_cpu. Verify the allocator, atomics, math support, stack usage, font access, binary size and ICU data footprint. A standalone compile does not prove that Syna links or runs on Vesper.
- [ ] Link and run the [phase 7 fixtures](plan/07-text.md) on target. Compare fallback, line breaks, ink bounds and CPU output before considering a different shaping engine.

## First client on the existing interface

1. Recheck Vesper’s `interfaces/compositor/compositor_v1.if`, `userspace/libs/compositor-core/src/surface.rs` and `userspace/gui/compositor/src/`. Trace the client badge, key table, Frame mappings, input buffers and cleanup paths. Check the target allocator, thread support and GPU service before porting the worker.
2. Create a window and map its compositor-owned 2 MiB Frames. Respect the reported pixel order, premultiplied alpha and row pitch. Handle partial Frame installation. Rasterise the phase 6 scene into mapped pixels and call `commit` with the damaged rectangle. Window destruction currently leaves surface memory unrecycled.
3. Post input buffers and group records by window through `Sync`. On `Dropped`, recover state with `snapshot`. Route window-local input through hit testing, capture, target and bubble. Update focus and pointer capture on transitions.
4. Launch a second client that draws directly into its own surface. Check independent redraw, focus transfer and rejection of cross-client `commit` and `destroy`. Placement has separate authority and can address other clients’ windows.

## Resize through window placement

5. Follow the separate placement import in `userspace/wood/vesper/interfaces/imports.if` and include `set_size`. Vesper declares `window_placement_v1.set_size(window, width, height)` in `interfaces/compositor/window_placement_v1.if` (UI-COMPOSITOR-14). The handler in `userspace/gui/compositor/src/windows.rs` returns `NoWindow` for an unknown window and `NotImplemented` for a live one. On either error, discard the pending request. Never apply the requested dimensions to the old mapping.
6. Track Vesper’s `doc/agentic/ui-compositor-implementation-plan.md` for the proposed `ResizeOffer`, replacement surface and swap. Exercise negotiation with a host double until available. Keep rendering at the confirmed size while an offer is pending. Prepare the replacement mapping and layout together, then publish the new bounds, hit regions and full repaint on successful swap. Preserve the old surface on failure and retire it only when safe.

## Protocol work for full acceptance

7. Map the phase 6 renderer’s operations to [Vesper’s native graphics API](adr/0001-vesper-graphics-api.md) as it becomes available. Trace resource creation, GPU submission, completion and compositor handoff. If a wgpu compatibility shim becomes available, replay the same scenes through it and compare with direct native calls.
8. Trace embedding, acquire/release fences and presentation feedback across the available services. Implement the agreed lifecycle and simulate missing operations separately. Exercise client exit and failed attachment.
9. Assign animation ownership and correlate input with displayed transforms. Move a window while its label animates. Pause UI processing and verify that independent animations continue and resumed input targets the visible control.

## Acceptance and measurements

- [ ] Compare native output with the host reference and mapped pixel baseline. Measure copies, readback and latency. If the shim is available, check the same output and lifetime guarantees through it.

- [ ] Verify both current `set_size` errors. A live window must remain drawable at its original size after rejection. Separately exercise repeated offers, failed allocation and successful swap under load.
- [ ] Verify two clients, dropped input recovery, embedding and teardown. Check that delayed fences prevent early reads or reuse.
- [ ] Compare hit targets with displayed positions during motion, interruption and cancellation. Report simulated checks separately from Vesper results. Keep unsupported cases open.
- [ ] On Raspberry Pi where possible, record CPU/GPU time, idle wakeups and p50/p95/p99 input-to-present latency under bursts, resize and independent animations. Without presentation timestamps, report input-to-commit separately.

**Open decisions for [ADRs](adr/README.md)** — Should Syna use the native API directly or through a future wgpu shim? Which capabilities and GPU service operations support these lifetimes? Who owns each animation and how does input recover the displayed transform?

## Incremental Markdown parsing

**Resume when the new editor’s pure-Rust Tree-sitter replacement is ready.** Use that engine in Syna’s Markdown editor, following [ADR 0069](adr/0069-incremental-markdown.md). Keep Ropey and pulldown-cmark in the meantime.

- Follow the [tree-sitter-md input model](https://docs.rs/tree-sitter-md/latest/tree_sitter_md/struct.MarkdownParser.html). Let the parser request bytes at arbitrary offsets from a stable Ropey snapshot. Return the suffix of the containing chunk without flattening the document. Allow the parser to revisit earlier offsets.
- Apply each edit to the previous syntax tree and reuse unaffected subtrees. Explore separate block and inline parsing. Map changed ranges to Syna’s retained blocks and preserve selection, source offsets and accessibility across edits.
- Compare incremental results with a full parse for Unicode, incomplete syntax, nested lists, fences, tables, distant link definitions and footnotes. Repeat the [phase 35 traces](plan/35-resource-optimization.md) for latency, memory and package size.

## Markdown adapter comparison

[ADR 0047](adr/0047-declarative-composition.md) makes the [ECS app](../../examples/markdown-window-ecs/) the reference. Keep it independently runnable. Add separate packages as each frontend is exercised, starting with Syna markup, then one per supported adapter including QML, Slint and [Flutter-style traits](adr/0039-flutter-adapter.md). Exercise runtime and generated Syna descriptions against the same fixtures.

- Extract only toolkit-independent material such as source fixtures, document operations, command meanings, catalogs and replay data. Each app must demonstrate its own construction, layout, bindings, state ownership and event routing.
- Run the same workflows for reading, editing, search, undo, IME, clipboard, scrolling, links, tables, theme, scale, localization, keyboard navigation and accessibility. Compare document bytes, focus, selection, semantic trees, layout and pixels. Record intentional presentation differences.
- Publish a feature matrix, source comparisons and comparable measurements for startup, binary size, memory, frame time and rebuild or reload behavior. Record missing features explicitly before claiming parity.
