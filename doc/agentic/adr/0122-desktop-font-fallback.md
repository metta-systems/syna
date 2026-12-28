# 0122 — Opt in to desktop font discovery in the winit host

Accepted 2026-12-28 · [Phase 48.6.1](../plan/48-uvvy.md#4861--system-font-fallback-and-color-emoji)

The user chose a reusable [winit helper](../../../crates/syna-host-winit/src/fonts.rs)
over private discovery in Uvvy. Use Fontique to extend an explicit stack
at desktop startup, respecting the caller's family order and byte budget.
Share the resulting bytes with each measurement and layout engine. Skip
unavailable families and collections until face indices are supported.

Keep [ADR 0012](0012-shaped-text.md) in force. Disable implicit system
font loading in the text engine even when Cargo enables the system feature
through another dependency. The renderer must be able to resolve every
shaped run from the registered stack. Prefer color-capable faces for
emoji presentation, preserve text presentation and account for bitmap ink.

Exercise both renderers with a pinned subset. Probe installed Ubuntu fonts
separately. Headless runs and embedded targets keep explicit fonts.
