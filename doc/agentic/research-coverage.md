# Original research compared with the host implementation

Review of the workspace through [ADR 0019](adr/0019-syna-facade.md), 2026-12-17. This is a gap analysis. Recommendations below are open for discussion.

All six prototypes in research 04 exist. The strongest evidence is for retained state, hierarchy, properties and incremental extraction. The largest gaps are recovery at scale, incremental work across a whole frame and building applications beyond the counter.

## Two findings that affect the current architecture

### A valid scene can be too large to recover

**Update** — [Phase 13](plan/13-render-recovery.md) resolved the failure described below. The reproduction records the original behavior.

[Worker::offer](../../crates/syna-render/src/lib.rs) returns the journal on either temporary congestion or a permanent size violation. The [window example](../../examples/counter-window/src/main.rs) waits for the queue to drain and offers a snapshot. An oversized snapshot will still fail on an empty queue.

I reproduced this with the solid panel from the [replay tests](../../crates/syna-render/tests/replay.rs). Allocate 20,000 distinct IDs, collect their creates into an epoch 1 delta, apply it to a local scene and offer the delta and then the scene snapshot to a fresh two-slot worker with the example's 2 MiB limit. Both measured 2,240,048 bytes and both were rejected. Queued and pending bytes stayed at zero. This exercises the worker directly. The counter itself is much smaller.

**First regression test to add:** require either successful atomic recovery or an explicit permanent failure that the host handles. Retrying on available capacity only works for temporary congestion. Supporting larger scenes within a fixed transfer budget would require staging data before publishing the new epoch.

### A one-visual delta still has whole-tree costs

The [recorded extraction benchmark](plan/08-extraction-host.csv) visited one visual and emitted one 496-byte operation for a single background edit among 100,000 visuals. The [dispatch benchmark](../../crates/syna-input/benches/dispatch.rs) measures a different workload with many interactive roots and one painted target.

| Controls | Hit-test visits | Median dispatch | Median release through commit |
| ---: | ---: | ---: | ---: |
| 1,000 | 1,000 | 1.33 µs | 0.30 ms |
| 10,000 | 10,000 | 6.17 µs | 2.21 ms |
| 100,000 | 100,000 | 57.96 µs | 39.90 ms |

Local rerun with `cargo bench --offline -p syna-input --bench dispatch`. Medians cover 11 releases targeting the backmost control. Commit includes dispatch, one background edit, layout update, extraction and input geometry publication. It excludes widget updates, rasterization and presentation. The timings do not isolate the cost of each stage.

- [Input](../../crates/syna-input/src/lib.rs) scans candidates and rebuilds committed geometry even for a paint-only edit. Measure geometry publication separately and test reuse when paint changes leave hit testing unchanged.
- [Widget updates](../../crates/syna-widgets/src/lib.rs) and [motion](../../crates/syna-widgets/src/motion.rs) scan content and reveal components. Zero layout work during animation does not imply constant frame cost.
- [Extraction](../../crates/syna-extract/src/lib.rs) revisits the tree after structural edits. [Scene application](../../crates/syna-scene/src/lib.rs) has a payload fast path, but the general path clones and flattens the scene.
- [GPU rendering](../../crates/syna-wgpu/src/lib.rs) redraws the scene into a scratch image for nonempty damage and restricts the copy to damaged regions. [CPU rendering](../../crates/syna-render/src/cpu.rs) also rasterizes a full frame. Measure work through presentation before choosing a tile cache or spatial index.

## Correlation by original document

### [01 — Retained-mode UI design](../research/01-retained-mode-ui-design.md)

| Idea | Working today | Missing or limited |
| --- | --- | --- |
| Native retained widgets | [Ui](../../crates/syna-widgets/src/lib.rs), typed handles, labels, buttons, containers, styling and semantic metadata | A supported way to define custom controls with measurement, paint, input and accessibility behavior. Replaceable templates and a platform accessibility bridge are absent. |
| Layout and text | [Flex](../../crates/syna-layout-flex/src/lib.rs), [cached layout and fixed-row virtualization](../../crates/syna-core/src/layout.rs), window bounds, [Parley shaping](../../crates/syna-text/src/lib.rs) | General scrolling with wheel input, reusable virtualized controls, grid and stacking layouts. Editing needs selection, caret, clipboard and IME. |
| Graphics API | Independent scene with solid rectangles, glyphs, translation and rectangular clipping | Rounded geometry, paths, images, embedded surfaces, general affine transforms and group opacity. Per-visual alpha cannot reproduce opacity applied to overlapping children as a group. |

### [02 — Framework deep dive](../research/02-framework-deep-dive.md)

Of the three proposed APIs, widgets and scenes can be used separately. Independent surface composition remains deferred.

- **AppKit and BeOS.** Routed input, capture, focus traversal and button activation work. Missing are command availability and execution through focused control, window and application, plus a reusable multiwindow runtime. Shortcuts, menus and accessibility would benefit from sharing commands.
- **Core Animation and Qt Quick.** A separate worker applies atomic epochs. [ADR 0018](adr/0018-animation.md) deliberately keeps sampling on the UI thread. During lag, hit testing uses the latest UI commit, which can differ from displayed geometry. Independent timelines and presentation feedback remain open.
- **Flutter, WPF, Slint, Masonry and Xilem.** Constraints, typed properties, bindings and retained identity are present. Inspection of property origins and dependency chains lacks a unified tool. Declarative reconciliation remains optional.
- **WebRender and Flatland.** Separate spatial and clip trees, embedding capabilities, fences and actual presentation credits are missing. Picture caching is a profiling decision.

### [03 — ECS and render isolation](../research/03-ecs-and-render-isolation.md)

The [world](../../crates/syna-world/src/lib.rs) owns UI state. The worker owns an independent scene addressed by visual IDs. The compositor remains outside the host prototype. Entity-backed widgets supersede the earlier boxed-widget sketch.

Custom components and properties are supported. Built-in systems still decide what gets measured, painted and exposed semantically. The [logical forest](../../crates/syna-world/src/hierarchy/) controls lifetime and traversal. Visuals have parent IDs, but extraction derives parentage from logical ancestors. An anchored popup rendered above a clipped panel would test independent visual placement, logical ownership, focus scopes and event routing together.

### [04 — Hierarchical reactive ECS](../research/04-hierarchical-reactive-ecs.md)

| Prototype | Evidence and remaining boundary |
| --- | --- |
| Entity storage | [Generational IDs](../../crates/syna-world/src/entity.rs) and [sparse storage](../../crates/syna-world/src/storage.rs) work. Alternative storage policies need workload evidence. |
| Ordered hierarchy | Cached preorder and subtree ranges work. Structural batches can still trigger a full index rebuild. |
| Typed properties | [Descriptors and resolution](../../crates/syna-world/src/property/) support equality, validation, precedence, inheritance and invalidation. Inherited lookup can walk ancestors. |
| Incremental processing | [Dirty queues](../../crates/syna-world/src/schedule.rs) and layout caches work. End-to-end locality remains incomplete as measured above. |
| Reactive graph | [Bindings](../../crates/syna-reactive/src/lib.rs) track changing dependencies, revisions and cycles. Commit resolves pending work even without a visible consumer. Fully demand-driven evaluation remains open. |
| Render extraction | Epoch deltas, snapshots, bounded transfer and replay exist. Large snapshots and input-to-presentation latency under stalls need coverage. |

## Suggested host-first order

1. Make oversized recovery explicit and test forward progress under a stalled worker.
2. Instrument one paint edit, one label edit and one reparent through presentation. Track visits, bytes and latency percentiles by stage.
3. Build a scrollable list with an anchored context menu. Exercise virtualization, clipping, command routing, focus restoration and semantic actions in one host example.

Keep Vesper capabilities, cross-process embedding, native graphics compatibility, target build constraints and display integration in the [deferred platform phase](future-plan.md).
