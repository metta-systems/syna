# 0046 — Application-defined components and shared editing

Accepted 2026-12-19 · [Phase 31.1](../plan/31.1-shared-editing.md)

The goal of [component authoring](0045-text-field.md) is that applications can compose controls or build their own using public Syna APIs. Reusing an existing field in two hosts alone does not demonstrate this. Keep Markdown Find.

Share editing operations in [syna-edit](../../../crates/syna-edit/src/lib.rs). Resolve edits against borrowed UTF-8 source and retain typed snapshots. This lets a plain field own a String and a document keep a Rope and cached word count. Replacing the document with a multiline field would lose [contextual projection](0030-markdown-view.md). Keep layout, projected navigation and storage updates with each component. Hosts continue to choose [key bindings](0024-editor-commands.md).
