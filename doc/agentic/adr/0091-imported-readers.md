# ADR 0091 — Imported Markdown readers

Accepted 2026-12-22 for [41.4](../plan/41-ui-importers.md#414--reader-parity-and-delivery).
Extends [0090](0090-ui-importers.md) under the [reader contract](0048-markdown-applications.md).

1. **1A.** Keep responsive layout and typed expressions in QML. Support explicit
   component mappings, conditional values, keyed Repeater delegates and
   navigation signals with an integer argument. Computing these in Rust
   would exercise less of QML.
2. **2A.** Keep the XML widget hierarchies editable in stock tools. Use
   Rust mappings for named placeholders, responsive properties, repeated
   rows and conditional children. Custom widget plugins would complicate
   independent validation.
3. **3A.** Use one GtkBuilder package with separate GTK 3 and GTK 4 sources
   to avoid duplicating application code. Test both in runtime and generated
   modes. Qt Designer and QML each have their own package.

All readers use the shared registry and headless comparison. Preserve the
document, selection and focus on valid changes and rejected reloads.
