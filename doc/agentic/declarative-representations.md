# Declarative UI representations

[Phase 32](implementation-plan.md#32-declarative-composition-and-identity) · [Language decision](adr/0038-declarative-language.md)

**Implemented direction.** [ADR 0047](adr/0047-declarative-composition.md) selects runtime loading and Rust generation for [Syna markup](../declarative-ui.md). Use a typed component tree modeled on Slint’s object tree as a private compiler representation. Prove it with a second producer before promising a shared public format. Keep the mounted UI in the existing ECS.

## What fits where?

| Candidate | What to reuse | Cost for Syna |
| --- | --- | --- |
| [KDL v2](https://kdl.dev/spec/) and [Rust KDL nodes](https://docs.rs/kdl/latest/kdl/struct.KdlNode.html) | Nested nodes, named properties, annotations and source spans. Strongest parser reuse candidate. | Syna must define types, binding expressions, commands and identity. Native expressions outside KDL values require different grammar. |
| [Slint object tree](https://docs.rs/i-slint-compiler/latest/i_slint_compiler/object_tree/struct.Element.html) | Closest semantic model. Elements carry types, children, bindings, repeaters, states and transitions. | [Internal compiler API](https://docs.rs/crate/i-slint-compiler/latest) tied to Slint types and passes. Borrow the concepts and keep the compiler dependency out of the runtime. |
| [Dioxus Template](https://docs.rs/dioxus-core/latest/dioxus_core/struct.Template.html) | Static structure with paths to dynamic nodes and attributes. Useful for repeated rows and generated Rust. | Paths change on reorder. They locate slots within a template and cannot identify surviving editor state across template edits. |
| [QML bindings](https://doc.qt.io/qt-6/qml-qtqml-binding.html) | A reference for automatic dependencies and conditional bindings. | Adopting Qt objects and JavaScript would duplicate Syna’s existing property and command machinery. |
| [A2UI component graph](https://a2ui.org/concepts/components/) | Flat IDs and child references suit incremental updates from an external producer. | An adapter must validate references, permitted components, properties and commands. The graph alone does not define local component behavior. |

## Syntax experiment

**A. Alternative considered.** Strict KDL uses annotations to identify strings that need further parsing.

```kdl
toolbar {
    label text=(bind)"document.title"
    button text=(tr)"Save" enabled=(bind)"document.dirty" on-click=(command)"save"
}
```

**B. [Accepted direction](adr/0041-native-expressions.md).** Keep the node structure and parse expressions directly. The punctuation below is illustrative.

```text
toolbar {
    label text=document.title
    button text=tr("Save") enabled=document.dirty {
        on click => save()
    }
}
```

Changing the title or dirty flag updates the corresponding property. Activating the button dispatches the save command. Check error locations, editor completion, formatting and Fluent extraction. The [extractor](../../crates/syna-l10n-macros/src/main.rs) reads both Rust tokens and Syna descriptions. They share source strings, context and catalog identifiers.

## Minimum shared representation

1. Preserve the source tree and spans for diagnostics. Resolve component names, property types, placement, expressions and command signatures before changing a world.
2. Keep ordered child declarations, optional instance keys, typed assignments and their source locations. Distinguish literal, binding, reset and absence. Reuse [typed properties](adr/0007-typed-properties.md) and [layout-specific placement](adr/0029-independent-layouts.md). A grid cell belongs to the child and does not change its widget type.
3. At mount time resolve stable names to registered descriptors. [PropertyId](../../crates/syna-world/src/property/descriptor.rs) contains a process-local type ID. Keep that ID and live entity handles out of saved descriptions.
4. For reload, match compatible component types by key within their parent. A repeated row uses a data key. A declaration name identifies a slot in the template. Reject duplicate sibling keys before applying edits. Preserve compatible editor state and dispose removed bindings and animation owners.

**Proof before generalizing.** Build a toolbar and two keyed editors from both the language and a small Rust fixture. Swap their order, change a binding and remove one editor. Compare commands, focus, selection, semantic trees and pixels. A failed edit must retain the previous working screen and identify the offending source range. Add an importer only after identifying which concepts actually need to be shared.
