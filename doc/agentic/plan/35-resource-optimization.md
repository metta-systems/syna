# Phase 35 — Resource optimization

[ADR 0100](../adr/0100-xtask.md) covers desktop smoke tests and packaging the web demos.

Baseline collected 2026-12-20 on Apple M3, 24 GiB, arm64 macOS. [ADR 0040](../adr/0040-optimization-order.md) sets the order. [Acceptance criteria](../implementation-plan.md#35-resource-optimization) remain open. See the [accepted budgets](../adr/0068-resource-budgets.md) and follow-up measurements below.

## Release baseline

Build each package separately with `cargo build --locked --release --no-default-features -p PACKAGE`. Add `--features desktop` for the ECS reader and `--features desktop,generated` for the Syna reader. Measure the executable with `wc -c` and a separate copy made with `strip -x -o OUTPUT INPUT`. These sizes include embedded resources and exclude app bundle overhead. Run the original executable under `/usr/bin/time -l` with `--smoke` for windowed apps and no arguments for the portable counter.

| Package | Executable MiB | Stripped MiB | Peak RSS MiB | macOS peak footprint MiB |
|---|---:|---:|---:|---:|
| counter | 5.91 | 5.45 | 2.19 | 1.17 |
| counter-window | 18.16 | 15.85 | 118.88 | 340.95 |
| list-window | 19.20 | 16.61 | 121.53 | 360.83 |
| markdown-window-ecs | 22.29 | 19.46 | 120.19 | 371.80 |
| markdown-window-syna | 23.21 | 20.16 | 121.30 | 372.49 |

Single smoke runs with default content. The generated reader reported first presentation at 122 ms, the ECS reader at 127 ms and chat at 131 ms on their internal clocks. These are preliminary measurements. RSS and footprint are independent OS metrics. Do not add them or infer GPU memory by subtraction.

## CPU replay

Use the [phase 27 fixture](27-accessibility.md#timings) with 10,000 and 100,000 blocks. Build with `cargo test --release --locked -p markdown-window-ecs --bin markdown-window-ecs --no-run`, then run `SYNA_PROFILE_BLOCKS=100000 /usr/bin/time -l TEST_BINARY phase27_profile --ignored --nocapture`. Timing the executable excludes Cargo. One warmup precedes 100 measured operations. Each process runs accessibility off then on. Percentiles use nearest ranks. All timings below are milliseconds.

| Workload | Accessibility | p50 | p95 | p99 | Over 8.33 ms |
|---|---|---:|---:|---:|---:|
| 10k typing | off | 4.01 | 8.78 | 10.49 | 9 |
| 10k typing | on | 4.35 | 9.11 | 9.53 | 18 |
| 100k typing | off | 42.03 | 44.48 | 46.15 | 100 |
| 100k typing | on | 46.80 | 50.05 | 54.59 | 100 |
| 100k scrolling | off | 0.089 | 0.100 | 0.117 | 0 |
| 100k scrolling | on | 0.446 | 0.469 | 0.486 | 0 |
| 100k idle request | on | 0.377 | 0.400 | 0.407 | 0 |
| 1,024 paragraphs, width change, known size | fixture | 29.17 | 56.98 | 78.28 | 100 |
| 1,024 paragraphs, width change, automatic | fixture | 29.28 | 30.34 | 30.86 | 100 |

Peak RSS was 121.38 MiB at 10k and 2,092.88 MiB at 100k. The latter process recorded 178.5 billion retired instructions and 37.5 billion cycles across all workloads. Separate runs are needed to attribute memory to accessibility, history, text or layout.

Repeat `cargo test --release --locked -p declarative layout_pass_cost -- --ignored --nocapture`. The known-size fixture now supplies the Find row width after its ordinary tick reads the previous slot. It again verifies zero extra passes. Automatic resizing still takes one extra pass. The isolated 1,024-paragraph callback took 28.77 ms at median and follow-up layout 0.38 ms. A second run also missed 100/100 width deadlines, with automatic p99 of 61.53 ms. Some builds and tests overlapped the resize traces. Repeat under quiet conditions before claiming a speedup.

## Sequence

1. **35.1** Build repeatable, isolated measurements for startup, allocation churn, per-entity costs, caches and teardown. Compare repeated open and close cycles. Attribute large-document costs with separate accessibility and history runs.
2. **35.2** Profile typing and structural edits. Start with rope flattening, full parsing and reconciliation in `MarkdownView::refresh`. Preserve Unicode selection, undo, IME, semantics and mode switching.
3. **35.3** Profile width invalidation and offscreen shaping. Verify scroll anchors, caret and accessibility against a fresh layout.
4. **35.4** Repeat tree, extraction, theme, localization, staged recovery and package measurements. Compare CPU and GPU resource lifetimes.
5. **35.4.1** Measure [incremental publication](#incremental-publication) for extraction and input.
6. **35.5** Verify [host and display combinations](#windows-host) and collect per-backend baselines.
7. **35.6** Measure displayed intervals and input latency on a confirmed 120 Hz display. Report CPU and GPU timings separately.

## 35.1 — Allocation and lifetime traces

### Initial measurements

Run `just profile-reader 100000` for the [isolated cases](../../../examples/markdown-window-ecs/src/reader/profile.rs) followed by the original uninstrumented typing trace. Each case runs in a fresh test process. To capture macOS RSS, use the test executable as above with `--features profile-heap` at build time and `SYNA_PROFILE_CASE=on SYNA_PROFILE_BLOCKS=100000 /usr/bin/time -l TEST_BINARY phase35_profile --ignored --nocapture`. The allocator counts successful Rust heap requests. It excludes native allocations, allocator slack and GPU memory. Instrumentation affects latency.

- Alternating insertion and removal at character 2 in a 3.4 MB Ropey document took 42 ns median. With 100 undo snapshots it took 292 ns and retained 410,624 additional bytes, released when history dropped. Flattening alone took 0.179 ms median. One parse of prepared flat text took 28.68 ms and 400,024 allocations. Dropping that document took 4.26 ms.
- The empty entity control retained 94.37 bytes per entity at 100k entities plus 52.43 bytes per entity after building traversal indices. These figures include capacity slack. The actual reader had 44 entities at the sampled viewport.
- Five consecutive open, edit mode, view mode and close cycles without accessibility returned to the starting live Rust heap after each close. The text cache estimate before each close was 17,906 bytes. The first open took 39.84 ms plus 11.77 ms for the first frame. First teardown took 3.37 ms. See the follow-up for process RSS after teardown.
- Activating accessibility took 338 ms, 3.2 million allocations and 433 MiB of additional live heap. Switching back to view mode took 385 ms and teardown took 62 ms. Peak RSS in the separate edit traces was 260 MiB off and 1,178 MiB on before optimization. Investigate retained semantics and intermediate AccessKit updates before changing document storage.

### Accessibility memory and teardown

Repeat `just profile-reader 100000`. The `on` test now separates building providers, composing the portable window, projecting AccessKit nodes and releasing the outgoing update. On macOS, each stage samples resident and peak bytes through Mach after timing. The `cycles` and `cycles-on` cases each open, switch modes twice and close five times in one process. The traces exercise the producer and drop outgoing updates. A native screen reader or inspector retaining its own snapshot will consume additional memory.

| Instrumented 100k workload | Before | After |
|---|---:|---:|
| Initial accessibility nodes | 300,008 | 200,008 |
| Activation allocations | 3,200,184 | 1,685,078 |
| Additional live Rust heap after releasing update | 433.0 MiB | 141.0 MiB |
| Activation including update release | 375.6 ms | 147.4 ms |
| Switch to editing | 343.6 ms | 237.4 ms |
| Return to reading | 368.1 ms | 201.2 ms |
| Close | 56.1 ms | 21.7 ms |
| Peak RSS with editing and both mode switches | 1,183.9 MiB | 583.6 MiB |
| RSS after that close | 710.9 MiB | 373.5 MiB |
| RSS after fifth close, accessibility off | 258.5 MiB | 228.6 MiB |
| RSS after fifth close, accessibility on | 1,176.4 MiB | 555.4 MiB |

Before and after use the same staged instrumentation following 35.3. The optimized five-cycle run peaked at 594.6 MiB with accessibility active. Tracked live heap returned to baseline after every close in both cases. RSS includes allocator-retained pages and native memory. These measurements do not identify which pages remain resident.

[Markdown](../../../crates/syna-markdown-view/src/accessibility.rs) preserves the focusable label and text run for each paragraph, removing a redundant generic parent. It still groups links and preserves semantic roles. [Window composition](../../../crates/syna-a11y/src/lib.rs) bulk-builds the largest provider into a denser ordered map. The [bridge](../../../crates/syna-a11y-accesskit/src/lib.rs) sends offscreen text but reconstructs uncached projections for inspection and selection from the portable tree. Full inspector snapshots trade CPU work for reduced steady memory. A single inline range now reserves one slot instead of four, saving 16.8 MB for this document.

**Budget check.** The original uninstrumented CPU replay uses the separate phase 27 fixture described above. Before lazy providers, five fresh processes peaked at 499–505 MiB each, below the [512 MiB ceiling](../adr/0068-resource-budgets.md). The earlier 891 MiB measurement predates the viewport work. Active typing p99 ranged from 5.69 to 7.47 ms with one deadline miss across 500 edits. Track the heavier mode-switch and repeated-close workloads separately. Activation and mode switches still cause long pauses.

### Lazy providers

Reopened 35.1 under [ADR 0071](../adr/0071-lazy-accessibility.md). The [portable API](../../../crates/syna-a11y/src/lazy.rs) serves any component. The Markdown component supplies logical indices, source and geometry. No demo implements a provider policy. Use [the component guide](../../component-authoring.md#lazy-accessibility) for other applications.

The same `just profile-reader 100000` fixture measured these producer-side results. Reading mode uses a viewport plus overscan. The editor keeps a compact source and line index in Syna. The [AccessKit backend](../../../crates/syna-a11y-accesskit/src/lib.rs) emits all logical lines at activation to preserve native text offsets. Subsequent updates send only changed runs when the line count stays fixed.

| Instrumented workload | Previous | Lazy |
|---|---:|---:|
| Initial reading nodes across the window | 200,008 | 40 |
| Activation allocation requests | 1,685,078 | 509 |
| Additional live heap after update release | 141 MiB | 60 KiB |
| Activation including update release | 147.4 ms | 0.065 ms |
| Switch to editing | 237.4 ms | 93.9 ms |
| Return to reading | 201.2 ms | 30.8 ms |
| Peak RSS with editing and both switches | 583.6 MiB | 283.3 MiB |
| Peak RSS across five active cycles | 594.6 MiB | 290.1 MiB |

Five fresh uninstrumented 100k CPU replays peaked at 251–257 MiB, below the 512 MiB budget. Accessibility-enabled typing p99 ranged from 3.62 to 4.08 ms with zero misses across 500 edits.

Tracked live Rust heap returned to baseline on each close. The fifth active close left 290.1 MiB resident. These measurements exclude memory retained by native assistive clients. Keep the two mode-switch pauses in 35.2.

[Provider tests](../../../crates/syna-markdown-view/tests/accessibility.rs) exercise overscan focus, pinned targets, action retirement and complete enumeration. [Backend tests](../../../crates/syna-a11y-accesskit/tests/updates.rs) compare snapshots to an incremental consumer through recycling, scale changes, editing and IME. They also verify line deltas and reject requests for retired text. Native VoiceOver behavior across virtual boundaries remains a manual check.

## 35.2 — Editing and mode changes

### First editing change

[Document::edit_prose](../../../crates/syna-markdown/src/lib.rs) now accepts paragraph-start edits when the original and resulting first characters are alphabetic and the existing prose guards hold. Changes that could expose Markdown syntax still fall back to parsing. Compare Unicode edits and shifted ranges with a fresh parse.

| 100k-block replay | Before p99 | After p99 | After deadline misses |
|---|---:|---:|---:|
| Original typing, accessibility off | 46.15 ms | 1.73 ms | 0/100 |
| Original typing, accessibility on | 54.59 ms | 7.18 ms | 0/100 |
| Instrumented paragraph start, off | 42.26 ms | 2.71 ms | 0/100 |
| Instrumented paragraph start, on | 53.71 ms | 6.30 ms | 0/100 |

Median paragraph-start allocations fell from 426,295 to 197 off and 426,531 to 433 on. Original combined replay peak RSS fell from 2,093 to 891 MiB, still above 512 MiB. The isolated active trace still peaked near 1,179 MiB. The two traces differ in mode switches and process lifetime. The desktop counter and generated reader still exceed their size budgets by 5.85 and 5.16 MiB.

### Structural edits and mode changes

Run `just profile-editing 10000` and `just profile-editing` (100k). Each release process times 100 alternating operations per case, including frame extraction and optionally AccessKit update production. Use the same 860 × 600 viewport and repeated formatted paragraphs. Insert at byte 5 and backspace for delimiters and soft breaks. Insert two newlines and undo for paragraph breaks. Verify source, selection and projection after each edit batch. These CPU timings exclude native clients and presentation.

| 100k case | Accessibility | Before p99 (ms) | After p50 / p95 / p99 (ms) | Over 8.33 ms |
|---|---|---:|---|---:|
| Toggle mode | off | 33.60 | 0.070 / 0.075 / 0.085 | 0/100 |
| Toggle mode | on | 85.40 | 0.26 / 40.26 / 41.96 | 50/100 |
| Delimiter | off | 37.37 | 0.73 / 0.91 / 1.38 | 0/100 |
| Delimiter | on | 42.45 | 3.79 / 3.92 / 3.98 | 0/100 |
| Soft break | off | 37.10 | 0.71 / 0.87 / 0.94 | 0/100 |
| Soft break | on | 91.00 | 4.03 / 4.15 / 4.26 | 0/100 |
| Paragraph break / undo | off | — | 35.30 / 36.81 / 37.63 | 100/100 |
| Paragraph break / undo | on | — | 38.08 / 39.07 / 39.48 | 100/100 |

At 10k every case passed with accessibility on and off. The separate phase 23 replay (`cargo run --locked --release -p markdown-window-ecs -- --typing`) measured 0.176 ms p99 for 10k delimiter edits.

- The shared Markdown view restores the rendered block when the caret moves or editing ends. Tables, synthetic blank rows and composition can still require rebuilding the projection.
- Reparse isolated paragraphs with the existing parser when boundaries and reference resolution are safe. Compare shifted spans and table cells against a full parse. Actual paragraph splits and history restoration still rebuild the document. The paragraph break trace was added after optimization and has no baseline.
- Preserve unchanged prefix and suffix line IDs across splits and joins. Median allocations for a soft break with accessibility fell from 2,026,538 to 832. The compact ID array costs eight bytes per line and reverse lookup scans it. Entering edit mode still publishes all 200,001 runs for native line navigation. This remains over budget at 100k.

### Deferred parser replacement

Ropey handles source edits and history, but the Markdown projection still maintains a flat string and shifts later source offsets. Defer parser comparisons and the source API redesign until the [new editor’s pure-Rust parser is ready](../future-plan.md#incremental-markdown-parsing). This does not block the remaining phase 35 measurements.

## 35.3 — Viewport resize investigation

**Reference behavior.** Telegram Desktop’s [history resize](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/history/history.cpp#L3744-L3762) chooses a single resize mode for the history. [Each loaded block](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/history/history.cpp#L4467-L4489) visits all messages on width changes. At unchanged width it can reuse heights for clean messages. A separate [list implementation](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/history/view/history_view_list_widget.cpp#L2498-L2529) uses average height to size its preload window. The chat [restores a message and pixel offset](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/history/history_inner_widget.cpp#L5674-L5684) or [follows the bottom when appropriate](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/history/history_widget.cpp#L8802-L8833). It [marks the correction as synthetic](https://github.com/telegramdesktop/tdesktop/blob/dev/Telegram/SourceFiles/history/history_widget.cpp#L11841-L11849).

**Implemented under [ADR 0070](../adr/0070-viewport-resize.md).** [KeyedList](../../../crates/syna-widgets/src/list.rs) tracks each viewport independently and keeps old heights in a Fenwick tree. Visible rows and two neighbors on either side are measured first. Markdown fully measures documents of up to 32 blocks for exact navigation. Heading lookup queries the index directly. Chat uses existing animation ticks for idle work, so a static chat can retain estimates indefinitely.

Run `just profile-resize` in release mode. The first fixture measures allocated-slot delivery and layout. The second runs ten warmups and 100 measured widths in each reader around the middle of 100,000 distinct paragraphs. It includes frame extraction with reduced motion. All timings are CPU milliseconds on the baseline host.

| Workload | p50 | p95 | p99 | Worst | Over 8.33 ms |
|---|---:|---:|---:|---:|---:|
| 1,024 paragraphs, width known | 0.295 | 0.502 | 0.505 | 0.520 | 0/100 |
| 1,024 paragraphs, automatic width | 0.316 | 0.742 | 0.752 | 0.754 | 0/100 |
| 1,024 paragraphs, automatic height | 0.044 | 0.046 | 0.046 | 0.048 | 0/100 |
| 100k drag, ECS | 0.394 | 0.505 | 0.537 | 0.583 | 0/100 |
| 100k drag, declarative | 0.462 | 0.669 | 0.739 | 0.879 | 0/100 |

Automatic width still needs one extra layout pass. Its median fell from 29.28 ms to 0.316 ms across runs. Both drags had zero leading-key drift and at most 29 and 41 text layouts per frame respectively. The first declarative replay missed at 558 and 561 px (12.47 and 13.32 ms). Direct custom text bindings now pass signal handles without copying the document into expression snapshots. A mixed-use test verifies that templates reading the same string still react.

[Focused tests](../../../crates/syna-widgets/tests/list.rs) cover end affinity, jumps, hit testing and exact convergence. The 1,000-row case measures at most 14 rows immediately, zero on a height-only shrink, and converges after 125 batches of eight with no anchor drift. [Both readers](../../../examples/markdown-common/checks/reader.rs) exercise tall paragraph round trips, fresh pixels, caret visibility and AccessKit selection across width changes. Using only requested frame deadlines, both readers finish refining 1,000 headings while keeping heading 500 at the top after a jump.

**Limits.** Markdown waits 80 ms after activity and visits eight rows at intervals of at least 9 ms. A full 100k scan therefore takes at least 112 seconds of uninterrupted refinement. Scrolling resolves newly visible rows immediately. Measure displayed intervals and whole-system power on the target display before claiming sustained 120 Hz.

### Long blocks and idle refinement

The extended `just profile-resize` runs each trace serially. One large paragraph bypassed the readers’ 2 MiB cache and triggered two shaping passes per width. The shared reader configuration now allows 12 MiB on demand. The 64 KiB replay alone still missed all deadlines with that change (17.47 ms p99). [Text extraction](../../../crates/syna-text/src/lib.rs) now reuses the current face and 128 font-and-glyph bounds entries within a paragraph. Flex and component measurements use the same inset arithmetic, eliminating a second wrap at fractional widths such as 438.6 px.

Release CPU times in milliseconds after ten warmups, 100 samples each. The single-block trace scrolls 680 px into repeated words and cycles between 320 and 510 px. It checks every round trip and counts new shapes.

| Workload | p50 | p95 | p99 | Worst | Over 8.33 ms |
|---|---:|---:|---:|---:|---:|
| 65,540 bytes, ECS before | 27.18 | 28.15 | 28.26 | 28.66 | 100/100 |
| 65,540 bytes, ECS after | 1.93 | 2.34 | 2.43 | 2.44 | 0/100 |
| 65,540 bytes, declarative after | 2.27 | 3.48 | 3.57 | 3.62 | 0/100 |
| 100k rows, ECS after | 0.157 | 0.193 | 0.207 | 0.210 | 0/100 |
| 100k rows, declarative after | 0.219 | 0.251 | 0.317 | 0.318 | 0/100 |

Both readers had zero leading-key drift and zero new shapes during the long-block drags. Fresh layouts agree on caret geometry relative to the row and both UTF-16 selection endpoints. Automatic width at 1,024 rows still took an extra pass (0.221 ms p99). The ECS long-block test process peaked at 43.3 MiB RSS and 31.3 MiB footprint. The 100k accessible five-cycle replay peaked at 198.3 MiB RSS and released tracked allocations after every close. Larger paragraphs, mixed scripts and multiple large rows can still exceed the cache.

For idle work, 10k distinct paragraphs took 1,252 frames to reach zero requested deadlines, with 196 ms total frame work in each reader using a simulated clock. Run `SYNA_PROFILE_PACED=1 cargo test --release --locked -p markdown-window-ecs phase35_resize_idle -- --ignored --nocapture` to sleep until requested deadlines. On macOS, sample the test process with `proc_pid_rusage(RUSAGE_INFO_V6)` at the begin and end markers. Subtract the readings for `ri_energy_nj` and `ri_interrupt_wkups`.

| Paced ECS trace | Elapsed | Interrupt wakeups | Process energy | Average | Worst frame |
|---|---:|---:|---:|---:|---:|
| 8 rows every 9 ms | 13.54 s | 1,251 | 184 mJ | 13.6 mW | 2.37 ms |
| 32 rows every 36 ms | 12.48 s | 314 | 197 mJ | 15.8 mW | 9.76 ms |

Keep the eight-row policy. The larger batch missed the frame budget and showed no energy saving in this single comparison. These headless process counters exclude native presentation, display power and other processes.

## 35.4 — Global changes and resource lifetime

Run `just profile-global` serially in release mode on the baseline host. Keep other builds stopped while timing. The 8.33 ms column counts CPU deadline misses. These traces include no display timing.

### Global updates

The [frame replay](../../../examples/counter-window/benches/frame/main.rs) includes CPU rasterization on changed frames and checks alternating states against fresh worlds. The 100k entities are mounted together. The virtual document in 35.3 mounts only a window of rows.

| 100k workload | p50 ms | p95 ms | p99 ms | Over 8.33 ms |
|---|---:|---:|---:|---:|
| Paint | 0.022 | 0.024 | 0.080 | 0/101 |
| Label | 0.028 | 0.029 | 0.111 | 0/101 |
| Inherited color | 19.74 | 20.20 | 21.31 | 101/101 |
| Reparent | 115.05 | 116.14 | 117.18 | 101/101 |
| Forced unchanged commit | 0.00029 | 0.00042 | 0.0042 | 0/101 |
| 32 pointer moves and paint | 1.87 | 2.02 | 4.27 | 0/101 |
| Resize | 189.49 | 199.33 | 212.34 | 101/101 |
| Initial extraction only | 130.99 | 135.41 | 137.90 | 100/100 |
| Extract 1% changed | 0.784 | 0.943 | 0.983 | 0/100 |
| Apply 17 colors and drain journal | 43.38 | 43.70 | 45.48 | 100/100 |

- At 10k, reparenting missed 23/101 deadlines (9.06 ms p99), resize 101/101 (13.60 ms) and initial extraction 100/100 (9.85 ms). These results supersede the earlier 10k pass for frame replay.
- The standalone hierarchy benchmark rebuilt sequential and shuffled 100k traversals in 0.59 and 1.72 ms at median. The frame replay spent 4.8 µs on the reparent edit, 68.2 ms extracting and 46.0 ms publishing hit geometry at median. Resize added 74.9 ms of layout. Both visited all 100k entries in extraction and input, allocated over 33k times and sent just 556 bytes. See the [follow-up replay](#incremental-publication).
- [Extraction](../../../crates/syna-extract/benches/extract.rs) uses a fresh extractor for each initial sample on the same laid-out world. Initial output was 14,680,112 bytes. One edit visited one entity and sent 496 bytes (1.13 µs p99).
- [Theme propagation](../../../crates/syna-theme/benches/tokens.rs) for one paint token took 2.52 ms p99, or 0.34 ms with 90% of groups overriding it. Applying the full palette produced 1.7 million changes. The separate inherited-color frame visited 100,001 layout pass entries. Investigate invalidating only consumers of changed values.

### Recovery and image lifetime

Run the [recovery test](../../../crates/syna-render/tests/replay.rs) under `/usr/bin/time -l TEST_BINARY phase35_staged_recovery --ignored --nocapture` after `cargo test --release --locked -p syna-render --test replay --no-run`. Each fresh worker rejects a missing base. Start timing at snapshot construction and stop at the applied credit. Check the published scene separately. All 100 measured transfers used two chunks for 2,240,048 bytes, stayed within the 2 MiB queue and returned all credits.

| Isolated trace | p50 ms | p95 ms | p99 ms | Over 8.33 ms |
|---|---:|---:|---:|---:|
| Snapshot alone | 0.117 | 0.206 | 0.326 | 0/100 |
| Snapshot through application | 4.11 | 4.45 | 4.59 | 0/100 |
| Worker shutdown | 0.215 | 0.335 | 0.433 | 0/100 |

Process peak RSS was 22.34 MiB and footprint 20.92 MiB, with 6.94 billion instructions and 1.83 billion cycles across the run. A second serial run took 6.47 ms p99 through application. A run overlapping compilation missed 56 deadlines. These wall times include scheduling and polling. They exclude rendering.

Run `cargo test --release --locked -p syna-wgpu --lib` and repeat with `-- --ignored --nocapture` on Metal. [Weak references](../../../crates/syna-wgpu/src/lib.rs) show that a CPU raster retains no source image after scene replacement. Across 32 shared 256 × 256 RGBA revisions, incremental GPU pixels matched fresh draws. Syna held one upload identity and retired the previous epoch. Vello retained up to 16 revisions under atlas pressure, two after scene drop and zero after renderer drop. These counts track strong references to source data. The GPU test process peaked at 42.13 MiB RSS and 251.59 MiB footprint. Neither measures dedicated GPU bytes.

### Localization and shipping size

The [localized replay](../../../examples/markdown-window-ecs/src/reader/profile.rs) measures one initial Fluent parse per catalog in a fresh process, in table order. Only English includes first-use setup. The small editor alternates two and three words with status labels enabled. Each language had 100 edits and 100 forced idle frames without AccessKit. No idle transaction or deadline miss occurred.

| Locale | Catalog µs | Typing p50 / p95 / p99 µs | Idle p99 µs |
|---|---:|---:|---:|
| English | 224 | 46.7 / 50.8 / 55.7 | 5.3 |
| Spanish | 22.8 | 47.4 / 48.7 / 51.5 | 7.0 |
| Tamil | 18.0 | 57.1 / 60.3 / 84.8 | 5.5 |
| Arabic | 17.0 | 52.7 / 54.2 / 58.0 | 5.3 |
| Hebrew | 12.6 | 45.2 / 46.0 / 51.8 | 5.3 |

On the sample document with AccessKit, the first cycle took 0.275–0.629 ms per switch. Cached switches took 0.242 / 0.267 / 0.360 ms at p50 / p95 / p99 with both labels and 0.171 / 0.201 / 0.244 ms after removing the labels. Both retain paragraph locale bindings. Neither replay includes rasterization. The small editor switched in 0.147 ms p99 without AccessKit.

Run `just profile-packages` on macOS and the [smoke commands](#release-baseline) on the original binaries. Each window presented successfully. The monitor reported 60 Hz. In a single repeat without competing builds, the generated reader reported first presentation after 162 ms, ECS after 183 ms and chat after 172 ms on their internal clocks. The table uses this isolated repeat.

| Package | Executable MiB | Stripped MiB | Peak RSS MiB | Peak footprint MiB |
|---|---:|---:|---:|---:|
| counter | 5.91 | 5.45 | 2.19 | 1.16 |
| counter-window | 18.16 | 15.85 | 120.05 | 342.97 |
| list-window | 19.23 | 16.64 | 122.73 | 364.92 |
| markdown-window-ecs | 22.44 | 19.59 | 121.00 | 372.70 |
| markdown-window-syna | 23.37 | 20.30 | 121.42 | 372.66 |

Both budgeted windows passed 128 MiB RSS. Stripped counter and generated reader exceed their limits by 5.85 and 5.30 MiB. Matching embedded bytes found 1.02 and 3.63 MiB of font files respectively. Each stripped reader contains one copy of each runtime Fluent file (6,130 bytes total), excluding the source template. This excludes the cost of lookup keys and formatting code. Evaluate linker settings and shared graphics and text dependencies before changing font coverage.

## Incremental publication

### 35.4.1 — Extraction and hit geometry

Repeated the same CPU replays after [ADR 0073](../adr/0073-incremental-publication.md). Each frame workload has 101 samples. Visits count extraction and input separately.

| Workload | Previous p99 ms | New p99 ms | New misses | Visits |
|---|---:|---:|---:|---:|
| Reparent 10k | 9.06 | 0.15 | 0 | 3 / 3 |
| Reparent 100k | 117.18 | 1.05 | 0 | 3 / 3 |
| Pointer burst 100k | 4.27 | 1.97 | 0 | 1 / 0 |
| Resize 10k | 13.60 | 8.62 | 2 | 2 / 10k |
| Resize 100k | 212.34 | 139.90 | 101 | 2 / 100k |

The local move still compares preorder across the tree. Moves across many siblings can change many positions. The resize fixture paints only two entities. At 100k, layout and input still cost 75.10 and 56.12 ms at median. Initial extraction of 100k painted entities took 120.02 ms p99 with all 100 samples over budget. Updating 1% took 0.95 ms p99.

**Check** Compare moved and removed visuals against fresh scenes, verify hit order across overlay changes and rebuild after missed geometry revisions. Keep dense resize open.

## Windows host

### 35.5 — Display preflight and host baselines

[ADR 0072](../adr/0072-windows-baselines.md) allows any verified path to proceed to 35.6. Keep platform fixes in shared adapters.

- **macOS Metal**. Verified with `just display-modes`. LG ULTRAGEAR+ initially ran at 3840×2160 30 Hz with 1920×1080 logical resolution. Switching to native 1920×1080 enabled 120 Hz over HDMI. The internal panel stayed at 60 Hz.
- **Linux Vulkan**. See the [Linux launch checks](../../linux.md). Use the same PC, GPU, monitor and resolution as Windows. Verify native rendering, input and resize. Record driver, compositor, Wayland or X11 session, active output rate and scaling.
- **Windows DX12 and Vulkan**. Complete the native checks below independently of the first display run.

1. Build and test the workspace on Windows. Check the shipping feature sets for counter, chat, ECS Markdown and generated Markdown. Audit platform-specific dependencies and replace macOS-only measurement commands with Windows equivalents for this run.
2. Run native smoke tests. Check first presentation, per-monitor scaling, resize, minimize and restore, close, Ctrl shortcuts, clipboard, IME and AccessKit through Windows UI Automation. Compare both readers against the same headless captures.
3. Record the actual adapter, backend, driver, OS build, CPU, display mode, scale, presentation mode and power settings. The current Vello context reads wgpu’s backend filter. In separate PowerShell sessions use `$env:WGPU_BACKEND = "dx12"` and `$env:WGPU_BACKEND = "vulkan"`. Confirm the selected backend before labeling a result. Record unavailable combinations explicitly.
4. Repeat CPU traces once per Windows host configuration. Run the same GPU workloads on each available backend with matching GPU, build, window dimensions and content. Include cold and warm startup, scrolling, animation, resize, image replacement, recovery and memory after close. Keep Windows memory counters distinct from macOS RSS and footprint.

**Check** Native applications must render and accept input on Windows. Record backend-specific correctness and timing results separately from the macOS Metal reference. A cross-build alone leaves Windows verification open.

### 35.6 — Displayed frame pacing

Confirm the active display mode on the chosen host is nominally 120 Hz. Record its exact rate. Report a 140 Hz run separately against its 7.14 ms interval. Repeat the phase 25 producer-stall workload and phase 35.3 resize traces per supported backend. Record variable refresh settings and collect actual displayed intervals, missed refreshes, input-to-display latency and power. Separate CPU work, GPU completion, present requests and displayed frames.

**Check** Report p50, p95, p99 and misses per backend for sustained motion. Record the first animation separately as a startup diagnostic under [ADR 0072](../adr/0072-windows-baselines.md#startup-and-sustained-pacing). Identify the timing source and any unmeasured stages. Keep the display check open if only submission or GPU completion timestamps are available.

#### Metal presentation

Apple M3, macOS, LG ULTRAGEAR+ at 1920×1080 120 Hz, 1× scale. Run `cargo run --release --locked -p markdown-window-ecs --example display-stall`. The [probe](../../../examples/common/metal_pacing.rs) verifies the window's monitor and 1000×760 drawable size. It uses Metal’s `MTLDrawable.presentedTime` callbacks on a dedicated layer. Set `SYNA_TRACE_PRESENT=1` for raw timestamps and request timings.

The [shared workload](../../../examples/markdown-common/checks/stall.rs) blocks the Markdown producer for 320 ms six times per run. Sort positive presentation timestamps and compare consecutive frames within the same animation epoch. Round each interval to the nearest refresh count and count extra periods as misses. The original runs below included startup in the zero timestamp count. Gaps between animations are excluded.

| Run | Display intervals | p50 ms | p95 ms | p99 ms | Missed refreshes | Zero timestamps / acquired | Worker p99 ms |
|---|---:|---:|---:|---:|---:|---:|---:|
| 1 | 159 | 8.333 | 8.334 | 16.667 | 9 | 2 / 167 | 14.64 |
| 2 | 164 | 8.333 | 8.334 | 16.667 | 7 | 1 / 171 | 17.23 |
| 3 | 163 | 8.333 | 8.334 | 16.667 | 7 | 1 / 170 | 11.57 |

#### Startup and scheduling investigation

Two initial traces showed 10 and 11 occluded draws. The probe now retries the initial frame until a positive display timestamp arrives, with a five-second timeout. It excludes startup redraws from all animation counts. No production delay was added.

Use `SYNA_TRACE_PRESENT=1` for these records. Durations are nanoseconds except for Metal display times in seconds. Group by scene epoch and retain draw order.

- `worker` records epoch, timer flag, sample time since worker creation, deadline lateness, scene preparation and render callback duration.
- `present` records epoch, width, height, acquisition including blit encoding, and request time. `skipped` identifies occlusion or timeout. `wait` measures the blocking device poll.
- `display` records epoch and Metal presentation time. Callback order can differ from presentation order.

Five untraced launches per variant, six animations each. All runs used the same display and release workload.

| Experiment | Measured intervals | Missed refreshes |
|---|---:|---:|
| Original scheduling after visibility check | 873 | 25 |
| Wait for previous submission | 864 | 27 |
| Split the worker timeout into two sleeps | 861 | 42 |
| Original scheduling repeated | 875 | 18 |
| Wait 320 ms before the first animation | 888 | 7 |

Kept the original scheduler and GPU completion policy. Both alternatives failed to improve the observed totals. The split timeout included one run with 23 misses. In one traced 40.27 ms draw, acquisition and blit encoding took just 0.04 ms. Other traces showed stalls in both acquisition and GPU wait.

In the repeat, first motions missed 14 refreshes across 140 intervals. Later motions missed four across 735. Set `SYNA_SETTLE_WINDOW=1` to isolate startup timing. With the additional delay, first motions missed one across 147 intervals and later motions missed six across 741. This implicates startup activity without identifying its exact cause. See [native resize and scroll](#native-resize-and-scroll) for the next measurements. Variable refresh configuration remains unverified.

#### Window opening and activation

The [Metal probe](../../../examples/common/metal_pacing.rs) now follows the host’s hidden-window sequence. It requests visibility after the initial GPU draw, then starts motion after a positive Metal presentation callback. It still retries startup draws on a timer, so startup timings describe the probe. Append the switches below after `--` in the Cargo command. Earlier results used `--early-show`.

Each comparison alternated configurations for five launches each on the same external 120 Hz display. Counts are missed refreshes across the five first animations and the 25 later animations. Each row has its own regular control. The bundle experiment ran a copy of the binary directly inside a minimal local .app with an Info.plist.

| Variant | First misses | Control first | Later misses | Control later |
|---|---:|---:|---:|---:|
| `--early-show` | 16 | 20 | 26 | 14 |
| `--no-open-animation` | 17 | 20 | 40 | 14 |
| `--accessory` | 6 | 22 | 15 | 14 |
| App bundle | 22 | 19 | 5 | 8 |
| `--settle-app` (320 ms before window creation) | 17 | 18 | 6 | 5 |

With `SYNA_TRACE_PRESENT=1`, the `startup` records give event names and nanoseconds since probe initialization. One regular launch took 88 ms from the show request to focus, 121 ms to the unoccluded event and 157 ms to the first positive Metal callback. The accessory launch took 33, 56 and 77 ms respectively. These are CPU event arrival times. Use Metal timestamps for frame intervals.

The largest first-motion difference tracked activation policy. Accessory mode changes Dock presence and application behavior, so keep it diagnostic. Opening effects, packaging and waiting before window creation did not reliably resolve misses. The earlier post-presentation delay was a separate experiment. Keep regular activation and immediate motion. The observed startup stutter is accepted. No further startup profiling is planned.

#### Native resize and scroll

The [interaction replay](../../../examples/markdown-common/checks/interaction.rs) uses the ECS reader, Syna host events, a render worker and the Metal probe on the external LG display. Run `cargo run --release --locked -p markdown-window-ecs --example display-stall -- --workload rows`. Substitute `paragraph`, `rows-fixed`, `paragraph-fixed` or `scroll`. Add `--wait-present` to wait for each drawable callback or `--cycles 100` for 10,000 measured events.

After startup and ten warmups, the producer targets 120 events per second. It waits for the render callback before offering another frame. Slow frames can delay subsequent events. The resize fixtures replay the phase 35.3 widths, verify actual native dimensions, check the leading row on 100k paragraphs and check scroll offset after each 64 KiB round trip. Fixed controls change only the reader viewport inside a constant drawable. These are programmatic requests outside the native mouse-drag loop.

Measure from immediately before the size request or synthetic scroll dispatch using `CACurrentMediaTime` to a positive Metal presentation timestamp for the same scene epoch. Exclude missing presentations from latency percentiles and count them separately. Draw totals below are worker draw times including surface configuration and the completion wait. They include CPU work.

| Workload | Presented | UI p99 ms | Draw p99 ms | Event to presentation p50 / p95 / p99 ms | Display interval p50 / p95 / p99 ms |
|---|---:|---:|---:|---|---|
| 100k rows, native | 1/100 | 0.80 | 4.45 | insufficient samples | unavailable |
| Long paragraph, native | 1/100 | 2.55 | 32.97 | insufficient samples | unavailable |
| 100k rows, native with callback wait | 100/100 | 0.72 | 5.35 | 16.08 / 24.38 / 24.42 | 16.67 / 25.00 / 25.00 |
| Long paragraph, native with callback wait | 100/100 | 5.54 | 56.33 | 49.48 / 66.09 / 74.49 | 50.00 / 66.67 / 83.33 |
| 100k rows, fixed | 100/100 | 1.67 | 10.52 | 20.60 / 37.56 / 37.63 | 8.33 / 8.33 / 25.00 |
| Long paragraph, fixed | 100/100 | 2.94 | 45.63 | 52.81 / 62.81 / 65.99 | 41.67 / 50.00 / 66.67 |
| Scroll 12 px per event | 10,000/10,000 | 1.21 | 13.06 | 30.24 / 38.75 / 39.20 | 8.33 / 8.33 / 8.33 |

**Findings.** Both fixed controls presented every requested scene. Verify interactive edge dragging in the real host before generalizing the programmatic resize result. A callback wait restores presentation at a substantial latency cost. The long paragraph remains slow on a stable surface. Investigate clipping text runs before Vello encoding. Extraction currently gives every run the entire paragraph’s bounds.

Scroll missed 110 refreshes between 9,999 displayed intervals. On-time cadence can coexist with several frames of latency. These samples exclude physical input, OS delivery, delays before dispatch and panel response. Record hardware input-to-photon timing separately.

**Power estimate.** The M3 Mac was on AC at 100% charge. The unprivileged probe read `PowerTelemetryData` from `ioreg -r -c AppleSmartBattery`. Over one approximately 60-second counter interval within the 10,000-event scroll run, `AccumulatedSystemLoad` increased by 800,914 across 58 additional `SystemLoadAccumulatorCount` samples. Assuming milliwatts, this gives an estimated 13.81 W for the Mac. At both boundaries battery power was zero and instantaneous system load agreed with input voltage times current to rounding. These are undocumented counters. The estimate includes other processes and excludes the external monitor and adapter losses. No isolated idle comparison or privileged `powermetrics` sample was available.

#### Wrapped text culling

[Text layout](../../../crates/syna-text/src/lib.rs) retains each run’s outline union in paragraph coordinates using the existing glyph bounds cache. [Extraction](../../../crates/syna-extract/src/lib.rs) pads the union by one logical pixel, intersects it with the original paragraph box and rebases glyphs to the new origin. Both renderers skip fully clipped runs before glyph encoding. Single-line labels and runs without outline information retain the previous box. All runs keep their visual IDs for scrolling and recovery.

Repeated the 64 KiB ECS replay on the M3 with the LG display at 1080p 120 Hz, 100 measured widths per case. Times in milliseconds.

| Workload | Draw p99 before → after | Display p50 before → after | New display p95 / p99 | Presented |
|---|---:|---:|---:|---:|
| Fixed window | 45.63 → 7.84 | 41.67 → 8.33 | 8.33 / 25.00 | 100/100 |
| Native with callback wait | 56.33 → 3.04 | 50.00 → 16.67 | 16.67 / 16.67 | 100/100 |
| Rapid native resize | 32.97 → 2.88 | unavailable | unavailable | 1/100 |

The fixed-window run missed two refreshes. The callback wait still limits cadence. Faster drawing alone did not restore intermediate native presentations. The CPU reference compares mixed Hebrew, Arabic and accented Latin against original paragraph coordinates at 1×, 1.5× and 2×, allowing one channel value of rasterization rounding.

#### Drawable size and queue depth

The Metal backend now requests one frame of latency on macOS, down from two. Other hosts retain the Vello default. In two pairs of 500-event scroll runs, reversing order for the second pair, median dispatch-to-presentation latency fell from 37.73 to 29.78 ms and from 29.65 to 21.48 ms. All events presented. Misses changed from five to two and seven to six. A 1,000-event verification measured 21.62 / 22.39 / 22.63 ms p50 / p95 / p99, with three missed refreshes. The subsequent stall replay missed four refreshes across 145 intervals after the first motion.

The shorter queue alone presented 2/100 rapid native width changes. An experimental Metal transaction with an explicit worker flush presented 1/100. Neither resolves continuous resizing. The probe now offers `--stable-surface` with `--workload rows` or `--workload paragraph`. The native window changes size, the reader receives each actual viewport, and a top-left anchored drawable keeps the trace’s known maximum extent. No callback wait is enabled.

| Stable drawable, shorter queue | Presented | Display p99 ms | Misses | Request to presentation p50 / p95 / p99 ms |
|---|---:|---:|---:|---|
| 100k rows | 100/100 | 8.33 | 0 | 21.90 / 22.57 / 22.65 |
| 64 KiB paragraph | 100/100 | 8.33 | 0 | 19.02 / 19.27 / 19.41 |

These timings verify presentation callbacks. They do not establish native edge-drag behavior or pixel alignment through scale changes. Keep the stable drawable experimental until the host handles unknown maximum sizes, memory limits, growth and reclamation. Check clipping, contents gravity, damage after expanding, and hit testing at multiple scales.

#### Bounded window allocation

[ADR 0074](../adr/0074-window-allocation.md) enables bounded growth in the shared winit host. The replay now uses the same allocation policy by default. Run `cargo run --release --locked -p markdown-window-ecs --example display-stall -- --workload growth --cycles 5` and substitute `rows` or `paragraph`. The external LG display ran at 1920×1080, 120 Hz. Each run excludes ten warmup requests and the final idle redraw.

| Workload | Presented | Missed refreshes | Display p99 ms | Request to presentation p50 / p95 / p99 ms |
|---|---:|---:|---:|---|
| 100k rows | 500/500 | 3 | 8.33 | 29.33 / 30.65 / 30.83 |
| 64 KiB paragraph | 500/500 | 1 | 8.33 | 22.31 / 22.59 / 22.76 |
| 100k rows growing beyond initial width | 496/500 | 7 | 8.33 | 29.35 / 30.45 / 30.58 |

The growth trace started at 396×720, allocated widths 512, 640 and 768, then reclaimed to 400×720. The last shrink removes 264,960 pixels per texture, about 5.05 MiB across five RGBA buffers. A separate 100-event growth run presented 98 frames with two missed refreshes. Allocation boundaries remain visible in the timing data.

Rows and growth compare the visible crop with the exact-size redraw after a 320 ms pause. A diagnostic rows run differed by one channel level at (332, 214). The check allows one level of rounding. Both 500-event comparisons matched exactly. A separate GPU image test requires byte equality at 1×, 1.5× and 2× after shrink and expansion. Readback checks the retained texture. Live edge dragging, compositor alignment across displays and actual memory footprint during growth remain open.

On the 2× internal panel, the stock Markdown smoke test resized from 2000×1520 to 1040×1200 and immediately released the oversized backing. A temporary reduced-motion smoke variant requested 900×720 logical pixels and waited for the idle presentation. With `SYNA_TRACE_PRESENT=1`, epoch 3 first presented at 2000×1520 and then at 1800×1440 with no intervening input or new scene. Worker timestamps were 160 and 401 ms from launch. The original smoke fixture was restored and rebuilt.

#### Growth boundaries

Run `cargo run --release --locked -p markdown-window-ecs --example display-stall -- --workload wide`. Ten warmup widths stay below the initial 396 pixels. Measured requests grow from 400 to 1500 pixels and return to 422 at a constant height of 720. The probe prints the epoch of each allocation change and, for up to 500 events, each missing presentation.

On the M3 with the external LG at 120 Hz, the first baseline lost ten frames. Each missing epoch immediately preceded a backing change by one or two frames. Configuration p99 was 0.249 ms. Trying four 128-pixel steps produced a 1920-pixel backing and forced a shrink during the return drag. Three steps reached the same peak backing as the original policy in fewer allocations. The memory ceiling and idle timer remain unchanged.

| Paired 100-event runs in execution order | Reconfigurations during motion | Presented | Missed refreshes |
|---|---:|---:|---:|
| Three steps | 3 | 98 | 3 |
| One step | 9 | 84 | 17 |
| One step | 9 | 92 | 10 |
| Three steps | 3 | 98 | 2 |

With `--cycles 5`, the original growth workload presented 500/500 with four missed refreshes. Its only expansion happened during warmup. The wide workload presented 496/500 with seven missed refreshes. Epochs 29–30 and 47–48 were missing before expansions at 31 and 49. Subsequent cycles reused the backing. Both final crops matched the exact redraw byte for byte. These synthetic traces still leave live drag behavior open.

#### Adaptive growth

On the same M3 and 120 Hz external display, a temporary probe waited for the preceding drawable callback only when growing. Both 100-request runs presented every measured request. The worker waited 5.09–21.57 ms per expansion and missed five and four refreshes. The host keeps asynchronous presentation.

[ADR 0074](../adr/0074-window-allocation.md) now reserves space according to recent physical resize speed. In two pairs of 100-request wide runs, the fixed policy presented 95 and 97 requests with seven and five missed refreshes. The adaptive trial presented 100 in each with one and two missed refreshes. It allocated 1536×720 at epoch 14 and kept it until settling to 422×720. This commits more storage earlier in the drag. A cold start without recent movement can still require a second growth. Tests cover both starts, expiry, independent axes and reversal.

The probe now reports the ten warmup requests separately. The wide trace first expands at the first measured request, so losses just before that expansion fall in warmup. These losses are part of resize behavior. A subsequent 500-request run presented 7/10 warmup requests and 500/500 measured requests, with 18 missed refreshes. The original growth workload presented 10/10 and 500/500 with two misses. Both final readbacks matched the exact-size redraw. Presentation counts alone cannot establish sustained 120 Hz.

Final comparison using `--workload wide --cycles 5` in execution order. The fixed control predates separate warmup reporting. Every visible crop matched the exact redraw.

| Policy | Warmup | Presented | Missed refreshes | Request to presentation p99 ms |
|---|---:|---:|---:|---:|
| Fixed | — | 496/500 | 7 | 30.28 |
| Adaptive | 9/10 | 500/500 | 11 | 31.11 |
| Adaptive | 7/10 | 500/500 | 2 | 30.30 |
| Fixed | — | 496/500 | 5 | 30.64 |

Fewer reallocations consistently preserved more measured requests. Refresh misses and latency showed no consistent improvement. Keep real edge dragging and cross-display checks open.

## Shipping profiles

Measure the [ADR 0068](../adr/0068-resource-budgets.md) budgets on macOS with `just profile-packages`, `just profile-packages compact` and `just profile-packages tiny`. The recipes build each package separately, check the desktop dependency graphs and measure copies made with `strip -x`. Compare the stripped copies in `target/phase354/` for release and the corresponding profile subdirectories for the other builds. The original Cargo executables retain symbols.

For a faster check of just the two budgeted applications, use the following commands. Substitute `compact` or `release` for `tiny` to compare profiles.

```sh
cargo build --locked --profile tiny -p counter-window --no-default-features
cargo build --locked --profile tiny -p markdown-window-syna --no-default-features --features desktop,generated
```

The [workspace profiles](../../../Cargo.toml) leave ordinary release builds unchanged. All three opt-in profiles enable cross-crate fat LTO and one codegen unit. Compact uses `opt-level = "s"`. Tiny uses `"z"`. [Hybrid](#hybrid-shipping-profile) restores speed optimization on selected dependencies. All preserve panic unwinding, the CLI replays, embedded fonts, Parley dictionaries and the existing shipping feature sets. Full LTO adds substantial link time.

On the M3 with rustc 1.100.0, the original stripped release measured 15.88 MiB for the counter and 20.37 MiB for the generated reader. The counter linked Hack Regular and DejaVu Sans twice across two implementations. A shared font initializer reduced the ordinary counter to 14.86 MiB. Byte searches confirmed one copy of each. LTO already merged these bytes, so the two savings overlap.

| Build | Counter MiB | Generated reader MiB |
|---|---:|---:|
| Original release | 15.88 | 20.37 |
| Release with shared font initializer | 14.86 | 20.37 |
| Release with only fat LTO, trial on original code | 12.40 | 17.35 |
| Compact | 10.46 | 14.59 |
| Compact with panic abort, trial only | 9.51 | 13.33 |
| Tiny | 8.98 | 12.71 |
| Budget | 10.00 | 15.00 |

The fat LTO control used the original release optimization level and codegen defaults. Aborting on panic changes failure handling and was unnecessary for the size targets. The two budgeted applications were built directly for both opt-in profiles. The full five-package recipe was run with release.

The counter CPU input trace and reader captures at 1× and 1.5× matched across release, compact and tiny. All five locale captures matched after collecting both randomized Hebrew variants. Both opt-in profiles passed the counter `--offscreen` and reader `--gpu-replay` checks. The [hybrid comparison](#hybrid-shipping-profile) includes subsequent native checks for all three profiles.

The generated reader's `--replay` at 1000×760 includes CPU rasterization. Two sequential passes with reversed profile order gave the following scroll results in milliseconds. The second pass also included the fat LTO control, which measured 1.68 ms p50 and 2.27 ms p99.

| Profile | Run 1 p50 / p95 / p99 | Run 2 p50 / p95 / p99 |
|---|---|---|
| Release | 1.70 / 2.97 / 3.61 | 1.85 / 2.69 / 3.04 |
| Compact | 3.21 / 4.40 / 5.38 | 3.48 / 6.37 / 7.04 |
| Tiny | 5.75 / 8.48 / 9.24 | 4.35 / 10.41 / 45.50 |

Tiny clears both size budgets but misses the 8.33 ms CPU deadline at p95 in both runs. Keep it opt-in. Measure native presentation before choosing a shipping default. A future trial could restore speed optimization selectively for text and rasterization. Preserve the [complex-script dictionaries](../adr/0012-shaped-text.md) and font coverage.

## Hybrid shipping profile

On the M3, macOS `sample` at 1 ms put 1,401 of 2,164 tiny replay samples under `cpu_frame_scaled`, including 622 under glyph rendering and 278 under pixmap initialization. Release had 326 of 576 samples under the same entry point, including 212 and 3 respectively. These profiles cover the whole replay, including motion, reflow and PNG encoding. Inlining affects attribution. Use the separate scroll timings below to compare frame costs.

The first trial restored `opt-level = 3` for `vello_common` and `vello_cpu`. The resulting profile still showed time in UI updates, property lookups, extraction and glyph outlines. The [hybrid profile](../../../Cargo.toml) additionally optimizes `syna-world`, `syna-core`, `syna-extract`, `syna-declarative` and `ttf-parser`. Other settings inherit from tiny. Release remains unchanged.

Use the [two shipping builds](#shipping-profiles) with `--profile hybrid`, or run `just profile-packages hybrid` for all packages on macOS. Run `target/hybrid/markdown-window-syna --replay` to compare CPU work. Each trial used the generated reader with desktop support, 120 measured scrolls after one warmup, three runs and a rotating profile order without concurrent compilation. Times are medians of the per-run percentiles in milliseconds. UI includes scene application. Raster includes pixel buffer allocation. Percentiles do not add.

| Profile | Counter / reader stripped MiB | UI p50 | Raster p50 | 1000×760 scroll p50 / p95 / p99 | 480×600 at 1.5× scroll p50 / p95 / p99 |
|---|---:|---:|---:|---:|---:|
| Release | 14.86 / 20.37 | 0.16 | 1.25 | 1.40 / 1.55 / 1.64 | 0.93 / 1.00 / 1.12 |
| Tiny | 8.98 / 12.71 | 0.42 | 3.53 | 3.93 / 4.23 / 4.34 | 2.76 / 2.93 / 3.20 |
| Vello overrides only | 9.12 / 12.85 | 0.42 | 2.09 | 2.51 / 2.72 / 2.90 | 1.64 / 1.79 / 2.08 |
| Hybrid | 9.26 / 13.10 | 0.26 | 2.08 | 2.31 / 2.54 / 2.64 | 1.54 / 1.68 / 1.80 |

All four variants met 8.33 ms on all 720 measured CPU scrolls each. The earlier tiny misses did not reproduce. The two renderer overrides produced most of the scroll improvement. The remaining five also reduced median UI time at the smaller width from 0.21 to 0.12 ms.

Hybrid matched release on the counter input trace, six reader captures and both sets of five localized images including randomized Hebrew gender. Offscreen Metal checks passed. In one 1000×760 `--gpu-replay` run, scroll p50 / p99 was 1.42 / 2.09 ms for release, 2.12 / 2.96 for tiny and 1.75 / 3.48 for hybrid. This measures the draw call through submission and retirement waits. It excludes display timestamps.

Native `--smoke` passed for both applications in each profile. Peak RSS in MiB for counter / reader was 119.12 / 119.97 for compact, 117.45 / 119.59 for tiny and 118.23 / 120.72 for hybrid. Hybrid peak macOS footprint was 341.89 / 375.99 MiB. The [128 MiB limit](../adr/0068-resource-budgets.md) applies to RSS.

For presentation timing, build the ECS probe with `cargo build --locked --profile hybrid -p markdown-window-ecs --example display-stall` and repeat with release. Run `target/hybrid/examples/display-stall --workload scroll --cycles 3` and its release counterpart on the external LG at 1920×1080 120 Hz. This probe uses the ECS reader. The size and CPU measurements above use the generated reader.

| Run order | Presented | Missed refreshes | Event to presentation p50 / p95 / p99 ms |
|---|---:|---:|---:|
| Release | 300/300 | 6 | 21.44 / 22.57 / 28.98 |
| Hybrid | 300/300 | 2 | 21.44 / 22.63 / 24.44 |
| Hybrid | 300/300 | 2 | 29.00 / 30.65 / 30.88 |
| Release | 300/300 | 1 | 21.44 / 21.91 / 21.97 |

Every warmup presented. All four median display intervals were 8.33 ms. The two pairs establish neither a consistent latency advantage nor uninterrupted 120 Hz. Use hybrid when both size and CPU performance matter. Keep release as the speed reference.
