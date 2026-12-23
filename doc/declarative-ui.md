# Authoring Syna markup

[Edit and preview markup with test data](../examples/ui-editor/README.md)

[Import Slint layouts](slint.md)

[Enable hot reload and automatic restart in your application](hot-reload.md)

[Toolbar](../examples/declarative/ui/toolbar.syna) · [Host](../examples/declarative/src/main.rs) · [Build script](../examples/declarative/build.rs) · [Tests](../examples/declarative/src/tests.rs)

Keep markup beside its Rust module, as in `src/reader.syna` and `src/reader.rs`.
Use a package-level `ui/` directory for standalone descriptions without a matching module.

## Choose a loading path

Run these headless examples from the workspace root.

```sh
cargo run -p declarative --no-default-features --features runtime -- examples/declarative/ui/toolbar.syna
cargo run -p declarative --no-default-features --features generated
cargo run -p declarative -- examples/declarative/ui/avatar.syna
```

The example defaults to both features. Without a file argument it uses the generated toolbar. A runtime-only build reads the toolbar file by default. The toolbar prints the enabled state before and after the dirty flag changes.

- **Runtime** — Enable `syna-declarative/runtime`. Read the file and call `syna_declarative::syntax::parse(path, &source)`.
- **Generated** — Enable `syna-syntax/parser` as a build dependency. Call `parse` and `generate_rust` in `build.rs`. Write the expression to `OUT_DIR` and load it with `include!`. Disable default features on the normal `syna-declarative` dependency to omit the runtime parser.
- **Both** — Both return a `Document`. Generated Rust constructs that description directly. Component names, properties, signals and commands are checked against the application registry at mount or explicit reconciliation time in either mode.

## Compose a Markdown reader in Rust

| Run | Layout and bindings |
|---|---|
| `cargo run -p markdown-window-dioxus` | [Dioxus-style `rsx!`](../examples/markdown-window-dioxus/src/frontend.rs) |
| `cargo run -p markdown-window-leptos` | [Leptos-style `view!`](../examples/markdown-window-leptos/src/frontend.rs) |

Both packages compile the layout with Rust. Each enables its own optional
macro feature on `syna` and uses `syna-declarative` to mount the result.
Compare how each frontend keys outline buttons by heading ID and routes
`navigate(heading.id)`. Drag the divider through the 740 and 560 pixel
breakpoints to exercise the grid, the outline and the Find field. The
footer and Find placement closures read the same width signal.

Run `just markdown-compare` to replay editing, keyboard navigation and
accessibility against the ECS reference. For [screen-owned closures](agentic/plan/42-rust-macros.md#423--screen-owned-rust-bindings),
pass the compiled description by value. Supply a fresh description when
reconciling a running screen.

### Choose a syntax

The same keyed outline action looks like this in each dialect.

```rust
syna::rsx! {
    Column {
        for heading in outline.visible {
            HeadingButton {
                key: "{heading.id}",
                text: heading.title,
                onclick: navigate(heading.id),
            }
        }
    }
}
```

```rust
syna::view! {
    <Column>
        <For each=outline.visible key=|heading| heading.id let:heading>
            <HeadingButton text=heading.title on:click=navigate(heading.id) />
        </For>
    </Column>
}
```

Use `if` in `rsx!` or `<Show when=…>` in `view!` for conditional children.
Keep keys stable across reorders. Here `outline.visible` names a registered
collection and `navigate` names a typed command. Syna checks their contracts
when mounting or reconciling. To compute a property in Rust, use
`move |context| inset(context.read(width)?)` and wrap the closure in braces
in `view!`. Signal reads establish dependencies. A repeated declaration
shares its closure across rows, so use row fields for row-specific values.

Both dialects target registered Syna components. HTML elements and framework
hooks are unsupported. Use `tr!` for mixed text and values. The `rsx!`
interpolation subset accepts a single field. Choose runtime `.syna` when
layout edits must reload in place. Editing either Rust macro rebuilds the
reader. See the [reader measurements](agentic/plan/42-rust-macros.md#425--reader-comparison).

## Live reload during development

Run `just dev <package> [args]` from the repository root. Add `--inspect` to see patch events.

| Command | Live inputs |
|---|---|
| `just dev markdown-window-dioxus --inspect` | Toolbar styles, translations and regular font. Editing `frontend.rs` rebuilds and restores the reader |
| `just dev markdown-window-leptos --inspect` | Same resource and rebuild workflow for `view!` |
| `just dev markdown-window-qtdesigner --inspect` | [Designer form](../examples/markdown-window-qtdesigner/src/reader.ui), toolbar styles, translations and regular font |
| `just dev markdown-window-gtkbuilder --inspect` | [GTK 4 form](../examples/markdown-window-gtkbuilder/src/reader-gtk4.ui) by default. Set `SYNA_READER` for the GTK 3 file |
| `just dev markdown-window-qml --inspect` | [Qt Quick reader](../examples/markdown-window-qml/src/reader.qml), toolbar styles, translations and regular font |
| `just dev markdown-window-slint --inspect` | [Slint reader](../examples/markdown-window-slint/src/reader.slint), toolbar styles, translations and regular font |
| `just dev markdown-window-syna --inspect` | Reader markup, toolbar styles, translations and regular font |
| `just dev markdown-window-ecs --inspect` | [ECS toolbar styles](../examples/markdown-window-ecs/src/reader.scss) plus the same translations and regular font |
| `just dev list-window --inspect` | [Chat header styles](../examples/list-window/src/chat.scss) plus [chat translations](../examples/list-window/locales) and the sunset postcard |

Try these edits in the declarative reader while a document is open.

| File | Try changing |
|---|---|
| [reader.syna](../examples/markdown-window-syna/src/reader.syna) | Change the wide outline width from 224 to 180 |
| [reader.scss](../examples/markdown-window-syna/src/reader.scss) | Change the toolbar background to `#245e80` |
| [Fluent catalogs](../examples/markdown-common/locales) | Change a translation and use F5 to cycle languages |

Set `SYNA_READER` for file-based adapters or `SYNA_STYLE` for a CSS/SCSS file. The watcher follows these explicit files and the five reader catalogs. SCSS is compiled in memory. Imports from disk are unsupported. New translation keys require regeneration and a rebuild.

Compatible keyed components retain their state. A unique key can follow a component to another container. Duplicate keys in separate branches only match locally. The reader needs its required exports, including the document, to stay available. Changing output providers requires a restart.

Invalid changes leave the last working batch active. Fix the file and save again. If a valid change would reset the open Find field, press F6 to apply that revision or edit the file to preserve it. In **WORLD → Properties**, the inspector shows the three most recent reload outcomes, file names and diagnostics.

### Add another application

Give the package a `dev` feature that enables `syna/reload` and the desired host features. The recipe disables default features. For inspector patch history, enable `syna-host-winit/live-inspector` and `syna-host-winit/reload` too. Register files in [Application::development](../crates/syna-host/src/lib.rs) under the corresponding feature gate.

```rust
#[cfg(feature = "dev")]
fn development(&self) -> Option<syna::host::Development<Self>> {
    let mut dev = syna::host::Development::new(self.root, |app: &mut Self| &mut app.ui);
    dev.styles(concat!(env!("CARGO_MANIFEST_DIR"), "/src/main.scss"));
    Some(dev)
}
```

Use [styles_with or catalogs](../examples/list-window/src/chat/application.rs) to refresh custom paint properties or install translations. An adapter can register a [layout parser and reconciliation callback](../examples/markdown-common/declarative/reload.rs). The host prepares a complete batch on a worker and dispatches it on the owning window. The application keeps its existing message type. Observe `syna::host::reload::Patches::LATEST` on the root or read up to 32 entries through `Patches::events`.

Run `just check-shipping` to check all three production builds for development dependencies.

### Change Rust during development

Use `just dev` only with trusted local code. The Markdown readers share [behavior.rs](../examples/markdown-common/src/behavior.rs). Chat uses [policy.rs](../examples/list-window/src/chat/policy.rs). Change `current + 1` to `current + 2` and cycle the language, or change the panel expression to `color ^ 0x30300000`. These edits keep the same window and draft. Save the original source to revert.

Other watched Rust edits trigger an automatic build while you work. If it succeeds, the app checkpoints its latest draft and restarts with the same arguments. Build errors appear in the terminal and inspector. Fix the source and save again. If restoration fails, the terminal prints a recovery path when the process exits. Retry with `SYNA_RESTORE=/path/to/state.json just dev <package>`. Checkpoints contain plaintext drafts.

To opt in, enable `syna/patch` in your package's `dev` feature. Put one inline module annotated with `#[cfg_attr(feature = "dev", syna::patchable)]` in its own file. Register the path, generated `behavior::PATCH` and versioned save and restore callbacks with [Development::rust](../crates/syna-host/src/development.rs). See [phase 34.2](agentic/plan/34.2-rust-patches.md) for the supported subset and restart boundaries.

### Replace a live asset

| Run | Replace while the window is open |
|---|---|
| `just dev list-window --inspect` | [postcard.png](../examples/list-window/assets/postcard.png) with another static PNG. The sunset rows share the image. Their layout keeps the original display aspect ratio. |
| `just dev markdown-window-ecs --inspect` or `just dev markdown-window-syna --inspect` | [DejaVuSans.ttf](../examples/common/fonts/DejaVuSans.ttf) with a single-face font. Both readers watch this path. |

Save a copy of the original before experimenting. Restore it to revert the override. Deleting the file leaves the last successful revision active. Truncated files and invalid data reject the entire batch. Check **WORLD → Properties** for the affected file, patch outcome and revision. The development PNG decoder accepts up to 16 megapixels. Keep images small enough for the host's staged transfer budget, which also includes other visuals and fonts.

The examples ship with built-in defaults. Overwriting an override file changes the running development build only. To change the shipping default, update the registered source in [chat](../examples/list-window/src/chat.rs) or the [reader font stack](../examples/markdown-common/src/fonts.rs).

Use `ui.assets` in any build. Register a default once, then bind the handle on each mount.

```rust
let image = ui.assets.image(&mut ui.world, "postcard", bitmap);
image.bind(&mut ui.world, photo.0)?;
image.replace(&mut ui.world, replacement)?;
```

In `Application::development`, register the same handle with `dev.image(path, image)`. Register watched faces together with `dev.fonts` as in the [readers](../examples/markdown-common/checks/development.rs). A custom loader can also prepare an ordered stack from byte arrays via `ui.assets.fonts.prepare` and install it on the owning thread. Register the stack before starting the watcher. Low-level `Snapshot::files` entries now contain bytes. Text resource callbacks still receive UTF-8 strings.

## Describe a screen

```text
column gap=6 {
    row key="toolbar" gap=12 {
        label key="title" text=document.title
        button key="save" text=tr("Save", "document action") enabled=document.dirty {
            on click => save()
        }
    }
    text-field key="subject" name=tr("Subject") width=320 height=32
    text-field key="notes" name=tr("Notes") multiline=true width=320 height=96
}
```

Use one root, braces for children, and newlines or semicolons between siblings.
Use `//` for line comments. Identifiers accept ASCII letters, digits, underscores
and hyphens. String contents are UTF-8. Dimensions use logical pixels.

| Control | Registry properties |
|---|---|
| `row`, `column` | Flex layout with optional `gap`, `center` and `left`, `top`, `right`, `bottom` padding |
| `wrap` | Flow children into new rows as needed. Set `gap` between children, `run_gap` between rows and `align` to `start`, `center` or `end`. Group controls in a `row` to keep them together. |
| `fitted-box` | Center and scale content using its natural size. The default `fit="contain"` preserves aspect ratio. Other fits are `cover`, `fill`, `fitWidth`, `fitHeight`, `none` and `scaleDown`. |
| `grid` | Required `rows` and `columns` as positive integer counts or lists such as `[224, 1fr]`, optional `gap` |
| `stack`, `absolute` | Overlapping or positioned children. Absolute children accept `absolute.left`, `absolute.top`, `absolute.right`, `absolute.bottom`, `absolute.width` and `absolute.height` |
| Grid child | Zero-based `grid.row` and `grid.column`, defaulting to zero. Positive `grid.row_span` and `grid.column_span` must fit the remaining tracks |
| `label`, `button` | Required `text` as a string, text signal or `tr` call |
| `button` | Optional boolean or signal `enabled`, optional `on click => command()` |
| `text-field` | Accessible `name`, optional literal `multiline`, `width` and `height`. Supply a text engine before mounting. |
| All | `key`, `class`, `style.*`, numeric or signal `opacity` in 0–1, `animate.opacity` duration in milliseconds |

### Tooltips

An icon-only button uses its current caption as hover and keyboard help.
Keep `text` as its accessible name. Add `tooltip` when the action needs
more explanation, or use `tooltip=""` to suppress the automatic hint.

```syna
button key="side" text="Sidebar" icon="sidebar-show" icon_only=true tooltip=tr("Show or hide the sidebar")
```

Any mounted component can take a literal, a text binding or a translated
message as its tooltip. See [component tooltips](component-authoring.md#tooltips)
for the Rust API and interaction rules.

## Style a group

Put rules before the first child. A type selector covers every matching button in the subtree, including buttons added later by a conditional or repeater. Use a class for exceptions.

```syna
column {
    style target="button" {
        animate background { duration = 180ms; easing = "linear" }
        animate offset { duration = 100ms; easing = "ease-out" }
    }
    style target="button" when="disabled" opacity=0.65
    style class="quiet" transition="none"
    button key="save" text="Save"
    button key="publish" text="Publish"
    button key="cancel" class="quiet" text="Cancel"
}
```

For application-wide settings install a typed sheet once. This example disables button feedback animations throughout the theme.

```rust
use syna::style::{Declarations, Selector, Sheet, Style};

let sheet = Sheet::new(vec![(Selector::component("button"), Declarations::no_motion())]);
ui.world.set_theme(Style::SHEET, Some(sheet)).unwrap();
```

Set `Style::FEEDBACK` to a `ButtonFeedback` to adjust the inherited press, release and enable timings and travel. The defaults are 80, 120 and 150 ms and two logical units. Reduced motion always snaps to the target.

Rules resolve per property. Theme rules override defaults, nested scopes override outer scopes and instance declarations such as `style.font-size=18` override rules. Explicit ECS literals, bindings and resets win. Within a sheet, classes and interaction states outrank type selectors, with later rules breaking ties. Use `when` for `hover`, `active`, `focus` or `disabled`.

Buttons consume `background`, `color`, `font-size`, `opacity` and `translate-y`. Use theme tokens such as `"control"` or `"#RRGGBB"` with optional alpha. Animate `background`, `offset` or `opacity` with integer durations from 0 to 60000 ms and `linear`, `ease-out`, `ease-in-out` or the default `cubic-out`. Custom components map supported fields from `Style::resolve` to their own visual parts.

### Named presentation states

Declare a state with a boolean expression and ordinary style rules. Keep the declarations before the first child. Each matching button reacts to the same signal, including buttons mounted while a state is active.

```syna
column {
    state name="preview" when=document.preview {
        style target="button" opacity=1
    }
    state name="editing" when=document.dirty {
        style target="button" opacity=0.5
    }
    transition from="preview" to="editing" {
        animate opacity { duration = 200ms; easing = "linear" }
    }
    transition from="editing" to="*" {
        animate opacity { duration = 80ms; easing = "linear" }
    }
    button key="save" text="Save"
}
```

- Predicates read model inputs. Keep command availability in `enabled` bindings. A dimmed button can still receive focus and clicks.
- Multiple states can be active. For each property the last matching active state wins. An inner scope follows the outer one. A state overrides ordinary rules and yields to instance declarations and explicit ECS claims. Leaving a state reveals the current underlying value.
- Transitions use the previous and current winning state for each property in the same scope. In the example, `preview` can stay true throughout. When `editing` becomes true it takes over opacity. A wildcard matches any endpoint, including the absence of a named state. Exact pairs outrank wildcard rules and later rules break ties. Missing timings fall back to ordinary property animation.
- Use `background`, `offset` or `opacity` for animation targets. New controls start at their current target. Interruptions sample the in-flight value. The renderer can reverse a matching opacity timeline. A different duration or easing starts a new timeline at that sample.

In Rust, pass `NamedState` snapshots and `StateTransition` rules to `Sheet::with_states`. Install the result on `Style::SHEET` or `Style::SCOPE`. Update the snapshot when predicate inputs change. Buttons track state history automatically. Custom controls that consume directional timings call `Style::commit_states` once after resolving all properties for that update.

See [the full markup](../examples/declarative/ui/states.syna) and [equivalent Rust rules](../examples/declarative/src/tests/styling/named.rs). Run `cargo test -p declarative directional_states` to compare sampled values across Rust, runtime markup and generated Rust.

### Optional CSS and SCSS

Enable Syna's `css` or `scss` feature. Compile with `syna::css::css(file, source)` or `syna::css::scss(file, source)` before installing the resulting sheet. Keep the current sheet on error. Grass compiles in memory without filesystem imports. CSS validation errors after Sass compilation refer to generated CSS.

```css
button { transition: background-color 180ms linear, transform 100ms ease-out; }
button:hover { background-color: var(--hover); }
button.quiet { transition: none; }
```

Use a type, one class or both, with optional interaction pseudo-classes. Selector lists and combinators are unsupported. Use hex, named colors or theme tokens for `background-color` and `color`, logical pixels for `font-size` and `transform: translateY(2px)`, and 0–1 for `opacity`. CSS `transition` replaces the timing list, so unlisted properties change immediately.

Run `cargo run -p declarative --features scss` to combine the [theme](../examples/declarative/ui/toolbar.scss) with the [toolbar override](../examples/declarative/ui/toolbar.syna). The toolbar changes the theme's 160 ms background transition to 180 ms.

## Register components and layouts

Implement [ComponentContract](../crates/syna-contracts/src/lib.rs) directly on
the actual component. Describe the inputs it consumes, including computed or
ECS-backed values. A property need not have a corresponding Rust field.

```rust
impl ComponentContract for Avatar {
    fn describe() -> Descriptor {
        Descriptor::new("avatar").input::<String>("name")
    }
}
```

[Avatar](../examples/declarative/src/main.rs) implements `Component` for mounting
and `Instance` for updates and teardown. [Panel](../examples/declarative/src/composition.rs)
implements `LayoutAlgorithm` and `LayoutComponent`. Its portrait slot requires
one avatar. Register them independently.

```rust
let mut registry = Registry::default();
registry.component::<Avatar>();
registry.layout::<Panel>();
let registry = std::sync::Arc::new(registry);
let screen = registry.mount(&mut ui, parent, &document)?;
```

Try the [composition example](../examples/declarative/ui/composition.syna) in both modes.

```sh
cargo run -p declarative --no-default-features --features runtime -- examples/declarative/ui/composition.syna
cargo run -p declarative --no-default-features --features generated -- --composition
```

## Mount and update

Register signals from the mount's UI and host commands before wrapping the registry in `Arc`. Each screen retains a shared immutable registry. Keep signal-bearing registries in their originating world.
Mount beneath a live parent. Use `screen.command` for zero-argument buttons.
For typed calls, register `typed_command` and read the command and its arguments
through `screen.event`. The host executes effects.

For a typical frame, call `screen.update_frame(&mut ui, bounds, frame)?`. It
flushes bindings, ticks components once, flushes their outputs and delivers
the parent's allocated slots before hit testing. All components share at most
one extra layout pass. Check `stats.component_passes` to see whether it ran.

Use the explicit steps when the host needs to access newly mounted entities
before the tick. The first three screen calls are also available as
`screen.update(&mut ui, &mut frame)?`.

```rust
ui.world.set_signal(width, viewport.width)?;
screen.flush(&mut ui)?;
// Restore focus or inspect the newly active branch here.
screen.update_components(&mut ui, &mut frame);
screen.flush(&mut ui)?;
let stats = ui.update_frame_with_layout(bounds, frame, |ui| screen.after_layout(ui))?;
let providers = screen.providers_for(&ui, Some(&window));
ui.accessibility(&mut window, "Reader", providers);
```

Use `screen.services()` to route input to a mounted component. See
[optional capabilities](component-authoring.md#optional-capabilities) for the
same interfaces in imperative Rust and the [reader fixture](../examples/declarative/ui/services.syna)
for a document with a conditional Find field.

A flush commits the shared world graph. Each screen applies its own structural
changes. Flush dependent screens after their producers. Use `flush_stats()`
immediately after a flush to inspect graph evaluations, changed expressions,
applied controls and mounted rows. `update` leaves the statistics of the last flush.

## Bind component outputs and visible rows

Declare a typed identifier once, add it to the component descriptor with
`.port(Self::WORDS)`, and connect it in `Instance::outputs` using
`outputs.signal(Self::WORDS, words)` or `outputs.property(port, owner, field)`.
The [Markdown adapter](../crates/syna-markdown-view/src/declarative.rs)
uses `Output<f32>` for words and `Output<bool>` for editing. Enable the
`declarative` feature of `syna-markdown-view` and call
`registry.component::<MarkdownView>()`. Its source initializes the edit
session. Use `screen.instance_mut(handle)` to edit the mounted view.

```text
markdown-view key="document" source="Field notes"
label key="count" text=tr("{count} words", count=document.words)
button key="mode" text=(document.editing ? "View" : "Edit")
```

Use a unique key for a component referenced as an output owner. The host
owns the visible slice and supplies stable row IDs. In the
[responsive example](../examples/declarative/ui/responsive.syna) the
collection is registered once.

```rust
let visible = Collection::new(&mut ui, rows);
registry.observe_collection("outline.visible",
    &[("id", Type::Id), ("title", Type::Text)], visible);
```

Use `edit` for one row, `move_row` for reordering, `insert` and `remove_at`
for structural changes or `replace` for a new slice. A duplicate key rejects
the update. Correct the source and flush again. Call `visible.remove(&mut ui)`
after all consuming screens unmount.

For plain host snapshots, use `registry.mount_with` with a `template::Model`.
Call `screen.reconcile_with` when replacing the snapshot or description.
Signals, live outputs and observed collections update through `flush`.

## Access a keyed component

`button key="save"` exports `save_button()` automatically. The key supplies
identity and the markup type supplies the suffix. Runtime lookup uses
`screen.export::<Button>("save")`. Both return a typed handle whose `entity`
identifies the current instance. Resolve again after replacing or moving a node.

For generated methods, write `syna_syntax::generate_accessors(&document)` to
a separate Rust file in [build.rs](../examples/declarative/build.rs). Include
each document's trait in its own module. Bring `ScreenExports` into scope.
Application types use PascalCase in the including module, so `markdown-view`
expects `MarkdownView`. Use a Rust import alias if the actual type differs.

If two live labels have the same key under different parents, the unscoped
method returns `LookupError::Ambiguous`. Use
`screen.export_under::<LabelHandle>(parent, "name")` to choose one. Different
keys that normalize to the same spelling receive numeric suffixes. Use runtime
lookup for data-dependent loop keys.

## Change a description

Give fields, registered components and siblings of the same kind explicit keys.
Keys are local to the parent. Use a key on each ancestor needed in a lookup
path. Unkeyed static children occupy positional slots. Changing kind or line
policy replaces an instance. A compatible keyed field keeps its draft, selection,
focus and undo history when moved under the same parent.

Call `screen.reconcile` with a parsed document to apply changes. Parse errors and
validation failures include the file, one-based line and column and a UTF-8 byte
range. They leave the previous screen intact. Call `screen.unmount` before
discarding the host UI. Automatic file watching belongs to phase 34.

## Recover from invalid markup

Use `registry.screen(parent)` for a production screen or
`registry.development(parent, diagnostic_area)` for a preview. Provide a
separate visible diagnostic container. Call `screen.load` for source text or
`screen.reconcile_with` for a document. On failure inspect the returned
diagnostic's file, span, message, expected contract and suggested repair.

A development preview displays an accessible label at the first failed load.
A rejected replacement shows the label in the diagnostic area and preserves
the working screen. The next valid update removes the label. Production
returns the error without mounting a diagnostic.

## Compose a reader with typed component outputs

Run [the reader](../examples/markdown-window-syna/src/reader.syna) from the workspace root.

```sh
cargo run -p markdown-window-syna --no-default-features --features desktop,runtime
cargo run -p markdown-window-syna --no-default-features --features desktop,generated
SYNA_READER=examples/markdown-window-syna/src/reader.syna cargo run -p markdown-window-syna
just markdown-compare
```

The default build supports both paths and selects generated markup unless
`SYNA_READER` names a file. A runtime file replaces the whole reader description.
Keep the named slots and component contracts used by the host. Restart to reread it.

The [reader registry](../examples/markdown-common/declarative/markup.rs)
registers the application’s toolbar and heading buttons alongside MarkdownView.
The standard registry supplies the text field. Bind the mode caption to
`document.editing` and the word count to `document.words`. Use the generated
`document_markdown_view()` accessor or resolve the same key with
`screen.export::<MarkdownView>("document")`. Borrow the live instance through
`screen.instance_mut(handle)` for editing commands.

The grid reserves the footer row and spans the outline across both rows.
The document and Find receive their actual allocations through `AfterLayout`.
An invalid runtime override falls back to the bundled reader at startup.
Debug builds show a diagnostic. Generated builds run the parser at build time.

```text
column {
    let wide = viewport.width >= 740
    if wide {
        for heading in outline.visible key=heading.id {
            heading-button text=heading.title {
                on click => navigate(heading.id)
            }
        }
    }
}
```

- A `let` is read-only and visible to following siblings and descendants.
  Comparisons return booleans. Both arms of `test ? yes : no` must agree in type.
  Track lists accept fixed lengths and positive fractions such as `[224, 1fr]`.
- Use one component per loop body. Supply stable text or 64-bit ID keys.
  Keys must be unique among resolved siblings. Static nodes default to their
  component name in a template. Name repeated siblings explicitly.
- Use `screen.flush` after changing the visible collection. Compatible keyed
  rows retain their entities. Resolve a click with `screen.event(&ui, owner, "click")`
  to reject stale routes and read the current heading ID.
- `tr("{count} words", count=document.words)` passes named arguments to Fluent.
  A literal context can follow the source. Selector-only arguments such as
  `gender=editor.gender` are included in the catalog contract. Run `just l10n`.
