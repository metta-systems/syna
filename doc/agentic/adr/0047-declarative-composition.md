# 0047 — Declarative loading, extensions and identity

Accepted 2026-12-19 · [Phase 32](../plan/32-declarative-composition.md) · [Language](0038-declarative-language.md) · [Expressions](0041-native-expressions.md)

1. **1A, with both delivery paths.** Applications can parse files at runtime, generate Rust at build time or use both. Keep syntax and diagnostics in `syna-syntax`. Share validation and mounting in `syna-declarative`. Generated Rust constructs the description without reparsing text. The resolved component plan stays private.
2. **2A.** Applications register their own components with typed properties and lifecycle callbacks. Built-ins alone would exclude application-defined controls.
3. **3A.** Stateful and repeated siblings require explicit keys. Compatible keys retain state within their parent. Static unkeyed content uses positional slots. Reject duplicate keys before mutation.

## Markdown comparison suite

Keep the plain ECS Markdown application as the reference. As each adapter becomes usable, add a separate executable for Syna markup, QML, Slint, Flutter-style traits and each subsequent supported approach. Compare the same features and input traces. Share only toolkit-independent code. A frontend must author its own composition and interaction wiring. See the [comparison plan](../future-plan.md#markdown-adapter-comparison).
