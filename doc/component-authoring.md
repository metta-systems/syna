# Authoring a Syna component

[Enable hot reload and automatic restart in your application](hot-reload.md)

Start in an application module with the public `syna` facade. A component can
compose existing controls or use lower-level APIs directly. Give the caller a root
entity for placement and keep instance state in a Rust value. The ECS owns the
subtree and property bindings. Extract a crate when another app needs the code.

In a reusable `syna-*` crate,
declare each dependency directly, including those used in examples and tests.
The field examples below compile as part of `syna-text-field` and use those imports.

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
use syna_a11y::Window;
use syna_commands::Command;
use syna_core::Attached;
use syna_edit::{Edit, Lines};
use syna_l10n::tr;
use syna_layout::{Rect, Size};
use syna_layout_absolute::{Absolute, AbsolutePlacement};
use syna_theme::Theme;
use syna_widgets::Ui;
use syna_text_field::TextField;
# use std::sync::Arc;
# let mut ui = Ui::default();
# ui.layout.set_text(syna_text::Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024*1024).unwrap(), 1.);
# let mut clipboard = syna_host_headless::MemoryClipboard::default();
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

The insertion caret follows `Theme::TEXT`. Set `ui.blink_caret = true` to
blink a focused field every 500 ms. Honor `FrameStats::next_deadline` so
the host wakes for each change. Reduced motion keeps the caret steady.
Blinking leaves IME geometry and selection unchanged.

## Tooltips

Attach `Tooltip::TEXT` to the entity that owns the visible hit area.
Use `world.bind` for changing help, or `world.clear` to restore the default.

```rust
use syna_core::Tooltip;
use syna_widgets::Ui;

let mut ui = Ui::default();
let next = ui.column().button(&mut ui, "Next");
ui.world.set(next.0, Tooltip::TEXT, "Next page".into()).unwrap();
```

Syna shows help after 500 ms over the same target or immediately on Tab
focus. Escape dismisses it without moving focus. The popup takes no input
and creates no accessibility stop. Standard buttons and labels expose
distinct help on the existing accessible node. Custom hosts should honor
`FrameStats::next_deadline` even when no animation is running.

## Choose a lifetime

[Markdown Find](../examples/markdown-window-ecs/src/reader/find.rs) owns a mounted
single-line field. The document retains block layout and source mapping.
[Chat](../examples/list-window/src/chat/editing.rs) keeps a draft with
`TextField::new` and calls `present` when its row returns. Keep row identity and
scrolling with the list. Never retain a recycled label as the draft's identity.

Run `cargo test -p syna-text-field` to exercise this example and the
[two-instance tests](../crates/syna-text-field/tests/fields.rs). Remove each
instance first in turn, inspect subscriptions and reject actions for old roots.

## Optional capabilities

Implement `syna::components::Owner` on a component that offers services.
Return its live ECS root. Implement only the traits the component supports.
Register them once at mount, as in the [field](../crates/syna-text-field/src/services.rs)
and [Markdown view](../crates/syna-markdown-view/src/services.rs).

```rust
# use {syna_edit::Edit, syna_components::Registration, syna_widgets::Ui};
# fn register(ui: &mut Ui, field: &syna_text_field::MountedField) {
Registration::new(ui, field)
    .accessible()
    .focusable()
    .editable()
    .ime_target()
    .command_target::<Edit>();
# }
```

Each registration attaches a separate `Capability<dyn Trait>` ECS component
to that root. It stores functions that borrow the correct concrete instance
and check its owner. The editor keeps its draft, selection and history.
A missing registration returns `None`. An unsupported registration fails
to compile. An application can add its own trait with `Expose<dyn MyTrait>`
and `provide::<dyn MyTrait>()` without changing the existing traits.

For imperative components, borrow the instances for the duration of a request.
Declarative screens supply the same router through `screen.services()`.

```rust
# use {syna_edit::Edit, syna_commands::Command, syna_components::{Owner, Services}, syna_widgets::Ui};
# fn paste(mut ui: Ui, mut notes: syna_text_field::MountedField, mut document: impl Owner) {
# let mut clipboard = syna_host_headless::MemoryClipboard::default();
let owner = notes.root();
let mut services = Services::default();
services.add(&mut notes);
services.add(&mut document);
if services.focus(&mut ui, owner) {
    services.dispatch(&mut ui, owner, Command::<Edit>::Paste, &mut clipboard);
}
# }
```

- Commands start at the target, then follow logical parents until handled or
  disabled. The application maps keys and decides what commit and cancel mean.
- Keep the original owner for delayed IME, focus and accessibility requests.
  Cancel preedit on focus loss. Discard transient composition on removal.
  The application chooses where to restore focus.
- For accessibility, supply the previous window when requesting subtrees.
  Handle `AccessResult::Open` according to the application's link policy.
- Implement `AfterLayout` for a viewport that depends on its parent's slot.
  Update the visible content and return `true` only if geometry changed.
  Keep animation sampling in the normal update. An imperative host can call
  `services.update_frame(&mut ui, bounds, frame)` after ticking its components.

Drop router borrows before changing the hierarchy. Unmounting the owner
removes its registrations with the rest of the subtree. Rebuild the router
for the next operation. [Lifecycle tests](../examples/declarative/src/tests/services.rs)
exercise removal, replacement and adding an application-specific capability.

## Build a specialized editor

Use `syna::edit::Editor` for a plain draft. When an application already owns storage,
resolve commands against a borrowed source snapshot. This example applies a
replacement to a custom draft and records one undo unit.

```rust
use syna_edit::{Change, Edit, History, Selection};
use syna_commands::Command;
# let mut clipboard = syna_host_headless::MemoryClipboard::default();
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

## Selection controls

Use `syna_widgets::form::Selection` to attach a persistent role and state to a
button. The application owns the value. After handling activation, pass the
updated value back to the same control.

```rust
use syna_widgets::form::Selection;

let mut ui = syna_widgets::Ui::default();
let parent = ui.column();

let choice = Selection::CheckBox.button(&mut ui, parent, "Show details", false);
Selection::CheckBox.apply(&mut ui, choice, "Show details", true);
```

Use `apply_message` for a localizable label. Give the control its plain name.
The widget adds the visual marker. Calling `caption` alone only formats text.

In a `.syna` description, bind `selected` to the application model.

```syna
button key="details" text="Show details" selection="checkbox" selected=settings.details {
    on click => toggle_details()
}
```

Use `checkbox` or `chip` for independent choices, `radio` or `radio-chip` for
exclusive choices, and `tab` for page selectors. Checkboxes and radio buttons
publish `checked`. Tabs publish `selected`. Focus and transient press state
remain independent. See [ADR 0127](agentic/adr/0127-selection-semantics.md).

## Lazy accessibility

For a large custom control, read the previous accessibility window's
`materialization` policy. Supply the visible half-open range and pin the focused
item. The provider calls your builder in logical order, once per requested item.

```rust
use syna_a11y::{LazyProvider, Materialization, Node, Role};

let mut rows = LazyProvider::new(100_000, 30..40, Materialization::default());
rows.pin(7);
let labels = rows.materialize(|index| {
    let mut node = Node::new(Role::Label);
    node.set_value(format!("Entry {index}"));
    node.position = Some(index);
    node.total = Some(100_000);
    node
});
assert_eq!(labels.count(), 15);
```

Use stable local IDs derived from model keys. Rebuild the subtree with
`revision: None` when membership changes. Handle focus and scroll requests by
revealing the target before the next update. Set `window.materialization` to
`Materialization::Complete` for clients that need every item at once.

For editable text, create `LazyLines::new(source, first_local_id)`. Reserve
one consecutive key per line, including a final empty line after a newline.
Use `position(byte)` for selection endpoints and `set_bounds` for visible lines.
Set `node.lines = Some(Box::new(lines))` on a single editor root with no
explicit children and publish it with `revision: None`. Keep the root key
outside the line range. Requests return current local line keys and grapheme offsets.
After a split or join, matching prefix and suffix lines keep their platform
IDs. Resolve the local key against the current source on every request.

Use `node.child(index)` and `node.text_value()` for both ordinary and lazy
nodes. Use `window.expanded_nodes()` for a full capture. Rebuilding every
line for routine inspection defeats the memory savings.
