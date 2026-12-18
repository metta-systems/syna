# Host implementation plan

**Phase 29 is next.** Start with a shared headless runner. Resource optimization follows live reload in phase 35. The sections below retain outstanding work from phases 1–28. The [acceptance review](plan/README.md#acceptance-review) records which checks passed and where to find the evidence. A missing check means the behavior still needs verification.

## Working agreement

- Before each phase, write focused steps in [plan/](plan/README.md). Agree on unresolved public APIs, crate boundaries and policies with the user and record decisions in [ADRs](adr/README.md).
- Keep UI mechanisms portable. Prefer `core` and `alloc` where sufficient. Keep platform services in host adapters. [Vesper integration](future-plan.md) remains deferred.
- Exercise the [Markdown viewer and editor](adr/0025-markdown-demo.md), counter and chat timeline. Follow the [validation procedure](plan/README.md#validation-across-phases).
- Target 120 Hz (8.33 ms per frame). Report UI, GPU completion and presentation separately. Record startup, memory and binary size before adding new dependencies.

## Native editing and accessibility

**Manual verification remains open.** Record the host, input method, assistive technology and observed result for each check.

- **[17](plan/17-accessible-list.md#voiceover-numbering) and [18](plan/18-overlays-and-commands.md#validation)** — Confirm VoiceOver announces the full list total after recycling and deletion. Check menu names, disabled state and focus on dismissal.
- **[19](plan/19-text-editing.md#validation-results), [21](plan/21-transforms-and-compositing.md#verification) and [23](plan/23-custom-components.md#verification)** — Exercise physical keyboard input, system clipboard round trips and native IME composition in chat and Markdown. Check candidate placement and spoken selection after scrolling the transformed editor. Existing tests use synthetic composition and in-memory clipboard data.
- **[27](plan/27-accessibility.md#verification)** — With VoiceOver enabled, read consecutive Markdown blocks, enter the sample table, traverse all three columns and multiple rows, then exit to the next paragraph. Verify spoken text and changing column indices. The [native selector test](../../crates/syna-a11y-accesskit/tests/native_table.rs) checks four rows and one focused cell’s ranges. It cannot establish spoken navigation.

## 28. Localization

**External verification remains open.** See the [host results](plan/28-localization.md#localization-follow-up) for automated coverage and the color emoji evaluation.

- Complete a live [Weblate](localization-research.md) round trip for a changed source key. Review references, import the translation, regenerate with [`just l10n`](../../crates/syna-l10n/README.md#maintain-one-catalog-domain) and compare FTL, MO and Rust output.
- Have native speakers review the translations. Check VoiceOver speech in each locale, including the reader title, empty table cells, chat menu and selected message position.

## Host sequence

This sequence tracks [TODO.md](../../TODO.md). Agree on public interfaces before implementation. Keep the existing native and translation checks above open throughout.

### 29. Shared headless runner

The [counter](../../examples/counter-window/src/main.rs), [chat](../../examples/list-window/src/replay.rs) and [reader](../../examples/markdown-window/src/replay.rs) each have replay paths. [Rune](https://github.com/anomalyco/rune) advertises scripted input, PNG output and tree dumps for every application. Use those capabilities as comparison criteria. Put reusable support in Syna and keep scenarios in examples.

**Check** drive two different apps without a window or GPU using the same clock, viewport, input and assertion tools. Capture pixels, focus, [world state](../../crates/syna-inspect/src/lib.rs) and the [semantic tree](../../crates/syna-a11y/src/lib.rs). Repeat a script with fixed inputs and report the first divergent action.

### 30. Keyboard navigation and accessibility

[Traversal and focus scopes](../../crates/syna-input/tests/routing.rs) exist. The reader routes Tab to links in view mode and chat handles menus separately. Audit which controls can be reached and operated consistently. Keep command policy with applications.

**Check** use only the keyboard to reach reader controls, open a link, edit text, operate a chat menu and return to the original focus. Test reverse traversal, visible focus, disabled controls, recycled rows and RTL. Assert focus and actions through the runner. Record native speech separately, including [Linux AT-SPI and Orca](future-plan.md#toolkit-and-accessibility-adapters).

### 31. Component authoring

Turn the [Markdown view](../../crates/syna-markdown-view/src/lib.rs) and [custom chat rows](../../examples/list-window/src/chat.rs) into a guide for mounting, updating and removing a component. Show placement, inherited styling, localization, commands, accessibility and cleanup. Keep Flutter compatibility in a [later independent adapter](adr/0039-flutter-adapter.md).

**Check** build a small second reusable component using public APIs alone. Mount it twice, edit one instance and unmount it. Verify the survivor’s state and focus, and check for stale subscriptions and actions. A PDF viewer is a candidate follow-up. Editing PDFs requires a separate scope decision.

### 32. Declarative composition and identity

Design a [Syna language](adr/0038-declarative-language.md) with KDL-like nodes and Slint-like bindings. Use [native expressions](adr/0041-native-expressions.md) for property bindings, translation calls and event handlers. Start with the [toolbar example](declarative-representations.md#syntax-experiment) and test that changing the enabled state never invokes the command. Prototype stable keys, typed properties, bindings, commands and child placement over [independent layouts](adr/0029-independent-layouts.md). Keep [existing animation declarations](adr/0032-declarative-motion.md) usable from the chosen frontend.

**Check** render the same screen imperatively and declaratively. Compare layout, pixels, semantics and command results. Insert, reorder and remove keyed children while preserving surviving drafts and focus. Report invalid properties at their source.

### 33. Styling and motion authoring

[Tokens, inheritance and overrides](adr/0031-styling-and-themes.md) exist. Evaluate a bounded CSS subset that maps to typed properties. Decide separately whether to accept precompiled Sass output or support SCSS directly. Compare declaring a transition with the existing Rust API before changing animation ergonomics.

**Check** show precedence, state changes, theme switching and reduced motion on one component. Color changes skip measurement, typography triggers reflow and unsupported selectors or units produce diagnostics.

### 34. Live reload

The [inspector](plan/26-developer-tools.md) observes running state. Add a development loop for the chosen UI descriptions, styles and catalogs. Separate data reload from rebuilding Rust behavior. Decide which edits require a restart and how to communicate state loss.

**Check** change a running screen during an edit. Preserve compatible keyed state, focus, selection and scroll position. Reject an invalid update without losing the last working UI. Repeated reloads must release removed bindings, commands and animation owners.

### 35. Resource optimization

[ADR 0040](adr/0040-optimization-order.md) places this work before optional adapters and ports. Agree on memory and packaged-size budgets for the minimal counter and full reader. Measure the current release build on one host. Use historical numbers to choose workloads, then collect a fresh baseline before optimizing. Record the trade-offs and repeat the same traces after each change.

| Priority workload | Evidence to reproduce |
| --- | --- |
| Typing with accessibility off and on | [Phase 27](plan/27-accessibility.md#timings) measured 100k-block p99 of 88.66 ms off and 97.50 ms on. The 100k test process peaked at 2.52 GB resident. Separate document, history and accessibility costs. |
| Structural edits and global changes | [Phase 23](plan/23-custom-components.md#profiling) measured 11.22 ms p99 for 10k-block delimiter edits. Repeat [100k reparenting and resize](plan/15-incremental-ui.md#results), [bulk extraction](plan/20-rich-painting.md#results) and [theme propagation](plan/24-styling-and-themes.md#verification). |
| Recovery and resource lifetime | Measure peak process memory and recovery latency during the [oversized staged transfer](plan/13-render-recovery.md#verification). Queue byte limits alone do not measure process memory. Measure cold catalog load, packaged size and locale switching, typing and idle costs with the [status bar](plan/28-localization.md#reproduce-the-host-check) enabled. |
| Frame pacing | [Phase 25](plan/25-declarative-animations.md#results) measured 10.56 ms p99 between offscreen completions during producer stalls. Repeat on a 120 Hz display and capture actual presentation intervals, missed deadlines and input-to-display latency. |

**Check** replay typing, scrolling, mode switches and repeated open/close cycles. Compare the counter, chat and large Markdown documents. Report p50/p95/p99, startup, allocation churn, long pauses during allocation and teardown, peak memory, retained caches, memory after teardown, release binary size and remaining budget misses. Include per-entity costs and hardware counters where available. Keep CPU work, GPU completion and displayed frame rate distinct.

## Follow-up options for review

These TODOs need separate scope decisions. They can reuse the host checks above. Completing every adapter or port would delay work on known frame and memory costs.

| Work | First proof |
| --- | --- |
| Slint, Glade and Qt | Pick one format and distinguish Qt Designer UI files from QML. Import a form with layout, labels and an action. Compare it with the phase 32 screen and list unsupported constructs. |
| Rust macros | Test Dioxus-style `rsx!` and identify which `view!` dialect is intended. Decide between accepting existing source and offering Syna syntax. Verify keyed lists, conditional children and event bindings. |
| Flutter and Riverpod | Build an [independent adapter](adr/0039-flutter-adapter.md) for Flutter-style constraints and widgets. Separately test scoped providers, overrides and disposal over [reactive state](../../crates/syna-reactive/src/lib.rs). |
| A2UI | Map an [A2UI](https://a2ui.org/) component catalog to approved components and actions. Exercise incremental updates and reject unknown types and unauthorized actions without executing supplied code. |
| Web and mobile | Compare [Rune’s platform claims](https://github.com/anomalyco/rune) with reproducible builds. Start with a WASM counter embedded in a web page. Check rendering, resize, keyboard input and browser accessibility. Track DOM integration, iOS and Android separately. Require a running example on each claimed target. |
| Vesper and Metta | Keep [platform integration](future-plan.md#vesper-surfaces-input-and-composition) unscheduled under [ADR 0011](adr/0011-host-ui.md). Verify Baldr’s role in surfaces, resize, rendering and input against the current checkout when work resumes. |

## Existing capabilities to preserve

The GUI checklist already has [GPU rendering](../../crates/syna-wgpu/src/lib.rs), [animation](plan/25-declarative-animations.md), [localization](plan/28-localization.md) and [portable accessibility with AccessKit](plan/27-accessibility.md). Keep these as regression checks. Native verification remains above. The 120 fps checkmark is premature given the measured misses. Low memory and small packages still need agreed budgets and repeatable measurements.
