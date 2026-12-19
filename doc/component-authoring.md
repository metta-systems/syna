# Authoring a Syna component

Start in an application module with the public `syna` facade. A component can
compose existing controls or use lower-level APIs directly. Give the caller a root
entity for placement and keep instance state in a Rust value. The ECS owns the
subtree and property bindings. Extract a crate when another app needs the code.

## Compose an application component

[Chat's animated avatar](../examples/common/avatar.rs) combines a
container and a label. Its caller supplies the name, color and timing. The avatar
selects the first grapheme, samples the host frame and updates paint properties.
The chat row decides when selection restarts the animation. No message key, list
or window is required inside the avatar.

Its [chat test](../examples/list-window/src/chat/avatar.rs) places one instance in a Flex rail and another in an Absolute panel.
Each parent attaches its own placement to the returned root. Removing the rail
also removes its avatar. Only the surviving instance receives the next frame. The [declarative example](declarative-ui.md) registers the same component in its own application.

## Mount and update a field

The host supplies a text engine, clipboard and command policy. For this example add
`syna-text-field` alongside `syna`. The test uses the `headless` feature for its clipboard.

Here the parent uses absolute placement. Pass the same viewport size to the field
when resizing. Commit layout before requesting focus.

```rust
use core::time::Duration;
use syna::{a11y::Window, edit::{Edit, Lines}, prelude::*};
use syna_text_field::TextField;
# use std::sync::Arc;
# let mut ui = Ui::default();
# ui.layout.set_text(syna::text::Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024*1024).unwrap(), 1.);
# let mut clipboard = syna::headless::MemoryClipboard::default();
let parent = ui.container(Absolute::default());
let size = Size { width: 240., height: 80. };
let viewport = Rect { size, ..Default::default() };
let mut notes = TextField::mount(
    &mut ui, parent, tr!("Notes"), "", Lines::Multiple, size,
).unwrap();
ui.world.set(notes.root(), Attached::<AbsolutePlacement>::VALUE, AbsolutePlacement {
    width: Some(size.width), height: Some(size.height), ..Default::default()
}).unwrap();
ui.world.set(notes.root(), Theme::TEXT, 0x223344ff).unwrap();
ui.update(viewport, Duration::ZERO).unwrap();
assert!(notes.focus(&mut ui));
notes.command(&mut ui, Command::Custom(Edit::Insert("Hello".into())), &mut clipboard);
notes.update(&mut ui, size);
ui.update(viewport, Duration::ZERO).unwrap();
let mut window = Window::default();
ui.accessibility(&mut window, "Notebook", notes.accessibility(&ui));
assert_eq!(notes.editor().text(), "Hello");
notes.unmount(&mut ui);
ui.update(viewport, Duration::ZERO).unwrap();
ui.accessibility(&mut window, "Notebook", []);
```

## Route events and publish semantics

Map Enter to commit or newline in the host. Forward pointer events to `point`,
composition to `preedit` and `commit_ime`, and wheel deltas to `scroll`. Use
`caret` for the native IME candidate window. Call `update` before each UI commit,
then publish all live providers together. Route portable requests through
`accessible_request`. Keep native adapters in the host.

The text color override applies only to this instance. Panel color, scale and
the localized accessible name still follow ancestors. Include translation sources
in catalog extraction.

## Choose a lifetime

[Markdown Find](../examples/markdown-window-ecs/src/reader/find.rs) owns a mounted
single-line field. The document retains block layout and source mapping.
[Chat](../examples/list-window/src/chat/editing.rs) keeps a draft with
`TextField::new` and calls `present` when its row returns. Keep row identity and
scrolling with the list. Never retain a recycled label as the draft's identity.

Run `cargo test -p syna-text-field` to exercise this example and the
[two-instance tests](../crates/syna-text-field/tests/fields.rs). Remove each
instance first in turn, inspect subscriptions and reject actions for old roots.

## Build a specialized editor

Use `syna::edit::Editor` for a plain draft. When an application already owns storage,
resolve commands against a borrowed source snapshot. This example applies a
replacement to a custom draft and records one undo unit.

```rust
use syna::{edit::{Change, Edit, History, Selection}, prelude::Command};
# let mut clipboard = syna::headless::MemoryClipboard::default();
let mut source = String::from("Title");
let mut selection = Selection::default();
let mut history = History::default();
let operation = Command::Custom(Edit::Insert("# ".into()));
if let Ok(Change::Replace { range, text }) =
    selection.resolve(&source, operation, &mut clipboard)
{
    history.record((source.clone(), selection));
    let end = range.start + text.len();
    source.replace_range(range, &text);
    selection = Selection::after_splice(&source, end);
}
assert_eq!(source, "# Title");
assert_eq!(selection.focus.byte, 2);
let mut snapshot = (source, selection);
assert!(history.undo(&mut snapshot));
assert_eq!(snapshot.0, "Title");
```

Gate mutations on focus, read-only state and active IME composition. Handle
`Change::Select`, undo and redo alongside replacements. An immediate outcome
such as clipboard failure leaves storage untouched. Keep `Composition` transient
and record only committed text. Map visual hits into source bytes before calling
`Selection::point`.

[MarkdownView](../crates/syna-markdown-view/src/editing.rs) stores a Rope,
selection and word count in each snapshot. Its projection handles inline syntax,
tables and movement across blocks. The [shared edit test](../crates/syna-markdown-view/tests/shared_editing.rs)
compares the document with a multiline field after each operation.
