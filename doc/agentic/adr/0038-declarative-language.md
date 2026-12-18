# ADR 0038 — Syna declarative language first

Accepted 2026-12-18 for [phase 32](../implementation-plan.md#32-declarative-composition-and-identity).

**1C.** Design a Syna language inspired by KDL’s node structure and Slint’s declarative properties. Start with authoring examples and diagnostics. Keep direct Slint compatibility and Rust macros as possible later frontends.

The alternatives were a common representation first (1A) or Rust macros first (1B). The language must respect [independent layouts](0029-independent-layouts.md), [typed motion](0032-declarative-motion.md) and existing component behavior. Compare equivalent Rust and declarative screens, including keyed edits and focus preservation.

The [representation study](../declarative-representations.md) evaluates 1A as an implementation option. [ADR 0041](0041-native-expressions.md) selects native expressions. Detailed grammar, parser implementation, intermediate representation and public APIs remain open.
