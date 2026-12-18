# ADR 0033 — Read-only inspection and a separate live inspector

Accepted 2026-12-18 for [phase 26](../plan/26-developer-tools.md).

1. Expose `syna-inspect` through the optional `syna/inspect` feature. Read the selected world's registered descriptors, graph and committed layout without subscribing, committing or draining journals. Keep property IDs process-local under [ADR 0007](0007-typed-properties.md).
2. Support optional type-specific formatting. Unknown values stay opaque. Text traces omit user content. Application types need no new trait bounds.
3. Put the graphical interface in `syna-live-inspector` with its own Syna world and native window. Keep deterministic text replay independent of this GUI. Correlate UI frames with renderer epochs, and distinguish autonomous samples under [ADR 0032](0032-declarative-motion.md). Bound trace retention.
