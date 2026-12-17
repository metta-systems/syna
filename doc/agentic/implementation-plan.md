# Host implementation plan

[Phases 1–12](plan/README.md) delivered the retained counter and the public Syna facade followed in [ADR 0019](adr/0019-syna-facade.md). The [research review](research-coverage.md) found two immediate problems. Large snapshots can prevent recovery, and a small edit can still trigger work across the entire UI.

[Phase 13](plan/13-render-recovery.md) completed recovery. [Phase 14](plan/14-frame-measurements.md) identified input geometry publication as the largest cost for a paint edit. [Phase 15](plan/15-incremental-ui.md) removed this work for color edits. [Phase 16](plan/16-render-work.md) reduced drawing costs. Continue with phase 17. Target smooth 120 Hz updates within 8.33 ms per frame. Then build a second host example, a keyboard-accessible virtualized list with a context menu and editable labels. Keep the counter as a regression fixture. [Vesper integration](future-plan.md) remains unscheduled.

The following phases are proposed. Before implementing each one, agree on unresolved public APIs, crate boundaries and policies with the user and record decisions in [ADRs](adr/README.md).

## 13. Guarantee progress after render rejection

Completed under [ADR 0020](adr/0020-bounded-staging.md). See [results](plan/13-render-recovery.md).

1. Reproduce the 20,000-panel failure in the render replay tests. Cover a single large resource, an oversized recovery snapshot and temporary saturation separately.
2. Distinguish permanent size failure from a busy worker. Decide whether to stage large snapshots atomically or expose a supported size limit. Give the host a defined response to each outcome.
3. Stall the worker, reject a delta, resume and compare with uninterrupted replay. Account for queued data, pending snapshots, ordered animation commands and retired resources.

**Done when** every accepted workload converges without a partial epoch, lost command or busy loop. Unsupported input produces an actionable error even when no further events arrive. Verify bounded memory during the stall.

## 14. Measure the complete update path

Completed on the host. See [measurements and limitations](plan/14-frame-measurements.md).

1. Replay a paint change, label edit, inherited theme change, subtree move and idle interval at 1k, 10k and 100k entities. Add bursts, resize and worker stalls.
2. Time dispatch, bindings, widget updates, layout, input geometry publication, extraction, scene application, rasterization and presentation separately. Record visits, allocations, journal bytes, queue depth, peak memory and wakeups.
3. Save reproducible traces and compare incremental results with a fresh rebuild. Capture CPU and GPU baselines separately.

**Done when** the [39.9 ms release-to-commit result](research-coverage.md) can be attributed to individual stages on a comparable workload. Publish p50/p95/p99 with sample counts and hardware. Label submission or commit timings separately when display timestamps are unavailable.

## 15. Limit work to changed UI state

Completed under [ADR 0021](adr/0021-incremental-ui.md). See [measurements and remaining costs](plan/15-incremental-ui.md).

- Reuse hit geometry across paint-only commits. Invalidate it on changes to bounds, transforms, clipping, order or interaction state.
- Visit dirty widgets and active transitions. Measure binding evaluations for offscreen consumers before changing evaluation policy.
- Compare incremental and full results after removal, reparenting, capture and focus changes. Profile structural rebuilds before adding indexes.

**Done when** one color edit avoids rebuilding input geometry and scanning unrelated widgets. Report visits and latency against phase 14. Idle UI schedules no work.

## 16. Reduce render work for small edits

Completed on the host. See [measurements and pixel checks](plan/16-render-work.md).

Use phase 14 traces to select the most expensive scene or raster operation. Measure cloning, flattening, scratch rendering and damaged copies separately. Preserve atomic publication and resource retirement. Evaluate caching only where reuse offsets memory cost.

**Done when** a small edit reduces measured work in the selected stage and matches full redraws for overlap, movement, clipping, removal, resize and snapshot recovery on both renderers.

## 17. Build an accessible virtualized list

Turn fixed-row virtualization into a scrolling host example. Support wheel and keyboard navigation. Define a public extension path by building a custom row outside the widget crate. Expose semantic identity, state and actions to tests and a host accessibility adapter.

**Done when** live row count scales with the viewport, recycled rows retain no stale bindings or actions, and keyboard and semantic navigation reach offscreen items.

## 18. Add overlays and routed commands

Open a context menu outside the list clip while retaining logical ownership. Define visual parenting, focus scopes and command availability. Route shortcuts, menu selection and semantic actions through the same command handling.

**Done when** the menu remains correctly positioned and hit-tested. Escape restores focus, deleting its owner closes it safely, and disabled commands cannot run through any input path.

## 19. Edit list labels

Use shared text measurement for caret placement, selection and hit testing. Add keyboard editing, clipboard access, IME composition and accessible value updates. Keep platform events in the host adapter.

**Done when** editing, cancellation, scrolling and row recycling preserve text and focus. Replay wrapped and mixed-script text and verify composition commits exactly once.

## Follow-up decisions

Use the second example and measurements to prioritize richer paint primitives, affine transforms, group opacity, additional layout containers, property and dependency inspection, multiwindow support and independent animation sampling. Revisit displayed versus committed hit testing before moving animation ownership. Keep declarative reconciliation optional.

Follow the [workspace validation procedure](plan/README.md#validation-across-phases). Prefer `core` for portable APIs and `alloc` for allocator-backed imports. Keep genuine `std` dependencies explicit.
