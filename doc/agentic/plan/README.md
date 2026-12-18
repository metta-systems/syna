# Syna implementation steps

Host phases through 28 are implemented. Continue with [phase 29 — resource optimization](../implementation-plan.md#29-resource-optimization). The [research review](../research-coverage.md) explains the outstanding gaps. [Vesper integration](../future-plan.md) remains unscheduled.

## Upcoming host milestones

- [29. Resource optimization](../implementation-plan.md#29-resource-optimization)

## Completed host milestones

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

## Decisions

Each phase lists open questions. Capture the user's choices in [ADR records](../adr/README.md) and link the relevant record from the phase. Treat module names, examples and benchmark candidates as proposals.

## Validation across phases

- Keep reproducible mutation traces with seeds, expected state and the first divergent operation. Extend the reference model each phase. Recompute from authoritative inputs without consulting incremental caches.
- Use `-p <package>` for focused Cargo checks. Validate the workspace with `just build`, `just test` and `just clippy`. Run `just l10n` after changing localization messages or translations.
- Compare the same workloads at 1k, 10k and 100k entities. Vary component density and dirty fraction independently. Record revision, hardware, build profile, workload, repetitions and unavailable counters. Start on the host. Reserve Raspberry Pi measurements for deferred integration.
- Report bytes per entity, peak memory, allocations, cache misses where available, mutation time and traversal time. Add phase-specific measurements as the relevant code becomes available. Keep simulated and target results separate.
