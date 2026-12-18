# Phase 26 — Developer tools

[Roadmap](../implementation-plan.md#26-developer-tools) · [Typed properties](../adr/0007-typed-properties.md) · [Reactive bindings](../adr/0009-reactive-bindings.md) · [Independent motion](../adr/0032-declarative-motion.md) · [Inspector research](../../research/04-hierarchical-reactive-ecs.md#L464)

## Existing evidence

The [property registry](../../../crates/syna-world/src/property/registry.rs) erases types for validation and mutation. Registration requires no formatting trait. The [binding graph](../../../crates/syna-reactive/src/lib.rs) exposes inputs, subscribers and revisions for known nodes. [Layout](../../../crates/syna-core/src/layout.rs) reports pass starts and frame totals. These counters alone cannot explain why a particular paragraph reflowed.

[Markdown editing](../../../crates/syna-markdown-view/src/editing.rs) can update a mounted label and row height directly. Structural edits can replace block keys and remount rows. Trace both paths without assuming every edit ran a binding.

## Accepted decisions

[ADR 0033](../adr/0033-inspection.md) records the optional read-only API, type-specific formatting and a separate graphical inspector built with Syna.

## Implementation steps

1. Record the decisions in an ADR. Capture release baselines for typing, scrolling, idle frames and binary size before instrumentation.
2. Snapshot the selected entity, generation, ancestry, components, local and effective values, origins and layout bounds. Distinguish bindings from literals and component styles. Read without committing, consuming journals or creating subscriptions.
3. Traverse actual dependency edges in both directions. Check conditional dependency replacement, failed commits and recycled rows. Report dangling edges separately from valid unsubscribed signals.
4. Correlate an edit with its block key, entity, property or tree mutation, invalidated passes, measurement and changed geometry. Follow visual IDs through extraction to the applied epoch and renderer damage. Keep autonomous animation samples distinct from keystrokes. Bound history and report dropped events.
5. Exercise a wrapping edit, a structural replacement and a paint-only change in the reader. Show the selected bounds and the recorded reason for reflow. Preserve focus, selection and IME. Avoid recording document contents in traces by default.
6. Follow [workspace validation](README.md#validation-across-phases). Compare compiled-out, enabled but idle and recording configurations at 1k, 10k and 100k entities. Verify unchanged application pixels and subscriptions, measure p99 against 8.33 ms and report memory and binary size.

## Host walkthrough

```sh
cargo run --release -p markdown-window --features live-inspector -- --inspect
cargo run --release -p markdown-window --features inspect -- --inspect-trace
```

With the GUI feature enabled, F12 opens or closes the second window. Switch the left pane with **World** (W) or **Accessibility** (A). Select a row and scroll either pane.

**Accessibility** shows a live snapshot from the Markdown window’s AccessKit tree builder, even when VoiceOver is off. It applies the macOS adapter’s common filter. The mint bar marks application focus. Selecting a row inspects its role, text, actions, bounds and selection without moving that focus. The inspector can display the entire document, including Markdown source in edit mode. It does not record this text in trace history or track VoiceOver’s private cursor.

With AccessKit active, press Up or Down in the Markdown viewer to step through readable blocks. Check that the mint marker advances once per press, including across wrapped paragraphs and short list items. The wheel still scrolls by distance.

In **World**, click a tab or press its number.

1. **Properties** shows the component types, local state, effective value and supplying entity or fallback. A linked field opens its graph node. Identity uses slot and generation in the current world.
2. **Bindings** follows inputs and subscribers in either direction. The Edit/View caption reads the root surface token. Switch the theme with F3 in the reader to exercise the link. Revision and dirty state belong to the graph node.
3. **Frames** follows the latest visual transaction. Click a previous epoch to review it. Click the tab again to return to the latest. Press F2 in the reader and type to compare changed fields, actual passes, wrap width, layout bounds, visuals and damage.
4. **Bounds** highlights the selected layout rectangle on a separate scaled map. Click a rectangle to select its entity. The preview draws up to 512 preorder entries and uses committed layout geometry. Animated presentation and arbitrary clips can differ.

The inspector owns its own UI, text engine, scene and GPU surface. The host routes events by window ID. It creates no inspector window until requested. Closing the inspector releases its history and stops layout tracing.

## Portable API

Enable `syna/inspect` and use `syna::inspect`. Call `Formats::inspect` with a world, layout and live entity. Unregistered types display as opaque and strings show their byte length. Use `formats.register::<MyType>(...)` for a custom formatter. The default inspector never formats document text. Treat custom formatters as trusted application code.

`Graph::capture` copies committed links and dirty markers. Compare `graph.stale(&world)` before and after unmounting against a fresh capture. Removed generations in an old capture are expected. Missing or asymmetric links in the fresh graph indicate a problem.

Call `Layout::begin_trace` before a UI update. Pass the application subject, layout, frame statistics, extractor and resulting transaction to `History::capture`. Match `Damage::new` to that epoch after a successful renderer draw. Damage is the union of logical dirty rectangles for the whole transaction. Redraws without operations increment a separate counter. Superseded epochs can have no matching draw. The reader retains 120 transactions, at most 4,096 layout events per update, 32 causes and 16 visual IDs per subject. Truncation and eviction are reported.

## Verification

The deterministic CPU replay inserts one W inside a paragraph at 340 logical pixels. The same label wraps from 19.8 to 39.6 pixels at 292.4 pixels available width. Newline replaces the block and changes the label generation. The palette switch performs zero measurements and arrangements. Tests compare rendered pixels, focus, selection and binding statistics with recording disabled. Other tests cover conditional subscriptions, failure rollback, teardown, bounded history, delayed damage and the four GUI tabs.

The workspace build, 177 all-feature tests, strict Clippy and formatting passed. The native `--inspect --smoke` check presented both windows, exercised editing, IME and resize and confirmed damage delivery. Headless traces matched byte for byte with and without the GUI feature. Metal replay checked retained output against full redraws at 1× and 1.5×. With recording enabled, scroll p99 was 2.61 and 2.89 ms.

A worker regression test exposed an empty draw when animation rounding reached the target early. The worker now skips autonomous samples with empty damage while preserving the deadline and honoring explicit window exposes. A separate constant-value track tests this case.

### Profiling

Apple M3, macOS arm64, release build on parent `ff54fcfa` with phase 26 changes. Use `--typing` and `--replay` with no features, then with `--features inspect` and optionally append `--record` after the replay argument. The table shows p99 milliseconds for 100 edits in 10k blocks and 120 CPU scroll frames. The last row measures the GUI build with the window closed.

| Configuration | Plain edit | Structural edit | Scroll 1× | Scroll 1.5× | Binary bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| Compiled out | 0.214 | 6.021 | 1.537 | 1.105 | 21,427,216 |
| Available, idle | 0.217 | 6.535 | 1.530 | 1.094 | 21,543,344 |
| Recording | 0.295 | 6.069 | 1.563 | 1.112 | 21,543,344 |
| GUI available | 0.223 | 6.356 | 1.575 | 1.103 | 21,880,288 |

The pre-change binary was 21,382,320 bytes. The sample now binds caption color to the surface token in every configuration. Compare configurations from the same revision. Host load varied substantially. An earlier run during builds reached 41.01 ms for structural edits and 20.14 ms for wide scrolling. The sequential runs exclude inspector drawing, which runs synchronously on demand in the host event loop. They do not establish native 120 Hz presentation.

Run `cargo bench -p syna-core --bench inspection` with and without `--features inspect`. The fixture pairs each label with a viewport. It measures 100 updates after warmup. With 1% of labels changing color, layout p99 in microseconds was as follows.

| Entities | Compiled out | Available, idle | Recording |
| ---: | ---: | ---: | ---: |
| 1k | 12.25 | 14.33 | 13.58 |
| 10k | 26.38 | 43.17 | 31.75 |
| 100k | 202.96 | 212.38 | 213.88 |

At 100k entities, idle p99 was 84 ns in all three modes. The headless trace process peaked at 20,201,472 resident bytes. Per-entity memory, allocation counts and hardware cache misses were unavailable.
