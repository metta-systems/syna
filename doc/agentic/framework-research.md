# Framework research

The aim is to borrow mechanisms, not port an entire toolkit. Separate application programming model, retained widget engine, graphical scene, and system composition.

| Framework | Mechanism | Syna implication |
|---|---|---|
| BeOS / Haiku | BApplication, BLooper, BHandler, BMessenger, BWindow, BView, BMessage; window-local event loops and messaging | Window-local ownership; typed transferable messenger; executor task rather than mandatory OS thread; avoid immediate drawing as core |
| AppKit | Responder chain, target/action, command routing | Separate command routing from pointer input and visual hierarchy; support system menu bar |
| Core Animation | Model, presentation and render trees; transactions | Independent animation; explicit low-level animation, optional implicit animation; distinguish target from presented state |
| Flutter | Widget/Element/RenderObject separation; constraints down, sizes up, parents position; relayout/repaint boundaries; slivers | Persistent identity, cached constraint layout, virtualised viewport; declarative frontend optional |
| WPF | Dependency properties, attached properties, inheritance, effective value precedence, templates | Typed extensible descriptors, theme defaults, metadata-driven invalidation; avoid full precedence complexity initially |
| Slint | Fine-grained bindings, lazy evaluation, compiled DSL | Dynamic dependency discovery, batching, cycle diagnostics; DSL optional |
| Masonry / Xilem | Tree arena, controlled WidgetMut, passes; typed reconciliation frontend | Retained engine independent of frontend; restricted mutation, headless tests; optional typed reconciliation |
| WebRender | Scene vs frame building; spatial/clip/picture trees; render tasks, batching, tile caching | Separate spatial state from primitives; preserve ordering; minimise VideoCore bandwidth |
| Qt Quick | QQuickItem vs QSGNode; render-thread scene ownership; synchronisation phase | Prefer incremental immutable transactions over blocking shared-world synchronisation |
| Fuchsia Flatland | Transform/content graph, cross-process embedding, Present, fences, credits and feedback | Capability-based surface embedding, atomic presentation, backpressure, independent client rendering |
| Bevy | Main and render worlds, extraction schedule, entity synchronisation, pipelining, table/sparse storage | Extract resolved scene deltas; permanently own render world on render thread; event-driven rather than per-frame UI |

## Reading pointers

- [Haiku application kit](https://www.haiku-os.org/docs/api/group__app.html), [interface kit](https://www.haiku-os.org/docs/api/group__interface.html)
- [AppKit NSResponder](https://developer.apple.com/documentation/appkit/nsresponder), [Core Animation guide](https://developer.apple.com/library/archive/documentation/Cocoa/Conceptual/CoreAnimation_guide/Introduction/Introduction.html)
- [Flutter internals](https://docs.flutter.dev/resources/inside-flutter), [architecture](https://docs.flutter.dev/resources/architectural-overview)
- [WPF dependency properties](https://learn.microsoft.com/en-us/dotnet/desktop/wpf/properties/dependency-properties-overview)
- [Slint](https://github.com/slint-ui/slint), [Masonry/Xilem](https://github.com/linebender/xilem)
- [Firefox rendering overview](https://source.firefox.dev/docs/gfx/RenderingOverview.html)
- [Qt Quick scene graph](https://doc.qt.io/qt-6/qtquick-visualcanvas-scenegraph.html)
- [Flatland](https://fuchsia.dev/fuchsia-src/concepts/ui/scenic/flatland), [protocol](https://fuchsia.googlesource.com/fuchsia/+/refs/heads/main/sdk/fidl/fuchsia.ui.composition/flatland.fidl)
- [Bevy ECS](https://docs.rs/bevy_ecs), [Bevy render](https://docs.rs/bevy_render)

Priority reading: Flatland, Masonry, WebRender, Core Animation, Flutter, BeOS, WPF, AppKit, Qt Quick, Slint/Xilem. Study Bevy specifically for extraction and scheduling, not as a requirement to use its engine.
