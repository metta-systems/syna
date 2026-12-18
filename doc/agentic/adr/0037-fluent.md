# ADR 0037 — Source-keyed Fluent messages

Accepted 2026-12-18 for [phase 28](../plan/28-localization.md). Completes the message model left open in [ADR 0036](0036-localization.md).

## Decision

**1D.** Use full Fluent semantics with the original source string and optional semantic context as the application key within a catalog domain. Developers should never have to invent message identifiers. Keep arguments, translator comments and source locations out of the key.

[Gettext alone](../localization-research.md) would constrain translator-controlled grammar. Conventional Fluent IDs would bring the maintenance cost of symbolic keys into application code. Preserve Fluent terms, references, attributes, functions and nested selectors, including selectors using variables absent from the source sentence.

**C.** Support Rust shorthand with implicit variable capture, named arguments and count variants alongside explicit raw Fluent patterns. Both forms use the same evaluator. Keep the procedural macro in the required compiler-side companion crate and re-export it through Syna.

## Consequences

Fluent resources need identifiers for references. Keep the mapping internal and validate it for collisions. Report incompatible argument or attribute contracts for the same key with both call sites. Preserve a usable source-language fallback. Treat source edits as translation review events.

Both storage paths from ADR 0036 must retain Fluent semantics. Ordinary gettext strings remain useful for simple messages. Complex Fluent entries need an explicit encoding. A plain MO reader cannot evaluate them. Verify the encoding and evaluator independently. The [phase plan](../plan/28-localization.md) records the implementation and remaining checks.
