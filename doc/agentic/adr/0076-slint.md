# ADR 0076 — Slint import and delivery

Accepted 2026-12-20 for [phase 36](../plan/36-slint-importer.md).

- **1C** — Maintain a focused parser in `syna-ui-slint` (renamed by [ADR 0090](0090-ui-importers.md)). Check positive examples independently with upstream Slint tooling. Lower to the existing source description and use Syna validation and mounting. This limits dependencies but requires documenting the supported subset.
- **2A** — Use ordinary Slint syntax. Resolve custom controls through explicit imports and typed Syna component registrations. Keep the Markdown composition and interaction declarations in a separate app under [ADR 0047](0047-declarative-composition.md).
- **3C** — Support runtime loading, generated Rust and keyed development reload through `just dev`. Keep parser and development tooling out of generated production builds.

Using the upstream compiler directly would expand syntax coverage and couple the importer to its internal representation. Adding Syna syntax to Slint would prevent independent fixture checks. A generated-only path would lose direct editing during development. The [comparison results](../plan/36-slint-importer.md) track the cost of the selected paths.
