# ADR 0030 — Reusable Markdown view and contextual source editing

Accepted for [phase 23](../plan/23-custom-components.md) on 2026-12-17. Extends [component ownership](0022-accessible-list.md), [editing](0024-editor-commands.md) and [the document model](0028-markdown-model.md).

1. **A.** Mount a `syna-markdown-view` component under a caller-supplied parent. The application owns the window, outline, clipboard, accessibility adapter and renderer. The component owns its subtree, document and interaction state. Toolkit adapters remain free to define their own widget interfaces.
2. **B.** Use Ropey for edits and shared snapshots. Keep public source positions in UTF-8 bytes and convert to character indices at rope mutation boundaries. The parser needs contiguous input, so measure snapshot materialization and parsing as part of typing. Preserve unchanged source, including line endings.
3. **B.** Reveal Markdown syntax at the inline construct containing the caret and relevant block delimiters. Keep adjacent inline constructs rendered. Exercise block splitting, merging, distant references and source selection across recycled rows. A whole-block source editor would skip these interactions.

The document uses shared editing commands with application-defined key bindings. Changing modes leaves history and bytes intact. File persistence remains a host responsibility.

[ADR 0035](0035-accessibility.md) revises accessibility ownership for phase 27. Syna supplies the shared backend and component semantics. Applications retain window integration and command policy.
