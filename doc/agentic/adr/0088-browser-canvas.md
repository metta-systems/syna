# 0088 — CPU canvas browser host

Accepted 2026-12-22 for [Phase 40.2](../plan/40-web.md#402--browser-host).

Start with the existing CPU renderer on a browser canvas. The portable
[Window](../../../crates/syna-host/src/lib.rs) owns dispatch and frame deadlines.
Keep browser objects and scheduling in [syna-host-web](../../../crates/syna-host-web).
Package the Rust entry point and JavaScript adapter together with wasm-bindgen
as a web ES module. Applications own the page and the mount lifetime.

This lets the desktop counter exercise browser input and presentation without
changing its model or adding browser types to the core. The first implementation
renders full frames on the browser thread and caps the backing buffer at
16,777,216 pixels. This bounds allocation per image and may reject large HiDPI
surfaces. It makes no frame-rate guarantee. A WebGPU path needs asynchronous
initialization and submission. Evaluate direct DOM rendering in 40.5 after
testing browser semantics and the application workloads.
