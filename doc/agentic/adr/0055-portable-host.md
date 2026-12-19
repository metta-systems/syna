# 0055 — Portable application host and winit adapter

Accepted 2026-12-19 · Phases [32.5](../plan/32.5-portable-host.md) · [32.6](../plan/32.6-markdown-migration.md)

**6B.** Put the portable hosting contract in `syna-host` and native integration in `syna-host-winit`. The two [ECS](../../../examples/markdown-window-ecs/src/main.rs) and [markup](../../../examples/markdown-window-syna/src/main.rs) entry points duplicate the same window lifecycle.

A single winit host would couple application contracts to native types. Markdown-only sharing would leave other apps without a runner. Keep [ADR 0048](0048-markdown-applications.md) boundaries and verify portability with a headless client. Vesper remains deferred.
