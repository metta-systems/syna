# ADR 0069 — Defer Markdown parser replacement

Accepted 2026-12-20 during [phase 35](../plan/35-resource-optimization.md).

Keep Ropey and pulldown-cmark for now. Defer the proposed parser comparison and use the new editor’s pure-Rust Tree-sitter replacement once ready. Use tree-sitter-md as a design reference for chunked input and incremental syntax tree reuse. This avoids introducing a second parser integration ahead of the shared editor engine.

Track the [integration and verification work](../future-plan.md#incremental-markdown-parsing) separately from the active performance budgets.
