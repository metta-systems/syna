# Authoring Syna markup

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

| Control | Phase 32 properties |
|---|---|
| `row`, `column` | Flex layout with optional `gap` |
| `grid` | Required positive integer `rows` and `columns`, equal fraction tracks, optional `gap` |
| Grid child | Zero-based `grid.row` and `grid.column`, defaulting to zero |
| `label`, `button` | Required `text` as a string, text signal or `tr` call |
| `button` | Optional boolean or signal `enabled`, optional `on click => command()` |
| `text-field` | Accessible `name`, optional literal `multiline`, `width` and `height`. Supply a text engine before mounting. |
| All | `key`, numeric or signal `opacity` in 0–1, `animate.opacity` duration in milliseconds |

The initial expression set covers literals, named signals, plain translated strings
with optional context and zero-argument click commands. Put computed values and
application behavior in Rust. Run `just l10n` to regenerate the toolbar catalog.
Add new files to the extractor's source list. Markdown and chat retain their own domains.

## Mount and update

Register typed signals from the mount's UI and host command values with
`Registry`. Mount beneath a live parent. Each frame, call `screen.update` before
`ui.update_frame`, then pass `screen.providers(&ui)` to `ui.accessibility`.
Pass activation actions to `screen.command` and execute returned commands in the
host. Use `screen.field(&["notes"])` for editing operations, clipboard and IME.

Use `Registry::register` to supply a factory and required typed properties.
[Avatar](../examples/declarative/ui/avatar.syna) uses the same [application component](../examples/common/avatar.rs)
as chat. The factory mounts a subtree, the instance updates it on the host frame,
and unmount releases it. Application components are leaves in the markup tree.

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

## Compose a reader with typed component outputs

Run [the reader](../examples/markdown-window-syna/src/reader.syna) from the workspace root.

```sh
cargo run -p markdown-window-syna --no-default-features --features runtime
cargo run -p markdown-window-syna --no-default-features --features generated
SYNA_READER=examples/markdown-window-syna/src/reader.syna cargo run -p markdown-window-syna
just markdown-compare
```

The default build supports both paths and selects generated markup unless
`SYNA_READER` names a file. A runtime file replaces the whole reader description.
Keep the named slots and component contracts used by the host. Restart to reread it.

Use [template::Schema](../crates/syna-declarative/src/template.rs) for typed
composition with application-owned rendering. Register required and optional
properties, output ports, row fields and command argument types. Publish a
`Model` and call `resolve` on changes. Resolve before modifying the UI.
The returned `Element` tree contains values and inert commands.
`Registry::mount` remains the phase 32 interface for the built-in controls.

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
- `Children::reconcile` retains matching keyed entities in a dedicated container,
  orders them and drops removed routes. Dispatch `click` only after checking
  that the target is enabled. Keep component-specific focus, IME and accessibility
  handling in the component or host.
- `tr("{count} words", count=document.words)` passes named arguments to Fluent.
  A literal context can follow the source. Selector-only arguments such as
  `gender=editor.gender` are included in the catalog contract. Run `just l10n`.
