# Phase 33 — Styling and motion authoring

Implemented 2026-12-19 · [ADR 0065](../adr/0065-style-authoring.md) · [Previous phase](32.6-markdown-migration.md) · [Typed themes](../adr/0031-styling-and-themes.md) · [Motion](../adr/0032-declarative-motion.md) · [Diagnostics](../adr/0056-development-diagnostics.md)

Offer CSS as an optional input to the existing typed styling and motion systems. Keep Rust-only themes and applications independent of CSS parsing.

## Implementation

- [Typed sheets](../../../crates/syna-style/src/lib.rs) resolve theme rules, scoped overrides and local declarations. [CSS and optional SCSS](../../../crates/syna-style-css/src/lib.rs) compile before installation. See the [authoring guide](../../declarative-ui.md#style-a-group).
- Buttons own their label and face. One rule can control the whole [toolbar](../../../examples/declarative/ui/toolbar.syna). The application-owned avatar maps its own colors. Additional components must map their supported properties explicitly.
- Keep named presentation states in [33.1](33.1-named-states.md) and file watching in phase 34.

## Verification

[Integration tests](../../../examples/declarative/src/tests/styling.rs) compare nested markup, Rust and SCSS timings, late mounts, binding precedence, reflow, token replacement, interruption, reduced motion and teardown. [Toolbar tests](../../../examples/declarative/src/tests.rs) exercise invalid edits and generated/runtime parity.

Run `cargo test --release --locked -p declarative style_cost -- --ignored --nocapture`. Apple M3, working copy based on d3722ee9, 100 buttons, 16 class rules versus no sheet. Each case warms up for 20 updates and measures 200 updates with reduced motion. Values are UI microseconds, p50 / p95 / p99.

| Enabled flags toggled | No sheet | With sheet |
|---|---|---|
| 0 | 0.167 / 0.209 / 0.209 | 0.167 / 0.209 / 0.209 |
| 1 | 65 / 67 / 69 | 117 / 120 / 124 |
| 100 | 378 / 397 / 446 | 444 / 457 / 492 |

Both isolated runs stayed below 0.54 ms at p99. Concurrent workspace builds produced spikes above 8.33 ms in both configurations. These measurements exclude stylesheet compilation, active animation, GPU completion and presentation. Startup, memory and binary-size deltas against the previous revision remain unmeasured.
