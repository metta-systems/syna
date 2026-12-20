# Architecture decision records

Capture user decisions here as they are made. The [phase plans](../plan/README.md) list open questions.

- [0001 — Native Vesper graphics API](0001-vesper-graphics-api.md) — Accepted. The wgpu compatibility shim remains tentative.
- [0002 — Keep the core independent of the OS](0002-portable-core.md) — Accepted. Start with a proposed headless host prototype.
- [0003 — Cargo workspace](0003-cargo-workspace.md) — Accepted. Organise Syna as a multi-crate project from phase 1.
- [0004 — World-local entity handles](0004-entity-lifetime.md) — Accepted. Retire slots before generation wrap.
- [0005 — Explicit components and storage policy](0005-component-storage.md) — Accepted. Each component chooses its storage through the trait.
- [0006 — Logical ownership and traversal](0006-logical-forest.md) — Accepted. Logical parents own their children and `World` caches traversal.
- [0007 — Typed properties and tracked mutation](0007-typed-properties.md) — Accepted. Resolve fields independently through the logical hierarchy.
- [0008 — Incremental layout and deterministic scheduling](0008-layout-and-scheduling.md) — Accepted. Fixed boundaries isolate work and the host owns time.
- [0009 — Transactional reactive bindings](0009-reactive-bindings.md) — Accepted. Stage derived values and subscriptions together.
- [0010 — Retained rendering and host backends](0010-render-isolation.md) — Accepted. Use Vello and vello_cpu with shared glyph runs.
- [0011 — Continue UI development on the host](0011-host-ui.md) — Accepted. Phases 7–12 remain on the host. Vesper integration is unscheduled.
- [0012 — Shared shaped paragraphs](0012-shaped-text.md) — Accepted. Use Parley with explicit fonts and shared line metrics.
- [0013 — Automatic scene extraction](0013-scene-extraction.md) — Accepted. Preserve visual roles and acknowledge retirement separately.
- [0014 — Input dispatch and focus](0014-input-dispatch.md) — Accepted. Route events using committed UI geometry.
- [0015 — Retained widgets](0015-widgets.md) — Accepted. Use typed handles, activation actions and semantic components.
- [0016 — Flexible rows and columns](0016-flex-layout.md) — Accepted. Use weighted sizing and snap edges at rasterization.
- [0017 — Window sizing](0017-window-sizing.md) — Accepted. Derive portable client bounds and negotiate them with the host.
- [0018 — UI-driven transitions](0018-animation.md) — Accepted. Use typed tracks and sleep between animation deadlines.
- [0019 — Syna application crate](0019-syna-facade.md) — Accepted. Expose a prelude and subsystem modules through one dependency.
- [0020 — Bounded atomic render staging](0020-bounded-staging.md) — Accepted. Split transactions using the worker budget.
- [0021 — Incremental UI](0021-incremental-ui.md) — Accepted. Reuse committed hit geometry and update dirty widgets.
- [0022 — Keyed rows and portable list semantics](0022-accessible-list.md) — Accepted. Compose custom rows with ECS and adapt semantics on the host.
- [0023 — Window overlays, commands and focus scopes](0023-overlays-and-commands.md) — Accepted. Route shared and custom commands through logical owners.
- [0024 — Portable editing sessions and application key bindings](0024-editor-commands.md) — Accepted. Route editing commands to a keyed draft and let applications bind Enter.
- [0025 — One Markdown viewer and editor](0025-markdown-demo.md) — Accepted. Exercise reading and inline editing in the same application.
- [0026 — Paint layers and subtree clips](0026-rich-painting.md) — Accepted. Share portable geometry, draw ordered layers and clip pointer targets.
- [0027 — Affine placement and isolated opacity](0027-transforms-and-compositing.md) — Accepted. Compose local matrices and apply group opacity once.
- [0028 — Markdown document model and dialect](0028-markdown-model.md) — Accepted. Share source mapping and enable four CommonMark extensions.
- [0029 — Independent layouts](0029-independent-layouts.md) — Accepted. Use separate algorithm crates and typed ECS placement properties.
- [0030 — Reusable Markdown view](0030-markdown-view.md) — Accepted. Use Ropey and reveal inline syntax around the caret.
- [0031 — Typed semantic tokens and component styles](0031-styling-and-themes.md) — Accepted. Resolve independent tokens and map component states locally.
- [0032 — Declarative tracks and independent visual sampling](0032-declarative-motion.md) — Accepted. Split layout and presentation sampling and reverse the original timeline.
- [0033 — Read-only inspection and a separate live inspector](0033-inspection.md) — Accepted. Keep optional inspection independent of the GUI.
- [0034 — Markdown tables](0034-markdown-tables.md) — Accepted. Mount each visible table as one grid.
- [0035 — Framework accessibility](0035-accessibility.md) — Accepted. Compose portable ECS semantics and custom subtrees with an optional AccessKit backend.
- [0036 — Localization backends and host languages](0036-localization.md) — Accepted. Support MO and optional Rust tables.
- [0037 — Source-keyed Fluent messages](0037-fluent.md) — Accepted. Keep Fluent identifiers internal.
- [0038 — Syna declarative language first](0038-declarative-language.md) — Accepted. See ADR 0041 for the syntax direction.
- [0039 — Independent Flutter adapter](0039-flutter-adapter.md) — Accepted. Keep toolkit behavior outside core.
- [0040 — Optimization order](0040-optimization-order.md) — Accepted. Optimize after live reload and before optional adapters.
- [0041 — Native expressions in Syna markup](0041-native-expressions.md) — Accepted. Use KDL-like nodes with Slint-like bindings and event handlers.
- [0042 — Shared headless runner](0042-headless-runner.md) — Accepted. Expose typed steps and a file CLI through an optional runner with application adapters.
- [0043 — Keyboard navigation and reading mode](0043-keyboard-navigation.md) — Accepted. Let Tab leave links and the editor, and use one outline stop.
- [0044 — Portable accessibility preferences](0044-accessibility-preferences.md) — Accepted. Components own adaptive navigation and applications retain only app-specific behavior.
- [0045 — Reusable text field](0045-text-field.md) — Accepted. Use a separate public-API component for single-line and multiline editing.
- [0046 — Application-defined components and shared editing](0046-editing-primitives.md) — Accepted.
- [0047 — Declarative loading, extensions and identity](0047-declarative-composition.md) — Accepted.
- [0048 — Markdown application boundaries](0048-markdown-applications.md) — Accepted.
- [0049 — Markdown language extensions](0049-markdown-language.md) — Accepted.
- [0050 — One declarative mounting path](0050-unified-mount.md) — Accepted.
- [0051 — Reactive markup evaluation](0051-reactive-markup.md) — Accepted.
- [0052 — Component-owned contracts and typed access](0052-component-contracts.md) — Accepted.
- [0053 — Observable component outputs](0053-component-outputs.md) — Accepted.
- [0054 — Component capabilities through ECS services](0054-component-capabilities.md) — Accepted.
- [0055 — Portable application host and winit adapter](0055-portable-host.md) — Accepted.
- [0056 — Validation, recovery and development diagnostics](0056-development-diagnostics.md) — Accepted.
- [0057 — Portable contract metadata](0057-contract-metadata.md) — Accepted.
- [0058 — Trait registration on real components](0058-trait-registration.md) — Accepted.
- [0059 — Automatic typed access by key and component name](0059-keyed-accessors.md) — Accepted.
- [0060 — Explicit reactive flush and component scheduling](0060-reactive-scheduling.md) — Accepted.
- [0061 — Optional component capabilities and layout delivery](0061-component-services.md) — Accepted.
- [0062 — Host services, presentation and headless isolation](0062-host-services.md) — Accepted.
- [0063 — Window-local dispatch and typed messaging](0063-window-loopers.md) — Accepted.
- [0064 — Reader ownership, presentation and layout](0064-reader-migration.md) — Accepted.
- [0065 — Typed styling, CSS and SCSS authoring](0065-style-authoring.md) — Accepted. Shared button feedback and scoped overrides. Named states follow in phase 33.1.
- [0066 — Named presentation states](0066-named-states.md) — Accepted. Concurrent predicates and directional timings in syna-style.
- [0067 — Development-only reload infrastructure](0067-development-reload.md) — Accepted. Development-only sessions, selective protection and observable patch history.

Use one Markdown file per decision. Link it from each affected phase and link back to those phases.

Include the decision date and status, the user’s choice, the constraints and alternatives considered, and the consequences for implementation and acceptance checks. Cite relevant code or measurements where available. Keep proposals clearly marked until the user decides. If a later decision replaces an earlier one, link both records.
