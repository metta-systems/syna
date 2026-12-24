# Syna implementation steps

See the [active plan](../implementation-plan.md) for open checks and the [host sequence](../implementation-plan.md#host-sequence) for phases 33–35. The [follow-up sequence](../implementation-plan.md#follow-up-sequence) covers phases 37.4–45. The [research review](../research-coverage.md) explains the original gaps. [Vesper integration](../future-plan.md) remains unscheduled.

## Acceptance review

Reviewed 2026-12-18. `just build`, `just clippy` and all-feature Clippy passed. Through phase 29, the default suite passed 227 tests. All features passed 231 tests across two runs, with one ignored profiling benchmark. Native presentation, profiling and GPU comparisons below rely on the linked phase records. This review did not rerun them.

| Phases | Evidence and disposition |
| --- | --- |
| 1–12, including 11.1 | Retire the host checks for storage, hierarchy, properties, scheduling, bindings, render isolation, shaping, extraction, input, controls, sizing and animation. The [window test](11.1-window-sizing.md#results) requests the minimum programmatically. |
| 13–16 | Recovery, credit accounting, incremental publication and damage replay have regression coverage. See recovery measurements, scaling costs and pending display timing in [resource optimization](../implementation-plan.md#35-resource-optimization). |
| 17–19 | Keyed rows, command routing, editing and accessible actions have automated coverage. [Native interaction checks](../implementation-plan.md#native-editing-and-accessibility) remain. |
| 20 | [Independent damage checks](20-rich-painting.md#independent-damage-verification) passed for all eight layers and the shape clip at both scales. The CPU replay runs with workspace tests. |
| 21 | Retire overlap, affine damage, pointer mapping and transformed bounds checks. The [scrolled editor test](../../../examples/list-window/src/editing_tests.rs) also checks collapse and recovery. Native IME and speech remain open. |
| 22–23 | [Reader tests](../../../examples/markdown-common/checks/reader.rs) cover narrow and wide layouts, long tokens, nested lists, anchor preservation, source identity, cross-block editing, distant links, history, IME and fresh parse and pixel comparisons. [Mount tests](../../../crates/syna-markdown-view/tests/accessibility.rs) cover teardown. Native editing checks remain. |
| 24 | Retire the theme checks. [Color changes skip layout](24-styling-and-themes.md#verification), font scaling remeasures and the editor preserves selection, preedit and undo. [Later smoke runs](25-declarative-animations.md#results) supersede the locked-session result. |
| 25 | Retire reversal, removal, reduced motion and return-to-idle checks. Independent motion through stalls passed. Frame pacing remains in the resource optimization phase. |
| 26 and 26.1 | [Diagnostics](26.1-inspection.md#verification) explain reflow and compare compiled-out, detached and recording costs. [Tests](../../../crates/syna-inspect/tests/inspection.rs) cover dead owners, unmount and retained edges. When both endpoints survive, callers must register the expected release. |
| 27 | Independent mounts, action routing, inspector projection and native cell metadata passed. [Spoken navigation](../implementation-plan.md#native-editing-and-accessibility) remains open. |
| 28 | [Five-language tests](28-localization.md#host-results) cover source bytes, selection, IME, undo, focus, captions, accessible names, link hits and fresh RTL pixels. [Follow-up checks](28-localization.md#localization-follow-up) cover shaping, two views, RTL navigation, Tamil editing and chat. [External verification](../implementation-plan.md#28-localization) remains open. |
| 29 | [Counter and chat](29-headless-runner.md#verification) match across fresh runs. Tree and pixel differences have focused regression tests. |
| 30 and 30.1 | [Portable preferences](30.1-accessibility-preferences.md) drive document reading. [Keyboard replays](30-keyboard-navigation.md#verification) cover reader and chat. Native speech remains open. |
| 31 | [Field tests](../../../crates/syna-text-field/tests/fields.rs) cover two mounts, focus, history, stale subscriptions and delayed actions. The [guide](../../component-authoring.md) runs as a doctest. |
| 31.1 | [Shared editing](31.1-shared-editing.md) compares field and Markdown source edits. Chat mounts its own avatar under independent layout parents. |
| 32 | [Declarative checks](32-declarative-composition.md#evidence) cover both loading modes, toolbar parity, keyed fields, custom components and source diagnostics. |

## Host phase records

The phase records below preserve the original steps, acceptance checks and measured results. Phases 1–5 built the headless counter. Phases 6–12 added rendering and interactive widgets.

| Phase | Working result |
| --- | --- |
| [1. Entity storage](01-entity-storage.md) | Create, query and destroy a label safely |
| [2. Ordered forest](02-ordered-forest.md) | Move the label between containers |
| [3. Properties](03-properties.md) | Inherit and override its text style |
| [4. Layout and scheduling](04-layout-and-scheduling.md) | Relayout only affected regions and return to idle |
| [5. Reactive bindings](05-reactive-bindings.md) | Drive the label from a counter in one consistent update |
| [6. Render isolation](06-render-isolation.md) | Replay committed scenes offscreen and in a wgpu host window |
| [7. Text shaping and measurement](07-text.md) | Measure and render shared glyph runs with font fallback |
| [8. Scene extraction](08-scene-extraction.md) | Generate retained visuals from committed components |
| [9. Input dispatch](09-input-dispatch.md) | Route pointer and keyboard events to focused or captured controls |
| [10. Widgets](10-widgets.md) | Compose a bound label, buttons and a container through public APIs |
| [11. Flexible layout](11-flexible-layout.md) | Resize rows and columns with padding, gaps, alignment and flexible children |
| [11.1. Window sizing](11.1-window-sizing.md) | Negotiate intrinsic and application limits with the host |
| [12. Animation](12-animation.md) | Animate interaction feedback and return to idle |
| [13. Render recovery](13-render-recovery.md) | Stage large transactions under the worker byte limit |
| [14. Frame measurements](14-frame-measurements.md) | Attribute CPU and GPU costs against the 120 Hz target |
| [15. Incremental UI](15-incremental-ui.md) | Skip geometry publication and widget scans on color edits |
| [16. Render work](16-render-work.md) | Cull GPU commands and simplify clipped solid fills |
| [17. Accessible virtualized list](17-accessible-list.md) | Scroll keyed chat rows with images, animation and host semantics |
| [18. Overlays and routed commands](18-overlays-and-commands.md) | Open a scoped context menu and route shared and custom actions |
| [19. Inline editing](19-text-editing.md) | Edit a keyed message with application-defined bindings and preserve its draft across recycling |
| [20. Rich painting](20-rich-painting.md) | Draw ordered layers and apply shaped subtree clips to rendering and input |
| [21. Transforms and compositing](21-transforms-and-compositing.md) | Transform subtrees, isolate opacity and map pointer and editor geometry |
| [22. Layout containers](22-layout-containers.md) | Compose independent algorithms with attached properties and read a virtualized Markdown document |
| [23. Custom components](23-custom-components.md) | Mount independent document views and edit Markdown with contextual syntax reveal and Ropey history |
| [24. Styling and themes](24-styling-and-themes.md) | Switch inherited colors and text size while preserving component overrides and editor state |
| [25. Declarative animations](25-declarative-animations.md) | Reverse typed timelines and animate translated controls independently during UI stalls |
| [26. Developer tools](26-developer-tools.md) | Inspect live entities and bindings, replay an edit and match layout changes to renderer damage |
| [26.1. Inspection diagnostics](26.1-inspection.md) | Explain reflow for a selected entity, audit subscriptions and benchmark inspection overhead |
| [27. Framework accessibility](27-accessibility.md) | Compose standard controls and independent providers, route actions and inspect the shared AccessKit projection |
| [28. Localization](28-localization.md) | Switch languages during editing with scoped Fluent messages and RTL layout |
| [29. Headless runner](29-headless-runner.md#verification) | Verify counter and chat scripts with `just headless` |
| [30. Keyboard navigation](30-keyboard-navigation.md) | Traverse links, outline, controls, editor and chat menu |
| [30.1. Accessibility preferences](30.1-accessibility-preferences.md) | Read and override screen reader state independently for each UI |
| [31. Component authoring](31-component-authoring.md) | Reuse an editable field in a recycled row and a standalone control |
| [31.1. Shared editing](31.1-shared-editing.md) | Build application components by composition or from public editing primitives |
| [32. Declarative composition](32-declarative-composition.md) | Compare a declarative toolbar and keyed fields with an imperative reference |
| [32.1. Markdown comparison](32.1-markdown-comparison.md) | Compare a separate markup application with the ECS reference |
| [32.2. Unified declarative compilation and mounting](32.2-unified-composition.md) | [Verified](32.2-unified-composition.md#implementation-and-verification) shared mounting, typed keyed access and diagnostic recovery in both delivery modes. |
| [32.3. Reactive expressions and component outputs](32.3-reactive-composition.md) | [Verified](32.3-reactive-composition.md#verification) responsive placement, typed outputs and row identity. Measured incremental flush and full resolution. |
| [32.4. Component capabilities and lifecycle](32.4-component-capabilities.md) | [Verified](32.4-component-capabilities.md#verification) service discovery, disposal and slot delivery. See [large-document resize results](35-resource-optimization.md#353--viewport-resize-investigation). |
| [32.5. Portable hosting and winit integration](32.5-portable-host.md) | [Verified](32.5-portable-host.md#verification) portable replay, native presentation, recovery and inspector closure. |
| [32.6. Markdown migration and comparison](32.6-markdown-migration.md) | [Verified](32.6-markdown-migration.md#verification) both hosts, all three reader builds, description changes and command parity. |
| [33. Styling and motion authoring](33-styling-and-motion.md) | Typed themes, scoped motion and optional CSS/SCSS implemented. |
| [33.1. Named states](33.1-named-states.md) | Concurrent predicates, directional timings and sampled parity across three authoring paths. |
| [34. Live reload](34-live-reload.md) | 34.0 implemented for markup, CSS/SCSS and Fluent. |
| [34.0.1. Shared development sessions](34.0.1-shared-development.md) | Chat and both readers use the shared window lifecycle and package-specific resources. |
| [34.1. Live assets](34.1-live-assets.md) | Shared chat images and reader font replacement verified on CPU and GPU. |
| [34.2. Rust patches](34.2-rust-patches.md) | Experimental scalar patches and automatic rebuild with checkpoint recovery verified on macOS. |
| [35. Resource optimization](35-resource-optimization.md) | Budgets accepted. Reader allocations, [lazy accessibility and teardown](35-resource-optimization.md#lazy-providers), [structural edits and mode switches](35-resource-optimization.md#structural-edits-and-mode-changes), [long-block resize and idle energy](35-resource-optimization.md#long-blocks-and-idle-refinement) and [global updates, recovery and packaging](35-resource-optimization.md#global-updates) measured. [Incremental publication](35-resource-optimization.md#incremental-publication) measured. Check [display paths](35-resource-optimization.md#windows-host) for 120 Hz validation. |
| [36. Slint importer](36-slint-importer.md) | Toolbar and both Markdown paths match the reference. Upstream validation and keyed reload passed. |
| [37. Flutter authoring and App Center](37-flutter-catalog.md) | Constraint API, Flutter widgets, mock App Center and Markdown replay complete. See [layout gaps](../../flutter-layouts.md). |
| [37.4–37.6. Native layouts](37-native-layouts.md) | Responsive layouts passed the shared and adapter checks. [Sizing and fitting](37-native-layouts.md#375-results) passed gallery, clipping and wrapped text checks. [Specialized layouts](37-native-layouts.md#376-results) passed pinned header, carousel and paint-only motion checks. |
| [38. Riverpod-style providers](38-providers.md) | [Verified](38-providers.md#results) nested scopes, family cleanup and selective consumer updates. |

## Phase 39

[The A2UI bridge](39-a2ui.md#results-and-limits) supports the search replay. Catalog compatibility work remains.

## Phase 40

[WebAssembly and webpage embedding](40-web.md) passed the [40.1 portability checks](40-web.md#401-results). The [40.2 browser host](40-web.md#402--browser-host) passed WebKit checks. [40.3 browser integration](40-web.md#403-results) passed WebKit and Chromium checks. [40.4 application checks](40-web.md#404-results) passed with a Markdown resize performance gap. The [40.5 comparison](40-web.md#405-results) provides the baseline for [40.6 DOM rendering](40-web.md#406--dom-rendering), which remains pending.

## Phase 41

[Qt Designer, GtkBuilder and QML](41-ui-importers.md) passed the toolbar and reader comparisons in runtime and generated modes. See [measurements](41-ui-importers.md#release-measurements).

## Decisions

Each phase lists open questions. Capture the user's choices in [ADR records](../adr/README.md) and link the relevant record from the phase. Treat module names, examples and benchmark candidates as proposals.

## Validation across phases

- Keep reproducible mutation traces with seeds, expected state and the first divergent operation. Extend the reference model each phase. Recompute from authoritative inputs without consulting incremental caches.
- Use `-p <package>` for focused Cargo checks. Validate the workspace with `just build`, `just test` and `just clippy`. Run `just l10n` after changing localization messages or translations.
- Compare the same workloads at 1k, 10k and 100k entities. Vary component density and dirty fraction independently. Record revision, hardware, build profile, workload, repetitions and unavailable counters. Start on the host. Reserve Raspberry Pi measurements for deferred integration.
- Report bytes per entity, peak memory, allocations, cache misses where available, mutation time and traversal time. Add phase-specific measurements as the relevant code becomes available. Keep simulated and target results separate.

## Phase 42

[Rust declarative macros](42-rust-macros.md) · [ADR 0092](../adr/0092-rust-macros.md)

## Phase 43

[PDF viewer and annotations](43-pdf.md) · [ADR 0093](../adr/0093-pdf.md)
