# ADR 0041 — Native expressions in Syna markup

Accepted 2026-12-18 for [phase 32](../implementation-plan.md#32-declarative-composition-and-identity). This refines [ADR 0038](0038-declarative-language.md).

**Option B.** Keep KDL-like nodes and named properties. Give bindings, translation calls and event handlers their own syntax. In the [toolbar example](../declarative-representations.md#syntax-experiment), changing `document.dirty` updates the button’s enabled state. Only activation invokes `save()`.

Option A used annotated KDL strings. It allowed a standard KDL parser but required a second parsing step inside strings. Native expressions bring the language closer to Slint and let diagnostics identify individual references directly.

Check that an unknown property points to its source range, translation keys reach the existing catalog and evaluating a binding never dispatches a command. The exact grammar, parser, compiler representation and Slint import support remain open.
