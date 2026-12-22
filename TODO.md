- Add mcp server to control the UI and read the accessibility tree/visuals?

Developer qol:
- take a look at some of [rune's](https://github.com/anomalyco/rune) claims (ios/android/web support)

Declarative UI:
- parsing glade/qt declarative formats and mapping them to our widgets layouts
- parsing dioxus rsx!/view! macros

Extensibility:
- how would a2ui be supported in this config?

Portability:
- wasm rendering/webpage mode
- map rendering and input to vesper/metta components - see how baldr (the compositor) fits here

GUI requirements list from ogres:
1. first class keyboard navigation
2. first class accessibility, a11y tree easily accessible by readers and test frameworks ✅
3. high performance, 120fps
4. low memory usage, no GC hiccups
5. gpu rendering supported ✅
6. small app size
7. animation support ✅
8. localization support ✅

---

## Further work requiring design decisions

I've also included these in the plan as follow-up options.

| Area | Outstanding work |
|---|---|
| UI format importers | Glade, Qt Designer and QML |
| Rust declarative syntax | Dioxus-style rsx!, view! |
| A2UI | Component catalogs, incremental updates and action routing |
| Web | WASM rendering, webpage embedding and browser accessibility |
| Mobile | iOS and Android feasibility |
| PDF | Potential second substantial reusable document component |
| Vesper | Metta and Baldr integration, still deferred |

--- outstanding work after phase 28

Outstanding work

| Phase | Remaining gaps |
|---|---|
| 17–19, 21, 23 | Native VoiceOver, clipboard and IME verification |
| 27 | Spoken table navigation and column numbering |

---- discrepancies found after phase 32.1

## 1. Two separate declarative implementations

Phase 32 introduced Registry, Screen and Instance. Phase 32.1 introduced Schema, Model, Element and Children alongside them.

| Capability | Registry | Template |
|---|---|---|
| Automatic component mounting | Yes | Application-managed |
| Reactive signals | Yes | Explicit snapshots |
| Conditional composition | No | Yes |
| Keyed collections | Limited | Yes |
| Typed command arguments | No | Yes |
| Custom component lifecycle | Yes | Application-managed |
| Accessibility providers | Partial | Application-managed |

An application developer currently has to choose between two incomplete implementations.

Options

- A — Unify them. Extend the original registry with the template language capabilities. Compile both runtime and generated descriptions into one validated component plan with one mounting implementation.
- B — Promote templates as the primary API. Retire the original registry and rebuild its mounting capabilities around templates.
- C — Keep both, treating templates as a lower-level API for custom renderers.

Recommendation: A. Preserve the existing component lifecycle and reactive infrastructure. Use the template work to extend the compiler.

## 2. Reactivity is incomplete

The approved design specified evaluation through the existing dependency graph.

Currently, changing an output causes the Markdown application to resolve the entire template again. Rust code then manually applies selected properties.

For example, I tested this modification:

button key="theme"
    absolute.left=(compact ? 100 : 14)

| Window width | Expected position | Actual position |
|---|---:|---:|
| 560 | 14 | 100 |
| 520 | 100 | 100 |

The button was mounted while the viewport width was initially zero. Its placement was never updated after resizing.

The existing tests passed because the original markup uses constant button positions.

Options

- A — Compile expressions into Syna's reactive graph. Property bindings subscribe directly to their dependencies. Structural expressions such as if and for reconcile only their affected subtrees.
- B — Resolve and diff the entire template whenever an input changes. Simpler implementation, with increasing costs for larger applications.
- C — Generate specialized Rust update functions for compiled applications while retaining an interpreter for runtime loading. Potentially faster, but introduces two execution implementations requiring equivalence testing.

Recommendation: A. This is precisely what the existing reactive ECS infrastructure was designed to support. We should measure it against B.

## 3. Markup still requires too much application-specific Rust

The current reader.syna is approximately 40 lines. Its accompanying markup.rs is over 200 lines, with additional mounting and synchronization code in reader.rs.

The application explicitly describes the available properties of grids, buttons, columns and labels, then manually constructs the corresponding controls.

It also assumes specific names and hierarchy locations:

self.tree.child("controls").unwrap()
self.grid().child("outline").unwrap()
self.grid().child("document").unwrap()

Moving a control into another container can break the application even when the new markup is valid.

Options

- A — Self-describing components. Each component and layout library supplies its property schema, mounting implementation and supported events. Applications register components and provide their models and commands.
- B — Centralized built-in component registry maintained by syna-declarative. Easier initially, but creates dependencies on every supported component and layout.
- C — Generate application-specific Rust bindings from component declarations, similar to Slint's generated interfaces.

Recommendation: A + C. Components provide the underlying contracts. Optional code generation gives compiled applications convenient, typed access to them.

This should preserve the independence of layout systems we established in phase 22.

## 4. Component outputs are manually synchronized

The application currently maintains bookkeeping such as:

last_count: usize,
caption_editing: bool,

It checks these values during frame processing and explicitly updates the markup model.

Ideally, declaring this should be sufficient:

markdown-view key="document"

label text=tr("{count} words", count=document.words)

button text=(document.editing ? tr("View") : tr("Edit"))

The MarkdownView component should expose its observable state directly.

Options

- A — Observable component ports backed by ECS properties and signals. The compiler resolves references to registered component outputs.
- B — Application-owned view models. Applications maintain separate observable models and synchronize them with components.
- C — General bidirectional properties. Components and applications can both write exposed properties, requiring conflict and cycle handling.

Recommendation: A, while retaining B as an optional application architecture.

I'd continue avoiding general bidirectional bindings for now.
(review this from first principles)

## 5. Component lifecycle and accessibility are incomplete

MarkdownView is declared in markup, but its actual mounting, accessibility provider registration, action dispatch and editing services are managed explicitly by the application.

The Find field has similar application-specific lifecycle management.

The original Instance interface only provides:

fn root(...)
fn update(...)
fn unmount(...)

It cannot independently advertise all the services a complex component provides.

Options

- A — Component capabilities. Components optionally implement accessibility, focus, editing, command handling and other service interfaces. The runtime discovers and coordinates them.
- B — Expand Instance with optional methods for each service. Straightforward, but the trait grows with every framework feature.
- C — Register services directly as ECS components during mounting, letting existing framework systems discover them independently.

Recommendation: C, with A as the author-facing API.

For example, a component author could implement an accessibility capability that automatically registers the appropriate ECS service.

This would also benefit imperative applications and future Flutter-style adapters. It should live below syna-declarative.

## 7. Runtime validation and diagnostics

The parser provides source locations and the schema catches many type errors. However, the application still contains numerous assumptions enforced through unwrap() and panic!().

A structurally valid runtime description can therefore crash the application if it violates an implicit requirement of its Rust mounting code.

This will become particularly problematic during live reload.

Options

- A — Validate the complete component contract before mounting. Include required properties, child constraints, references, command signatures, component capabilities and attached layout properties.
- B — Allow unresolved declarations and render diagnostic placeholders. Useful during development.
- C — Preserve the last successfully mounted tree whenever a replacement description fails validation.

Recommendation: A + C, with B available later as an optional development mode.

## 8. Comparison coverage needs to become more demanding

The current comparison checks application equivalence very effectively for a fixed description. It does less to establish whether the declarative mechanism itself is general enough.

The responsive button experiment demonstrates this distinction.

I would add the following checks:

| Check | Expected behavior |
|---|---|
| Change an arbitrary bound property | The mounted property updates automatically |
| Move a control into another container | No application-specific mounting changes required |
| Add another registered component | No compiler changes required |
| Change word count | Only dependent expressions run |
| Reorder outline entries | Surviving components retain identity |
| Remove a component | Subscriptions, commands and accessibility routes disappear |
| Reject invalid markup | Existing UI remains functional |
| Compare runtime and generated execution | Equivalent property changes and command effects |
| Exercise 10,000 logical items | Work remains proportional to the visible or changed subset |

I'd make these framework-level tests alongside the application comparisons.

---

### 120 Hz validation

I've updated the plan to allow three independent routes.

1. macOS + external monitor — Metal through the HDMI adapter. ✅
2. Linux on the same PC — Vulkan.
3. Windows — DX12 and Vulkan.

Added a read-only display probe:

just display-modes
