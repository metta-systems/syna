# Host implementation plan

**[Phase 40 — WebAssembly and webpage embedding](plan/40-web.md) feasibility checks are complete.** The [40.1 counter replay](plan/40-web.md#401-results) passed in JavaScriptCore. The [40.2 canvas host](plan/40-web.md#402--browser-host) passed WebKit checks. [40.3 browser integration](plan/40-web.md#403-results) passed WebKit and Chromium checks. [40.4 application checks](plan/40-web.md#404-results) passed with a Markdown resize performance gap. The [40.5 comparison](plan/40-web.md#405-results) provides the baseline for [40.6 DOM rendering](plan/40-web.md#406--dom-rendering), which remains pending. **[Phase 41](plan/41-ui-importers.md) passed the toolbar and Markdown comparisons.** See the [repeat measurements](plan/41-ui-importers.md#release-measurements). [42.1 and 42.2](plan/42-rust-macros.md) passed the toolbar and keyed-row comparisons. [42.3](plan/42-rust-macros.md#423--screen-owned-rust-bindings) added screen-owned Rust bindings and callbacks. [42.4](plan/42-rust-macros.md#424--standalone-markdown-readers) added standalone Dioxus-style and Leptos-style Markdown readers. [42.5](plan/42-rust-macros.md#425--reader-comparison) compares rebuilds, size, memory, frame times and authoring. [Phase 43](plan/43-pdf.md) is in progress. [39](plan/39-a2ui.md#results-and-limits) added the A2UI bridge and search replay. Catalog coverage is partial. [38](plan/38-providers.md#results) added nested provider scopes, automatic disposal and selective consumer updates. [37.6](plan/37-native-layouts.md#376-results) added pinned headers, weighted carousels and paint-time placement. [37.5](plan/37-native-layouts.md#375-results) added sizing, subtree fitting and intrinsic queries. [37.4](plan/37-native-layouts.md#374-results) added Wrap, OverflowBar and observation of allocated size. All six Markdown configurations support the split pane. The [Flutter-style Markdown reader](plan/37-flutter-catalog.md#373--cross-adapter-checks-and-gap-report) passed the ECS comparison. Track [App Center fidelity and Linux checks](plan/37-flutter-catalog.md#372-results-and-limits). The [Slint importer](plan/36-slint-importer.md) passed the toolbar and Markdown comparisons. The current Metal resize behavior is accepted for v1. Keep the remaining [phase 35 checks](#35-resource-optimization), native verification and localization review open. See the [acceptance review](plan/README.md#acceptance-review) for earlier results and [phase 33 measurements](plan/33-styling-and-motion.md#verification) for styling.

## Working agreement

- Before each phase, write focused steps in [plan/](plan/README.md). Agree on unresolved public APIs, crate boundaries and policies with the user and record decisions in [ADRs](adr/README.md).
- Keep UI mechanisms portable. Prefer `core` and `alloc` where sufficient. Keep platform services in host adapters. [Vesper integration](future-plan.md) remains deferred.
- Exercise the [Markdown viewer and editor](adr/0025-markdown-demo.md), counter and chat timeline. Follow the [validation procedure](plan/README.md#validation-across-phases).
- Target 120 Hz (8.33 ms per frame). Report UI, GPU completion and presentation separately. Record startup, memory and binary size before adding new dependencies.

## Mermaid diagrams

Follow the [Pele port plan](plan/pele.md) and [ADR 0096](adr/0096-pele.md).
All six batches have initial SVG and native renderers covering 33 families.
The [shared Markdown view](plan/pele.md#markdown-integration) renders Mermaid
fences in reading mode, retains editable source and falls back to code on errors.

## Vector images

Pending under [ADR 0095](adr/0095-svg.md). Keep SVG image support opt-in.

1. Parse self-contained SVG into reusable vector paths, fills, strokes, gradients,
   transforms and clips. Specify limits and diagnostics for unsupported content.
2. Integrate with Image sizing, viewBox fitting and retained Syna paint primitives.
   Share geometry across instances and preserve it through zoom and DPI changes.
3. **Check** CPU and GPU output at fractional zoom against reference renders.
   Verify clipping, damage after edits, cache reuse, frame cost and binary size.
   Keep the small button icon raster cache independent of this work.

## Native editing and accessibility

**Manual verification remains open.** Record the host, input method, assistive technology and observed result for each check.

- **[17](plan/17-accessible-list.md#voiceover-numbering) and [18](plan/18-overlays-and-commands.md#validation)** — Confirm VoiceOver announces the full list total after recycling and deletion. Check menu names, disabled state and focus on dismissal.
- **[19](plan/19-text-editing.md#validation-results), [21](plan/21-transforms-and-compositing.md#verification) and [23](plan/23-custom-components.md#verification)** — Exercise physical keyboard input, system clipboard round trips and native IME composition in chat and Markdown. Check candidate placement and spoken selection after scrolling the transformed editor. Existing tests use synthetic composition and in-memory clipboard data.
- **[27](plan/27-accessibility.md#verification)** — With VoiceOver enabled, read consecutive Markdown blocks, enter the sample table, traverse all three columns and multiple rows, then exit to the next paragraph. Verify spoken text and changing column indices. The [native selector test](../../crates/syna-a11y-accesskit/tests/native_table.rs) checks four rows and one focused cell’s ranges. It cannot establish spoken navigation.
- **[30](plan/30-keyboard-navigation.md#native-checks-still-open)** — Check live VoiceOver switching and spoken focus. Verify [Linux AT-SPI and Orca](future-plan.md#toolkit-and-accessibility-adapters) separately.

## 28. Localization

**External verification remains open.** See the [host results](plan/28-localization.md#localization-follow-up) for automated coverage and the color emoji evaluation.

- Complete a live [Weblate](localization-research.md) round trip for a changed source key. Review references, import the translation, regenerate with [`just l10n`](../../crates/syna-l10n/README.md#maintain-one-catalog-domain) and compare FTL, MO and Rust output.
- Have native speakers review the translations. Check VoiceOver speech in each locale, including the reader title, empty table cells, chat menu and selected message position.

## Host sequence

This sequence tracks [TODO.md](../../TODO.md). Agree on public interfaces before implementation. Keep the existing native and translation checks above open throughout.

### 31. Component authoring

See the [component guide](../component-authoring.md) and [phase 31 checks and ownership audit](plan/31-component-authoring.md). The [phase 31.1 checks](plan/31.1-shared-editing.md) cover an application-defined animated avatar and shared editing primitives for the plain field and Markdown document. Keep [Flutter compatibility](adr/0039-flutter-adapter.md) independent. See [ADR 0093](adr/0093-pdf.md) for PDF viewing, annotations and editing.

### 32. Declarative composition and identity

See [phase 32 verification](plan/32-declarative-composition.md#evidence) and the [authoring guide](../declarative-ui.md). Runtime and generated descriptions use the same registry and keyed ECS mounting.

### 32.1. Markdown comparison

Run `just markdown-compare` for the [host comparison](plan/32.1-markdown-comparison.md#host-results). Both delivery modes match the ECS reference. Add one app per supported frontend under the [comparison contract](future-plan.md#markdown-adapter-comparison).

Address the [authoring gaps](plan/32.1-markdown-comparison.md#findings-for-the-next-application) in sequence. Review each phase’s results before starting the next. Keep native speech and physical input in the verification list above.

### 32.2. Unified declarative compilation and mounting

[Phase 32.2 verification](plan/32.2-unified-composition.md#implementation-and-verification) · Runtime and generated templates share component contracts, mounting and typed keyed access. Invalid edits preserve the working UI and development builds can show accessible diagnostics.

### 32.3. Reactive expressions and component outputs

[Phase 32.3 verification](plan/32.3-reactive-composition.md#verification) · Explicit flush and automatic updates cover scoped expressions, typed component outputs and keyed visible rows. Runtime and generated fixtures match fresh evaluation. Keep the measured cost of changed scopes in the phase 35 performance review.

### 32.4. Component capabilities and lifecycle

[Phase 32.4 verification](plan/32.4-component-capabilities.md#verification) · Imperative and declarative mounts share optional ECS services. Slot delivery precedes hit testing and presentation. Large-document width changes exceed the 120 Hz budget.

### 32.5. Portable hosting and winit integration

[Phase 32.5 verification](plan/32.5-portable-host.md#verification) · Typed window messaging, desktop-free replay, native presentation, resize, recovery and both inspector close paths passed on the small client.

### 32.6. Markdown migration and comparison

[Phase 32.6 verification](plan/32.6-markdown-migration.md#verification) · Both readers use the portable host. ECS, runtime and generated builds agree on the command trace, document state, pixels and semantic trees. Native speech and physical input remain in the manual checks above.

### 33.1. Named presentation states

[Phase 33.1](plan/33.1-named-states.md) · Named presentation states and directional transitions share typed rules across Rust, runtime markup and generated Rust. See [ADR 0066](adr/0066-named-states.md).

### 34. Live reload

[34.0 verification](plan/34-live-reload.md#results) · Development builds watch markup, styles and translation catalogs. [ADR 0067](adr/0067-development-reload.md) defines selective protection, keyed reparenting and patch events.

[34.0.1 verification](plan/34.0.1-shared-development.md#verification) · `just dev <package> [args]` runs either Markdown reader or chat with shared host reload and inspector support.

[34.1 verification](plan/34.1-live-assets.md#verification) · Chat and both readers exercise revisioned assets, invalid input recovery, reflow and GPU retirement.

[34.2 verification](plan/34.2-rust-patches.md#verification) · Scalar Rust patches and automatic checkpoint restarts verified on macOS. Windows and Linux remain unverified.

### 35. Resource optimization

[Release measurements](plan/35-resource-optimization.md) · [Accepted budgets](adr/0068-resource-budgets.md) · Large paragraph splits, accessible editor activation, global updates, display timing and shipping profile selection remain open. [Parser replacement](future-plan.md#incremental-markdown-parsing) is deferred.

[ADR 0040](adr/0040-optimization-order.md) places this work before optional adapters and ports. Compare each change with the accepted desktop counter and full reader budgets. Use historical numbers to choose workloads, then collect a fresh baseline before optimizing. Record the trade-offs and repeat the same traces after each change.

| Priority workload | Evidence to reproduce |
| --- | --- |
| Typing and memory | [35.1 lazy providers](plan/35-resource-optimization.md#lazy-providers) reduced the five-cycle stress peak to 290 MiB. At 100k, [35.2](plan/35-resource-optimization.md#structural-edits-and-mode-changes) still misses 50/100 accessible mode switches. Check native reading across viewport boundaries. |
| Markdown viewport resizing | [100k rows and single 64 KiB paragraphs](plan/35-resource-optimization.md#long-blocks-and-idle-refinement) passed CPU traces. The [native replay](plan/35-resource-optimization.md#native-resize-and-scroll) presented 1/100 rapid size changes versus 100/100 on fixed surfaces. [Wrapped text culling](plan/35-resource-optimization.md#wrapped-text-culling) improved fixed-window median cadence to 8.33 ms. The stable drawable experiment presented 100/100 in both traces. [Bounded Metal reuse](plan/35-resource-optimization.md#bounded-window-allocation) presented 500/500 rows and paragraph events each and 496/500 during growth. [Larger growth steps](plan/35-resource-optimization.md#growth-boundaries) brought growth to 500/500. [Adaptive growth](plan/35-resource-optimization.md#adaptive-growth) reduced the wide trace to one expansion. Frames immediately preceding expansion can still drop during warmup. Verify real edge dragging and cross-display scale changes. |
| Structural edits and global changes | The phase 23 delimiter replay now takes 0.18 ms p99 at 10k. Paragraph breaks and undo still cost 39.48 ms p99 at 100k with accessibility. [Incremental publication](plan/35-resource-optimization.md#incremental-publication) brings local reparenting to 1.05 ms p99 at 100k. Initial extraction, dense resize and inherited-property propagation remain over budget at 100k. |
| Recovery and resource lifetime | [Recovery and image retirement](plan/35-resource-optimization.md#recovery-and-image-lifetime) verified under isolated load. [Hybrid](plan/35-resource-optimization.md#hybrid-shipping-profile) passes stripped size (9.26 / 13.10 MiB) and peak RSS (118.23 / 120.72 MiB) for the counter and generated reader. Median CPU scroll time fell 41% from tiny. All measured native scroll events presented, with some missed refreshes. Shipping profile selection remains open. |
| [35.5 Host and display checks](plan/35-resource-optimization.md#windows-host) | Verified HDMI at 1080p 120 Hz on the Mac. Also consider Linux on the Windows PC. Verify Windows separately. Keep Metal, Linux Vulkan and Windows DX12/Vulkan results distinct under [ADR 0072](adr/0072-windows-baselines.md). |
| 35.6 Frame pacing | [Startup stutter accepted](adr/0072-windows-baselines.md#startup-and-sustained-pacing). [Scroll replay](plan/35-resource-optimization.md#native-resize-and-scroll) measured 30.24 ms median from synthetic dispatch to presentation. [Shorter Metal queue](plan/35-resource-optimization.md#drawable-size-and-queue-depth) reduced latency by roughly one refresh in paired runs. Hardware input-to-photon timing and an isolated power comparison remain open. |

**Check** replay typing, scrolling, mode switches and repeated open/close cycles. Compare the counter, chat and large Markdown documents. Report p50/p95/p99, startup, allocation churn, long pauses during allocation and teardown, peak memory, retained caches, memory after teardown, release binary size and remaining budget misses. Include per-entity costs and hardware counters where available. Keep CPU work, GPU completion and displayed frame rate distinct.

## Follow-up sequence

[ADR 0075](adr/0075-follow-up-order.md) records the order. Agree on each phase’s scope before implementation. For each supported frontend, build a separate Markdown app and compare it with the ECS reference under the [comparison contract](future-plan.md#markdown-adapter-comparison).

| Phase | Work | First proof |
|---|---|---|
| [39](plan/39-a2ui.md) | A2UI | The [search replay](../../examples/a2ui-search/) exercises approved native components, incremental updates and typed actions. Track [remaining compatibility work](plan/39-a2ui.md#results-and-limits). |
| [40](plan/40-web.md) | WebAssembly and webpage embedding | See [browser checks](plan/40-web.md#404-results) and the [HTML comparison](plan/40-web.md#405-results). Track Markdown resize cost, narrow buttons and heading and status roles. |
| [41](plan/41-ui-importers.md) | Qt Designer, Glade and QML | All four toolbar fixtures and eight [reader configurations](plan/41-ui-importers.md#414--reader-parity-and-delivery) matched ECS. |
| 42 | [Rust declarative macros](plan/42-rust-macros.md) | Both macro readers matched ECS. See [measurements and tradeoffs](plan/42-rust-macros.md#425--reader-comparison). |
| 43 | [PDF viewer](plan/43-pdf.md) | [Document operations](plan/43-pdf.md#431--document-engine), [tiled rendering](plan/43-pdf.md#432--viewport-and-rendering), [interactive view](plan/43-pdf.md#433--interactive-view), [document interactions](plan/43-pdf.md#434--document-interactions) and the [standalone viewer](plan/43-pdf.md#435--standalone-viewer) passed focused checks. Next is 43.6, fidelity and performance verification. |
| [44](plan/44-mobile.md) | Mobile feasibility | CPU counter verified on Android Emulator and iOS Simulator. Native services and physical Android checks remain open. See 44.1 for iPhone results. |
| [44.1](plan/44-mobile.md#441--ios-metal-investigation) | iOS Metal | Vello verified on iPhone Air. Automatic CPU fallback integrated. Compare device frame times and power. |
| [45](plan/45-mcp.md) | MCP control | Verified native and headless launch and repeated local attachment on macOS. |

[Vesper, Metta and Baldr integration](future-plan.md#vesper-surfaces-input-and-composition) remains unscheduled under [ADR 0011](adr/0011-host-ui.md).

## Existing capabilities to preserve

The GUI checklist already has [GPU rendering](../../crates/syna-wgpu/src/lib.rs), [animation](plan/25-declarative-animations.md), [localization](plan/28-localization.md) and [portable accessibility with AccessKit](plan/27-accessibility.md). Keep these as regression checks. Native verification remains above. Repeat the size and memory checks when shipping features change.
