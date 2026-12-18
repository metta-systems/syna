# Host implementation plan

**Phase 29 is next.** The sections below retain outstanding work from phases 1–28. The [acceptance review](plan/README.md#acceptance-review) records which checks passed and where to find the evidence. A missing check means the behavior still needs verification.

## Working agreement

- Before each phase, write focused steps in [plan/](plan/README.md). Agree on unresolved public APIs, crate boundaries and policies with the user and record decisions in [ADRs](adr/README.md).
- Keep UI mechanisms portable. Prefer `core` and `alloc` where sufficient. Keep platform services in host adapters. [Vesper integration](future-plan.md) remains deferred.
- Exercise the [Markdown viewer and editor](adr/0025-markdown-demo.md), counter and chat timeline. Follow the [validation procedure](plan/README.md#validation-across-phases).
- Target 120 Hz (8.33 ms per frame). Report UI, GPU completion and presentation separately. Record startup, memory and binary size before adding new dependencies.

## 20. Rich painting

**Partial verification.** The [painting fixture](../../examples/list-window/examples/painting.rs) changes the shadow and illustration, replaces the clip and removes both sets of layers together. The gradient, stroke and quote bar stay fixed until removal. A combined redraw can hide an error in one effect’s damage bounds.

**Check** change and remove each effect independently while keeping its neighbors fixed. At 1× and 1.5× compare incremental output with fresh extraction on CPU and full redraw on Metal. Use the [existing tolerances](plan/20-rich-painting.md#results) and check the old ink outside the new bounds.

## Native editing and accessibility

**Manual verification remains open.** Record the host, input method, assistive technology and observed result for each check.

- **[17](plan/17-accessible-list.md#voiceover-numbering) and [18](plan/18-overlays-and-commands.md#validation)** — Confirm VoiceOver announces the full list total after recycling and deletion. Check menu names, disabled state and focus on dismissal.
- **[19](plan/19-text-editing.md#validation-results), [21](plan/21-transforms-and-compositing.md#verification) and [23](plan/23-custom-components.md#verification)** — Exercise physical keyboard input, system clipboard round trips and native IME composition in chat and Markdown. Check candidate placement and spoken selection after scrolling the transformed editor. Existing tests use synthetic composition and in-memory clipboard data.
- **[27](plan/27-accessibility.md#verification)** — With VoiceOver enabled, read consecutive Markdown blocks, enter the sample table, traverse all three columns and multiple rows, then exit to the next paragraph. Verify spoken text and changing column indices. The [native selector test](../../crates/syna-a11y-accesskit/tests/native_table.rs) checks four rows and one focused cell’s ranges. It cannot establish spoken navigation.

## 28. Localization

**Implementation gaps**

- Route the [reader title](../../examples/markdown-window/src/main.rs), [accessible window name](../../examples/markdown-window/src/reader.rs), [chat menu](../../examples/list-window/src/chat/menu.rs) and [list position and selection announcements](../../crates/syna-a11y-accesskit/src/lib.rs) through the active catalog. Preserve command identity and user content.
- Pass language and paragraph direction to [text shaping](../../crates/syna-text/src/lib.rs) where supported. Keep document direction independent of interface mirroring. Evaluate color emoji separately from the [monochrome glyph check](plan/19-text-editing.md#emoji-fallback).

**Checks still open**

- Switch one of two mounted Markdown views during selection and composition. Confirm the other view’s content, focus and locale stay unchanged. While Arabic or Hebrew is active, verify accessible reading order, table traversal and visual caret motion. The [current test](../../examples/markdown-window/src/reader.rs) clicks links in every locale but moves the caret only after returning to English.
- Check Tamil grapheme navigation, an RTL sentence containing an LTR filename, and long translations at minimum width for clipping. Verify missing-glyph diagnostics separately from successful fallback.
- Complete a [Weblate](localization-research.md) round trip. Edit a source key, review stale translations and references, regenerate with [`just l10n`](../../crates/syna-l10n/README.md#maintain-one-catalog-domain) and compare the resulting FTL, MO and Rust tables. Have native speakers review translations and check spoken labels in each locale.

## 29. Resource optimization

Measure the current release build on one host. Use historical numbers to choose workloads, then collect a fresh baseline before optimizing. Record the trade-offs and repeat the same traces after each change.

| Priority workload | Evidence to reproduce |
| --- | --- |
| Typing with accessibility off and on | [Phase 27](plan/27-accessibility.md#timings) measured 100k-block p99 of 88.66 ms off and 97.50 ms on. The 100k test process peaked at 2.52 GB resident. Separate document, history and accessibility costs. |
| Structural edits and global changes | [Phase 23](plan/23-custom-components.md#profiling) measured 11.22 ms p99 for 10k-block delimiter edits. Repeat [100k reparenting and resize](plan/15-incremental-ui.md#results), [bulk extraction](plan/20-rich-painting.md#results) and [theme propagation](plan/24-styling-and-themes.md#verification). |
| Recovery and resource lifetime | Measure peak process memory and recovery latency during the [oversized staged transfer](plan/13-render-recovery.md#verification). Queue byte limits alone do not measure process memory. Measure cold catalog load, packaged size and locale switching, typing and idle costs with the [status bar](plan/28-localization.md#reproduce-the-host-check) enabled. |
| Frame pacing | [Phase 25](plan/25-declarative-animations.md#results) measured 10.56 ms p99 between offscreen completions during producer stalls. Repeat on a 120 Hz display and capture actual presentation intervals, missed deadlines and input-to-display latency. |

**Check** replay typing, scrolling, mode switches and repeated open/close cycles. Compare the counter, chat and large Markdown documents. Report p50/p95/p99, startup, allocation churn, peak memory, retained caches, memory after teardown, release binary size and remaining budget misses. Include per-entity costs and hardware counters where available. Keep CPU work, GPU completion and displayed frame rate distinct.
