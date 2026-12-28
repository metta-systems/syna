# 0104 — External Metta applications and portable rendering

Accepted 2026-12-28 · [Phase 49](../plan/49-metta.md)

Build applications from Syna through Alruna (1B). This exercises independent
application packaging from the first probe and keeps application sources out
of Vesper's workspace. Use the same Vesper checkout for the runtime, target,
linker script and image. Verify hard-float discovery across workspaces.

Use `no_std` plus `alloc` for portable crates, with optional standard-library
services (2A). Restrict platform dependencies to host adapters and startup
code. This avoids scattering Metta-specific switches through the toolkit.

Keep CPU rasterization in `syna-render` (3A). Gate the existing threaded
worker behind standard-library support. Prove a single-threaded counter
before deciding whether another renderer crate or worker is warranted.
