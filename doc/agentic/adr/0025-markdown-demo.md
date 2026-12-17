# ADR 0025 — One Markdown viewer and editor

Accepted on 2026-12-17 for [host phases 20–28](../implementation-plan.md).

## Decision

Use one Markdown application with a read-only viewing mode and a Typora-like inline editing mode. Keep the document rendered while editing and expose Markdown syntax in context. A viewer alone would leave selection mapping, editing and command routing untested.

## Consequences

Preserve the original source across mode changes. Track the correspondence between rendered text and source positions. Reuse [application-defined editor commands](0024-editor-commands.md) so Enter can insert a newline in the document. Keep Markdown interpretation in the application or component layer.

The Markdown dialect, parser, document storage, exact syntax reveal behavior and component API remain open. Decide them before their respective implementation steps.
