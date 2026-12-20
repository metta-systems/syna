# ADR 0074 — Reuse Metal window allocations during resize

Accepted for trial on 2026-12-20 for [phase 35.6](../plan/35-resource-optimization.md#bounded-window-allocation).

The user chose to try incremental growth with bounded slack and idle reclamation. Exact resizing discarded nearly every intermediate presentation in the [native replay](../plan/35-resource-optimization.md#drawable-size-and-queue-depth). A preallocated maximum worked in the probe, but applications cannot predict the largest viewport.

[WindowAllocation](../../../crates/syna-wgpu/src/allocation.rs) keeps the physical backing independent of logical layout and input. On macOS, anchor Metal content at the top left. Round each exceeded axis up to a multiple of 128 physical pixels. Start with two extra steps. During a resize, project the most recent movement on each axis over 750 ms and cap the reserve at eight steps. Discard the speed estimate after 250 ms of inactivity. Try smaller reserves until the device and padding limits hold.

For reserves beyond two steps, check the budget against the smallest viewport area seen during the drag. This reduces forced reallocations if the drag reverses. The [adaptive growth replay](../plan/35-resource-optimization.md#adaptive-growth) motivated these trial values. Waiting for Metal callbacks blocked the worker for up to 22 ms.

Fall back to the requested extent when padding exceeds 1,048,576 pixels. This allows roughly 20 MiB of extra RGBA storage per window across the retained image, scratch, Vello target and two drawables. Driver overhead and allocations still in flight are outside this estimate.

The [winit host](../../../crates/syna-host-winit/src/renderer.rs) wakes after 250 ms without a physical size change. The worker recreates the exact backing and redraws the retained scene. These values are trial defaults. Keep exact sizing on other backends until their crop behavior is verified.

Measure presentations across allocation boundaries, compare visible pixels before and after reclamation and verify live dragging across displays before declaring resize pacing complete.
