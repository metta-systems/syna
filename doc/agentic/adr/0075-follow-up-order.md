# ADR 0075 — Follow-up phase order

Accepted 2026-12-20 for [phases 36–44](../implementation-plan.md#follow-up-sequence).

Keep Slint first. The user moved Flutter-style widgets, Riverpod-style providers and A2UI directly after Slint, followed by WebAssembly. This puts a second widget model and a browser host ahead of additional importers and Rust macros. Preserve the relative order of the remaining work.

Keep providers separate from the Flutter adapter under [ADR 0039](0039-flutter-adapter.md). The order leaves crate boundaries and compatibility targets open. Compare supported frontends against the [same Markdown reference](../future-plan.md#markdown-adapter-comparison).
