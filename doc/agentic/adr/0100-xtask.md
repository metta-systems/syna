# 0100 — Cargo developer tasks

Accepted 2026-12-24 for [phase 31](../plan/31-component-authoring.md) and [phase 35](../plan/35-resource-optimization.md).

The user chose one unpublished workspace member at `xtask/` with a
`cargo xtask` alias. A separate Cargo project would need its own lockfile
and separate checks. Workspace tests and Clippy now cover the task runner.
No application or framework crate depends on it.

Keep Just shortcuts. Replace the Python dependency tool, PowerShell smoke
runner and inline Python in Linux and web recipes with Rust. Use `cmd_lib`
for external commands and Rust file operations for packaging. Smoke tests
own child processes directly to kill and reap them on timeout.

Check [ADR 0094](0094-crate-dependencies.md) with `cargo xtask check-deps`.
Regenerating diagrams should preserve their ordering. Both desktop tasks
discover default example binaries from Cargo metadata. Linux selects Vulkan.
Serve only the packaged web directory on loopback and verify `check.html`
in a browser.
