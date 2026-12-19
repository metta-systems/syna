# 0062 — Host services, presentation and headless isolation

Accepted 2026-12-19 · [32.5](../plan/32.5-portable-host.md) · [32.6](../plan/32.6-markdown-migration.md)

Extend [0055](0055-portable-host.md) and supersede the package name in [0042](0042-headless-runner.md).

- **2A** Borrow services during dispatch and express requests for redraw, deadlines, title and IME placement through the host context. Reuse the clipboard contract. Allow unavailable services. Making every operation asynchronous would complicate local editing.
- **3A** Submit portable scene transactions and receive presentation feedback. Each backend chooses how to present and recover. Requiring the desktop render worker everywhere would constrain future compositor and CPU backends.
- Rename the runner to `syna-host-headless`. Preserve the optional `syna::headless` export. Keep the runner and portable replay path independent of native backends. Headless time, clipboard and presentation must work without a window server.

The runner's normal dependency tree excludes winit, wgpu, AccessKit and arboard. The [portable key decoder](../../../crates/syna-host-headless/src/hosted.rs) replaces the winit-based helper in chat and both readers. Verify a standalone portable replay build in 32.5 and check both reader builds without native features during migration. Include chat when replacing the shared decoder.

[0063](0063-window-loopers.md) records the window dispatch decision.
