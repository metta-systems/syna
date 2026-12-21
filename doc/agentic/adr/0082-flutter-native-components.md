# ADR 0082 — Native components in the Flutter adapter

Accepted 2026-12-21 for [37.3](../plan/37-flutter-catalog.md#373--cross-adapter-checks-and-gap-report).
Extends [0048](0048-markdown-applications.md) and [0080](0080-flutter-authoring.md).

**1A.** Use a generic [Component](../../../crates/syna-flutters/src/native.rs).
Supply the mount function and the existing owner’s unmount method. The adapter retains the
instance by parent, key and concrete type, registers its existing capabilities with Syna
services and unmounts it while its entity is live. A dedicated wrapper per component would
duplicate lifecycle management. Mount arguments initialize an instance once. Change live
data through the retained component or its bindings.

**2A.** Expose Syna layout algorithms through `Layout<L>`. The compiler checks each
placement against `L::Item`. The adapter writes the usual attached property on the child.
This permits application-defined algorithms and avoids a second layout protocol.
See the [Flutter layout inventory](../../flutter-layouts.md) for missing behaviors.

**3A.** Keep presentation choices and activation in the root StatefulWidget.
MarkdownView retains source, selection, undo, IME and scroll position. MountedField owns
the Find draft. No provider mirrors those values. Compare the independent application
with ECS using the unchanged capture comparator and check component reuse and teardown
in [adapter tests](../../../crates/syna-flutters/tests/tree.rs).
