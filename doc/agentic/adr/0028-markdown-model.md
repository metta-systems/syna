# ADR 0028 — Markdown document model and dialect

Accepted on 2026-12-17 for [phase 22](../plan/22-layout-containers.md), extending [ADR 0025](0025-markdown-demo.md).

## Decision

Keep parsing and source mapping in a portable `syna-markdown` crate. Use `examples/markdown-window-ecs` for the native application. A separate model lets the reader, future editor and headless tests share source interpretation without window dependencies.

Use CommonMark with tables, task lists, strikethrough and footnotes enabled in `pulldown-cmark`. Strict CommonMark would leave those constructs as ordinary text. Preserve original UTF-8 bytes and parser offsets so presentation changes do not rewrite the document.

## Consequences

Test block and inline source ranges for each extension, including footnote references and definitions. Distinguish parsing support from interactive editing. Keep the choice of editable storage and syntax reveal behavior open for phase 23. This decision leaves layout dispatch open.
