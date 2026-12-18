# ADR 0036 — Localization backends and host languages

Accepted 2026-12-18 for [phase 28](../plan/28-localization.md). [ADR 0037](0037-fluent.md) resolves the message model.

## Decision

**2A+B.** Put scoped locale resolution and ICU4X formatting in `syna-l10n`, exposed through `syna::l10n`. Support both GNU MO catalogs compiled from PO files and optional direct Rust lookup tables for single-binary builds and future `no_std` targets. Applications may use either independently.

**3.** Exercise English, Spanish, Tamil, Arabic and Hebrew in the host demo.

## Consequences

MO alone would require a catalog reader on every target. Tables alone would require rebuilding the application to update translations. Run shared fixtures against both paths and verify the table path without the MO reader. Check formatting dependencies separately before claiming end-to-end `no_std` support.

Cover Spanish disambiguation, Tamil shaping and fallback, Arabic plural forms and mixed-direction Hebrew and Arabic text. The [message model](../localization-research.md) must account for MO interoperability. Rich Fluent expressions would need a separate representation or evaluator.
