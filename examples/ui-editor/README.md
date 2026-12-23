# Syna UI Editor

Run from the workspace root.

```sh
cargo run -p ui-editor
cargo run -p ui-editor -- examples/declarative/ui/toolbar-gtk4.ui
cargo run -p ui-editor -- --blink-caret examples/markdown-window-slint/src/reader.slint
```

Choose **New** to start a Syna, QML, Slint, Qt Designer, GTK 3 or GTK 4
document. **Open** detects the markup from the extension. For `.ui` it
checks the XML root and GtkBuilder’s `requires` declaration. An ambiguous
interface needs an explicit GTK version.

Edit the left pane and check the rendered layout on the right. A diagnostic
in the footer identifies invalid markup. The last successful preview stays
visible while you fix it. Use Ctrl or Command with N, O, S and Shift+S for
New, Open, Save and Save as. Save writes the source even while the preview
is paused.

The insertion caret uses the text color and stays steady by default.
Select **Blink caret** or start with `--blink-caret` for a 500 ms interval.
Typing and caret movement restart the visible interval.

## Test data

- Select **Lorem ipsum** for a label, button or text field. Enter a byte
  count or use the step buttons. Clear the checkbox to restore the original.
- Change **items** to populate a repeated template, including zero rows.
  A text override inside the template applies to every generated row.
- Page through longer sets of controls with the arrows next to **Test data**.
  Hover over a name for its path. Scroll the preview to see overflowing rows.

The generator uses ASCII for exact byte counts. It caps each field at
16,384 bytes and each list at 500 items, with an overall budget of 1 MiB
of generated text and 4,096 elements. Test data stays in memory.

## Preview scope

The editor uses the [existing importers](../../doc/ui-importers.md) and
Syna's standard component registry. Application callbacks are inactive.
The six Markdown reader layouts use the readers' shared importer mappings,
the bundled [sample document](../markdown-common/sample.md) and a live
Markdown view. Toolbar and outline actions appear as standard buttons.
Preview width drives the responsive layout. Other application-specific
components require registration before they can render.

Run the interaction tests and capture the split view, test data, menu
and invalid-source recovery under `target/ui-editor/`.

```sh
cargo test -p ui-editor
cargo run -p ui-editor --no-default-features --features headless -- --headless examples/ui-editor/editor.kdl
cargo run -p ui-editor --no-default-features --features headless -- examples/markdown-window-slint/src/reader.slint --blink-caret --headless examples/ui-editor/reader.kdl --output target/ui-editor/slint
```
