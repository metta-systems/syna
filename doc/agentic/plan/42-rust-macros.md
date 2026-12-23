# Phase 42 — Rust declarative macros

[Decisions](../adr/0092-rust-macros.md) · [Reader contract](../adr/0048-markdown-applications.md)

1. Parse Dioxus components with `dioxus-rsx`. Compare the mounted toolbar with the ECS reference.
2. Parse Leptos tags with `rstml`. Verify equivalent conditions, keyed lists, events and diagnostics.
3. Exercise native Rust computations and callbacks, dependency changes and disposal.
4. Compare standalone Markdown readers with the ECS app and check development reload. Review any necessary language extensions before implementing them.
5. Measure build cost, executable size and runtime overhead. Document syntax and limitations.

## 42.1 and 42.2 — Declarative Rust

Enable `dioxus`, `leptos` or both on `syna` and depend on `syna-declarative`.
Both macros produce a `syna_declarative::syntax::Document` for the usual
`Registry::mount` and `Screen::reconcile` paths. Components use PascalCase
for registered names such as `TextField` (`text-field`). A field reference
looks up a Syna port. An event names a registered command.

```rust
let outline = syna::rsx! {
    Column {
        if document.open {
            for heading in outline.visible {
                Button {
                    key: "{heading.id}",
                    text: heading.title,
                    onclick: navigate(heading.id),
                }
            }
        }
    }
};
```

```rust
let outline = syna::view! {
    <Column>
        <Show when=document.open>
            <For each=outline.visible key=|heading| heading.id let:heading>
                <Button text=heading.title on:click=navigate(heading.id) />
            </For>
        </Show>
    </Column>
};
```

Use one root. Static keys identify exports and repeated keys identify rows.
For Leptos, the key parameter and `let:` binding currently share a name.
Use `grid_column` for `grid.column`, `absolute_left` for `absolute.left`
and `fr(1)` for a fractional track. Both support conditional properties,
comparisons, `tr!` with named arguments and typed command arguments.
The Dioxus subset accepts single-field interpolation. Use `tr!` for messages
that combine fields and literal text. Inline Rust closures use the 42.3 path below. Raw HTML and framework
runtime APIs remain outside this subset.

The procedural macros use `dioxus-rsx` and `rstml` on the compilation host.
Shared lowering and rstml use syn 3. The Dioxus adapter uses syn 2 for
its upstream parser and passes spanned expression tokens to syn 3. Component and port contracts are validated
when mounting or reconciling against the application's registry.

Run `cargo test -p syna-ui-dioxus -p syna-ui-leptos -p declarative`.
The [toolbar](../../../examples/declarative/src/tests.rs) compares layout,
accessibility, pixels and commands. The [responsive test](../../../examples/declarative/src/tests/responsive.rs)
checks keyed identity, signal updates, event arguments and disposal.

### Verification

The two macro crates and declarative example passed 45 tests with four ignored.
Both frontends preserve the live screen on a bad command and locate the error
in the Rust source. Checking each feature separately with
`cargo tree -p syna --features dioxus -e normal,no-proc-macro` and the
equivalent Leptos command showed neither parser on the target.

## 42.3 — Screen-owned Rust bindings

[ADR 0092](../adr/0092-rust-macros.md) selects option A. A macro with inline
closures returns a `BoundDocument`. Move it into `mount`, `reconcile` or
development `reload`. Pure descriptions still return a reusable `Document`
that callers pass by reference. Either form can use the same registry.

```rust
let save = syna::rsx! {
    Button {
        key: "save",
        text: move |context| format!("Save {} changes", context.read(changes)?),
        enabled: document.dirty,
        onclick: move |event| event.ui.world.set_signal(requested, true).unwrap()
    }
};
let screen = registry.mount(&mut ui, parent, save)?;
```

```rust
let save = syna::view! {
    <Button key="save"
        text={move |context| format!("Save {} changes", context.read(changes)?)}
        enabled=document.dirty
        on:click={move |event| event.ui.world.set_signal(requested, true).unwrap()} />
};
```

- Use synchronous, pure property closures returning a Syna scalar
  (`String`, `bool`, `f32` or `u64`). The macro wraps the result in
  `Ok` so `context.read(signal)?` propagates a failed read through the
  existing binding graph. Read multiple signal types in one computation.
  A zero-argument closure can compute a value from captured data.
- `Screen::dispatch` consumes inline button activations and returns unhandled
  actions to the host. For custom routing, call
  `screen.dispatch_callback(&mut ui, owner, "click")` and fall back to
  `screen.event` on false. The callback receives the live UI, owner
  entity and optional control key. An inline callback on a repeated row
  root receives the resolved key. A declaration has one closure per screen,
  shared across its rows. Use declarative row references for per-row values.
- Reconciliation stages reads and checks component contracts before replacing
  live state. Removed entities no longer route events. Call
  `screen.unmount(&mut ui)` to dispose subscriptions and release captures.
  Captures must be owned or static. Native closures cannot be serialized
  into a markup file.

Run `cargo test -p declarative native`. The [lifecycle tests](../../../examples/declarative/src/tests/native.rs)
cover changing dependencies, inactive reads, grid constraints, failed
reconciliation, callback replacement on reload, shared registries, host
accessibility input and disposal. The [row test](../../../examples/declarative/src/tests/responsive.rs)
checks reordering, removal and hiding a list.

## 42.4 — Standalone Markdown readers

- [Dioxus-style composition](../../../examples/markdown-window-dioxus/src/frontend.rs)
  uses `if`, `for`, formatted row keys and `onclick`.
- [Leptos-style composition](../../../examples/markdown-window-leptos/src/frontend.rs)
  uses `Show`, `For`, `let:heading` and `on:click`.

Each application declares the pane and draggable divider, responsive grid,
outline, document, toolbar, localized footer and Find controls. Native closures
read the width signal for footer and Find placement. The heading buttons route
typed IDs through the existing navigation command. Both reuse the shared
declarative reader host. No syntax extensions were needed.

Run `cargo run -p markdown-window-dioxus` or `cargo run -p markdown-window-leptos`.
Each has one compiled delivery mode. `just dev <package> --inspect` watches Rust
sources for rebuild and checkpoint restoration. SCSS, catalogs and font changes
reload in place. The [checkpoint contract](34.2-rust-patches.md) excludes Find,
IME preedit and undo history across process restarts.

### Reader verification

- `cargo test -p markdown-window-dioxus -p markdown-window-leptos --features dev,headless`
  passed 55 tests per reader, six ignored each. Tests cover Unicode checkpoint
  restoration, successful and rejected live style edits, font changes,
  accessibility, IME, focus, split resizing and keyboard navigation.
- `just markdown-compare` passed all 16 release configurations. All 15
  candidates matched the ECS reference at 19 captures and in the command
  trace. The primary replay verified 52 steps and 16 commands. The keyboard
  replay verified 34 steps across two runs.
- The two desktop dependency trees exclude macro parsers, development
  watchers and the live inspector. `just l10n` includes both Rust frontends.
- Both native `just dev <package> --smoke` runs used `SYNA_RESTORE` with
  a Unicode draft. Each reported checkpoint restoration, three resource
  groups applied, initial presentation and presentation after resize and
  Japanese IME input. This exercised restart recovery with a supplied
  checkpoint. It did not trigger a restart by modifying a watched Rust file.

## 42.5 — Reader comparison

### Authoring tradeoffs

All four readers passed the [same replay](#reader-verification). The two
macros and generated Syna share the declarative host, component registry,
typed commands and screen lifecycle. The ECS reader implements those
interactions directly. This comparison measures whole applications.

| Reader | Responsive layout and outline identity | Layout edit in development |
|---|---|---|
| [ECS](../../../examples/markdown-window-ecs/src/reader.rs) | Explicit placement writes in `resize` and row management in `update_outline` | Rebuild Rust |
| [Syna](../../../examples/markdown-window-syna/src/reader.syna) | Local `let` bindings share breakpoints and insets. The loop specifies `key=heading.id`. | Reload the file in runtime mode, regenerate for compiled delivery |
| [Dioxus](../../../examples/markdown-window-dioxus/src/frontend.rs) | Rust-like `if` and `for` keep control flow familiar. The key belongs on the repeated child. | Rebuild Rust |
| [Leptos](../../../examples/markdown-window-leptos/src/frontend.rs) | `Show` and `For` add nesting. The collection, key and row binding are visible together. | Rebuild Rust |

For this reader, prefer runtime Syna during layout iteration. Both Rust
frontends repeat the width read for each inset binding but can call ordinary
Rust helpers directly. Choose between them by control-flow preference.
See [syntax and limits](../../declarative-ui.md#choose-a-syntax) and
[restart state](34.2-rust-patches.md).

### Reproduction

Run serially on macOS with an idle machine and the default target directory.

```sh
RUSTC_WRAPPER="" just profile-macro-builds
RUSTC_WRAPPER="" just profile-adapters ecs syna dioxus leptos
RUSTC_WRAPPER="" caffeinate -i just profile-macro-frames
```

The first recipe builds each locked release headless binary with default
features disabled, selects generated mode for Syna and measures a copy
stripped with `strip -x`. An unused cfg forces three binary crate rebuilds
with dependencies cached. Times include Cargo, code generation and linking.
They exclude dependency builds and development restart or checkpoint time.

The second recipe warms the test binaries. The third varies reader order over
three passes. Each [probe](../../../examples/markdown-common/checks/headless.rs)
takes 31 samples of construction through the first 800 × 440 frame, resize
to 520 × 440 and a palette change. Report the median of each pass's p50
and p95 separately. Peak RSS is the median of three process maxima for the
stripped comparison replay. Frame times exclude process launch and GPU
presentation.

### Results

Apple silicon, macOS, rustc 1.100.0, 2026-12-22. All 12 memory replays
verified 52 steps and 16 commands. Each timing column gives p50 / p95 in ms.

| Reader | First frame | Resize | Palette | Peak RSS MiB |
|---|---:|---:|---:|---:|
| ECS | 1.275 / 1.662 | 0.364 / 0.440 | 0.145 / 0.177 | 33.5 |
| Generated Syna | 1.825 / 3.989 | 0.569 / 1.044 | 0.160 / 0.298 | 34.1 |
| Dioxus | 1.889 / 2.454 | 0.557 / 0.678 | 0.158 / 0.198 | 35.5 |
| Leptos | 1.912 / 2.614 | 0.558 / 0.665 | 0.159 / 0.200 | 32.0 |

The macro readers added 0.61–0.64 ms to median first frame and about
0.19 ms to resize over ECS. Their median resize times were within 12 µs of
generated Syna. Tail latency varied across passes. For example, Leptos
first-frame p95 ranged from 2.31 to 4.49 ms. RSS ranges overlapped.
These samples do not establish a performance winner among the declarative
readers or verify 120 Hz presentation.

| Reader | Rebuild seconds, median (range) | Stripped bytes |
|---|---:|---:|
| ECS | 3.44 (3.23–3.91) | 14,347,760 |
| Generated Syna | 6.41 (6.32–6.71) | 15,146,328 |
| Dioxus | 7.90 (6.64–8.11) | 15,146,008 |
| Leptos | 6.77 (6.41–7.42) | 15,146,696 |

Both macro binaries were within 368 bytes of generated Syna. All three
declarative readers added about 780 KiB over ECS. The warm rebuild ranges
overlap. These measurements cannot isolate macro expansion from the rest
of the application build.

A separate cold build of each procedural macro and its dependencies took
5.96 s for Dioxus and 7.53 s for Leptos, one sample each. Reproduce with
`RUSTC_WRAPPER="" cargo build --release --locked -p syna-ui-dioxus --target-dir "$(mktemp -d)"`
and repeat with `syna-ui-leptos` in another empty directory. These standalone
times include shared dependencies and cannot be added to the rebuild times
to predict a clean application build.
