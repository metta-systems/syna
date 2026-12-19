# Phase 32 — Declarative composition and stable identity

[Host plan](../implementation-plan.md#32-declarative-composition-and-identity) · [Language](../adr/0038-declarative-language.md) · [Expressions](../adr/0041-native-expressions.md) · [Component authoring](31.1-shared-editing.md)

## First authoring example

Example `.syna` source, extending the [toolbar experiment](../declarative-representations.md#syntax-experiment).

```text
column {
    row key="toolbar" {
        label text=document.title
        button text=tr("Save") enabled=document.dirty {
            on click => save()
        }
    }
    text-field key="subject" name=tr("Subject")
    text-field key="notes" name=tr("Notes") multiline=true
}
```

The host supplies typed signals and a command. Assigning the dirty flag must never invoke Save. Only activation of an enabled button can invoke it.

## Decisions

[ADR 0047](../adr/0047-declarative-composition.md) selects runtime loading and Rust generation, open registration and explicit keys for stateful and repeated nodes. See the [authoring guide](../../declarative-ui.md) for executable examples.

## Implementation and checks

1. Parse nodes, literals, property references, translation calls and event handlers with UTF-8 source spans. Reject invalid syntax, unknown properties, mismatched types, unknown commands and side effects in bindings. Show the offending file, line, column and range.
2. Resolve names against host declarations before modifying the world. Feed source strings and semantic tags into the existing Fluent catalog pipeline. Test a translated caption. Keep expression evaluation separate from command dispatch.
3. Mount into a caller-supplied parent using public Syna APIs. Map row and column to Flex. Exercise a Grid child placement through [attached properties](../adr/0029-independent-layouts.md). Use an existing [animation declaration](../adr/0032-declarative-motion.md) and verify reduced motion. Keep native services in the host.
4. Match compatible siblings by key and component type. Use [World::reparent](../../../crates/syna-world/src/hierarchy/mod.rs) to reorder surviving roots. Preserve drafts, focus, selection and undo. Remove subscriptions and action routes on deletion. Check replacement by an incompatible type, stale events, identical keys in different parents and invalid edits that leave the prior screen intact.
5. Build an independent imperative reference. Compare layout, CPU pixels, portable semantics and command traces before and after mutations. Verify app-defined component reuse without compiler changes through registration. Run [workspace validation](README.md#validation-across-phases), extraction checks and headless replays.

File watching and automatic reload belong to phase 34. This phase applies explicit in-memory updates.


## Evidence

- [Syntax and Rust generation](../../../crates/syna-syntax/src/parser.rs) preserve source locations. The [extractor](../../../crates/syna-l10n-macros/src/main.rs) checks the toolbar's translation keys against equivalent Rust.
- [Declarative tests](../../../examples/declarative/src/tests.rs) compare descriptions, geometry, CPU pixels, portable accessibility and Save dispatch. Separate traces cover insertion, reordering, removal, invalid edits, parent-local keys, rebinding, custom Avatar placement and reduced motion.
- Production builds can omit the parser. Build-time generation checks syntax and emits constructors. Host-specific validation happens before mounting. See [Markdown comparison](32.1-markdown-comparison.md) for the next application-scale exercise.

Completed 2026-12-19. Build, formatting, default and all-feature Clippy passed. The final workspace run passed 247 tests plus the paint-damage test run separately by `just l10n`. The release accessibility benchmark remained ignored. All four `just headless` scripts passed twice. Runtime-only and generated-only toolbar tests passed independently. Cargo's normal dependency graph shows the parser feature disabled in the generated-only build.
