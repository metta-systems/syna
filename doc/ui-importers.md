# Importing UI descriptions

[Edit and preview markup with test data](../examples/ui-editor/README.md)

Choose one frontend. Each importer returns a `syna_syntax::Document` for the
same registry and ECS mounting path used by Syna markup. The parsers consume
strings. They do not load external components or run toolkit code.

| Input | Rust crate | Optional `syna` feature and module | Example |
|---|---|---|---|
| Qt Designer XML | `syna-ui-qtdesigner` | `qtdesigner` | [Toolbar](../examples/declarative/ui/toolbar.ui) |
| GtkBuilder XML | `syna-ui-gtkbuilder` | `gtkbuilder` | [Glade GTK 3](../examples/declarative/ui/toolbar-gtk3.ui), [GTK 4](../examples/declarative/ui/toolbar-gtk4.ui) |
| Qt Quick | `syna-ui-qml` | `qml` | [Toolbar](../examples/declarative/ui/toolbar.qml) |
| Slint | `syna-ui-slint` | `slint` | [Slint guide](slint.md) |

## Connect the application

For either XML format, bind the Designer object name or GtkBuilder ID to
ports and commands registered by the application.

```rust
use syna_ui_qtdesigner::{Binding, Importer};

let mut importer = Importer::default();
importer.bind("title", Binding::Text("document.title".into()));
importer.bind("save", Binding::Enabled("document.dirty".into()));
importer.bind("save", Binding::Clicked("save".into()));
let document = importer.parse("ui/toolbar.ui", source)?;
```

Bindings override static defaults. Duplicate bindings, unknown objects and
incompatible controls fail import. The registry checks the actual input
types and resolves commands when mounting. Nested object names become
keys. Preserve them across edits to retain field state.

For QML, declare properties and signals before their use, then supply
[typed mappings in Rust](../examples/declarative/toolbar_import.rs).

```rust
use syna_ui_qml::{Importer, Kind};

let mut importer = Importer::default();
importer.input("documentTitle", Kind::String, "document.title");
importer.input("documentDirty", Kind::Bool, "document.dirty");
importer.signal("saveDocument", "save");
let document = importer.parse("ui/toolbar.qml", source)?;
```

At runtime, pass the document to `Registry::mount`. For generated builds,
keep the importer in build dependencies and call
[`syna_syntax::generate_rust`](../examples/declarative/build.rs) with the
`parser` feature enabled. Include the generated expression in the application.
Use the same validation and reconciliation path in both modes.

## Supported toolbar subset

- **Designer** accepts a single QWidget containing a horizontal or vertical
  box layout, nested layouts, QLabel, QPushButton, QLineEdit and QPlainTextEdit.
  Editor dimensions require matching minimum and maximum sizes. String
  comments provide translation context. Use `notr="true"` for literal text.
  Root window properties, custom widgets and embedded connections are outside
  this subset.
- **GtkBuilder** requires one version declaration and one object. GtkBox,
  GtkLabel, GtkButton, GtkEntry and GtkTextView map to Syna controls. Use the
  GTK 3 internal AtkObject or GTK 4 accessibility label for field names.
  Width and height requests map to editor dimensions. Child packing,
  embedded signals and general GTK size negotiation are unsupported.
- **QML** uses unversioned QtQuick, Controls and Layouts imports. RowLayout,
  ColumnLayout, Label, Button, TextField and TextArea support the properties
  in the example. Use required string and bool properties, unescaped
  double-quoted strings, `qsTr` and direct zero-argument signal calls.
  The importer does not execute JavaScript. See the reader subset below for supported delegates and expressions.

## Run the Markdown readers

Each reader uses the shared Syna Markdown view and command model. The same
`.ui` extension can mean [Qt Designer](https://doc.qt.io/qt-6/designer-using-a-ui-file.html)
or [GtkBuilder](https://docs.gtk.org/gtk4/getting_started.html). Select the importer
explicitly. Designer XML starts with `<ui>` and GtkBuilder with `<interface>`.

| Command | Source |
|---|---|
| `cargo run -p markdown-window-qtdesigner` | [Qt Designer](../examples/markdown-window-qtdesigner/src/reader.ui) |
| `cargo run -p markdown-window-gtkbuilder` | [GTK 4](../examples/markdown-window-gtkbuilder/src/reader-gtk4.ui) |
| `cargo run -p markdown-window-gtkbuilder --features gtk3` | [GTK 3](../examples/markdown-window-gtkbuilder/src/reader-gtk3.ui) |
| `cargo run -p markdown-window-qml` | [QML](../examples/markdown-window-qml/src/reader.qml) |

Use `--no-default-features --features desktop,generated` to ship without
runtime parsing. Replace `generated` with `runtime` to read source at startup.
Append `,gtk3` to either feature list for the older GtkBuilder dialect.
For live edits run `just dev markdown-window-qml --inspect`, or substitute an
XML package. To watch the GTK 3 form from the repository root, run

```sh
SYNA_READER="$PWD/examples/markdown-window-gtkbuilder/src/reader-gtk3.ui" just dev markdown-window-gtkbuilder
```

### XML placeholders

Both forms use ordinary widgets. Their [Rust bindings](../examples/markdown-common/declarative/xml_ports.rs)
share the same named placeholders. For example, the `document` label
provides a location and stable identity for the registered Markdown view.

```rust
importer.bind("document", Binding::Component("markdown-view".into()));
importer.bind("document", Binding::Property(
    "source".into(), Expr::Reference("initial.source".into()),
));
```

`Component` retains the placeholder's properties and children. Choose
compatible defaults. `Property` overrides one property checked at mounting.
`When` conditionally mounts a subtree. `Repeat` uses the row key expression
instead of the placeholder ID. Keep the document outside conditional branches.
Designer previews show the placeholders. Syna applies the responsive tracks,
absolute placement and application bindings. Edit the Theme label to try live
reload. Changes to Rust mappings require a rebuild.

### QML expressions

The [reader frontend](../examples/markdown-window-qml/src/frontend.rs)
registers types, property names, root inputs and signals. The local
[controls](../examples/markdown-window-qml/src/controls/) provide type
information for Qt tooling. Syna resolves only registered names and does
not load QML code from disk during import.

- Declare required inputs and readonly values before use. Reference them
  through the root ID. Numeric comparisons, boolean negation, conditional
  values and track arrays with `"1fr"` are supported.
- Use `Loader` with `active` followed by `sourceComponent` for conditional
  mounting. Use `Repeater` with `model` followed by one inline `delegate`.
  Declare `required property var modelData` first in the delegate. Nested
  repeaters are unsupported.
- The collection supplies stable `modelData.id` keys. Map a one-argument
  integer signal with `id_signal` to route that identifier to a typed
  command. Other row fields in this subset are text.
- Try changing the outline width from 224 to 180 while editing. An invalid
  signal call leaves the last working document mounted.

## Check the files

Run `just ui-check` with `uic`, `qmllint`, `gtk-builder-tool` and
`gtk4-builder-tool` on PATH. This checks both toolbars and readers. Pass alternate executable paths in that order.
Run `cargo test -p declarative import` for ECS parity, diagnostics and
reconciliation. Toolkit validation checks the source language. Syna tests
check the supported mappings and rendering against the imperative toolbar.
