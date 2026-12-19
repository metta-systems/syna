# 0065 — Typed styling, CSS and SCSS authoring

Accepted 2026-12-19 · [Phase 33](../plan/33-styling-and-motion.md) · [Themes](0031-styling-and-themes.md) · [Motion](0032-declarative-motion.md)

1. **1A.** Keep typed rules and resolution in `syna-style`. Isolate parsing in `syna-style-css` so imperative applications and toolkit adapters can use the typed path without CSS dependencies.
2. **2B.** Support SCSS directly through optional Grass compilation as well as plain CSS and externally compiled CSS. Validate the resulting CSS against the same supported subset. Keep compilation out of the frame loop and allow builds to omit the Sass compiler.
3. **3A.** Lower CSS transitions and component-local `.syna` animation declarations to common typed timings. Keep the existing Rust path. One owner interpolates each changing property. Respect reduced motion and leave local bindings intact.
4. Resolve each property in descending priority from explicit ECS literal, binding or reset through component-local declarations, matching stylesheet rules by specificity and source order, then component defaults from inherited tokens. Clearing a claim reveals the current lower layer.

## Shared feedback

Keep the existing feedback by default. Put timings and travel in inherited `Style::FEEDBACK` so a theme can change press (80 ms), release (120 ms), enable changes (150 ms) and travel (2 units) together. The [button](../../../crates/syna-widgets/src/lib.rs) selects the applicable timing. It samples fill and offset on the UI thread so hit testing follows motion. Group opacity can run in the scene.

Use a theme sheet for all matching controls and leading `.syna` style rules for a subtree. A type selector covers existing and future buttons without per-instance declarations. Class selectors opt groups in or out. Nested scopes override only declared properties. Local declarations still win over scopes. Zero duration snaps to the target. Reduced motion takes priority throughout.

Keep independent interaction flags for simultaneous hover, focus and press. [Phase 33.1](../plan/33.1-named-states.md) adds named presentation states and transitions between them. Keep behavior such as enabling a command in bindings.
