# Importing Slint layouts

Syna imports a subset of Slint into the same [document model](../crates/syna-syntax/src/lib.rs) used by [Syna markup](declarative-ui.md). The host supplies state, commands, layout algorithms, rendering and accessibility. An imported button uses Syna’s theme and motion policy.

## Run the reader

```sh
just dev markdown-window-slint --inspect
cargo run -p markdown-window-slint --no-default-features --features desktop,runtime
cargo run -p markdown-window-slint --release --no-default-features --features desktop,generated
just markdown-compare
```

Edit [reader.slint](../examples/markdown-window-slint/src/reader.slint) during development. Change the outline width from 224 to 180 while editing text. The editor keeps its draft, selection and identity. An invalid handler leaves the last working screen mounted. Fix it and save to retry. Set `SYNA_READER` to watch another file. The default build includes both paths and prefers generated Rust unless the variable is set.

## Connect a component

Start with the [toolbar](../examples/declarative/ui/toolbar.slint) and [input mappings](../examples/declarative/toolbar_import.rs).

1. Create a `syna_ui_slint::Importer` or enable the umbrella crate’s `slint` feature and use `syna::slint::Importer`. Bind an input with `importer.input("document-title", "string", Expr::Reference("document.title".into()))`. Unmapped inputs keep their declared names.
2. Allow custom imports by their exact module and exported name. For example, `importer.component("controls.slint", "MarkdownView", "markdown-view")` maps to the registered Syna component. Use `record` for collection row types. The [interface file](../examples/markdown-window-slint/src/controls.slint) lets upstream tools type-check the source. Syna uses the [explicit mappings](../examples/markdown-window-slint/src/frontend.rs) and never loads imported code. Reload watches the entry layout. Changes to Rust mappings follow the Rust rebuild path.
3. Call `importer.parse(file, source)`. Register the mapped components, inputs, collections and commands with `syna_declarative::Registry`. Mount or reconcile the returned document. Diagnostics refer to the original Slint file.
4. For generation, put the importer and `syna-syntax/parser` in build dependencies and call `generate_rust` and `generate_accessors` as in the [build script](../examples/markdown-window-slint/build.rs). Disable default features and select `generated` to ship without a runtime parser.

## Compatibility boundary

| Slint source | Syna behavior |
|---|---|
| One exported Window with one child | The host owns the window. The child becomes the root layout. |
| HorizontalLayout, VerticalLayout, Text, imported Button, LineEdit, TextEdit | Row, column, label, button and single-line or multiline text field |
| Named elements, `if`, `for` | IDs become stable keys. Hyphens and underscores normalize to hyphens. Repeated rows require an `id` field. |
| Typed inputs and private properties | Declare before use. Private values become local bindings for child elements. |
| Strings, booleans, numbers, px, comparisons, ternaries, `@tr` with optional context | The reader supplies Fluent messages with arguments through mapped inputs. |
| `clicked => { root.save(); }` | Dispatch one registered command. A single integer callback argument can carry a row ID. |
| Imported Tracks and Absolute | Track arrays use numbers for fixed sizes and percentages as relative weights. Positioning maps to Syna layout properties. |

General Slint modules, arbitrary expressions, two-way bindings, imperative statements, states, animations, and native Slint rendering are outside this subset. The importer validates mapped input declarations and Syna checks target contracts. Run upstream validation separately for Slint language and type rules.

Install `cargo install slint-compiler --version 1.19.1 --locked` once for `just slint-check`. This checks both fixtures independently. Normal builds and tests require no Slint installation.
