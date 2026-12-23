# 0097 — Separate mobile hosts with CPU presentation first

Accepted 2026-12-23 · [Phase 44](../plan/44-mobile.md) · [Portable host](0062-host-services.md)

Use `syna-host-ios` and `syna-host-android` for platform entry points,
view lifecycle and touch input. Keep the existing application contract and
window ownership. Share the CPU frame path through an optional feature of
`syna-host`. Desktop and headless applications do not need mobile bindings.

The desktop counter aborted during GPU initialization in iOS Simulator.
On Android, the desktop host requires a clipboard backend and activity
configuration. A temporary Java View displayed the CPU-rendered widget counter
and verified increment and reset. Establish the CPU path on both platforms
before evaluating GPU acceleration. Keep platform services outside applications.

## 2026-12-24 — iOS presentation

Prefer Vello through wgpu and Metal when the surface adapter meets wgpu's
default limits and supports indirect execution. The simulator experiment
showed that device creation alone cannot predict first-frame success.
The native view owns its Metal layer and releases the renderer before
detaching the layer. After an unsupported adapter or a returned rendering
error, retry the retained scene on CPU for the remainder of that view's
lifetime. Transient skipped presentations retry on the next display tick.
Keep application state, input, and scene extraction shared across paths.
Android stays on CPU pending its own Vulkan investigation.
