# Phase 41 — Qt Designer, GtkBuilder and QML

[ADR 0090](../adr/0090-ui-importers.md) · [Slint baseline](36-slint-importer.md)

## 41.1 — Qt Designer

Import a QWidget form, box layouts, labels, buttons and single-line and
multiline editors into the shared Syna document. Bind title, enabled state
and Save in Rust. Check the original file with Qt's UI compiler.

**Check** compare runtime parsing and generated Rust, then replay the
[toolbar](../../../examples/declarative/src/tests.rs) against ECS. Reject
unsupported XML, duplicate identities and unresolved mappings with locations.

## 41.2 — GtkBuilder

Import Glade GTK 3 and GTK 4 fixtures with version-aware child and layout
handling. Share XML mechanisms where the implementations overlap.

**Check** validate both fixtures upstream, replay the same toolbar and
diagnose mismatched versions and unsupported packing.

## 41.3 — QML

Lower Qt Quick controls, layouts, bindings and commands through the shared
description. Bound the expression subset and diagnose unsupported script.

**Check** validate the fixture with Qt tooling and repeat the toolbar checks.

## 41.1–41.3 results

[Usage and limitations](../../ui-importers.md) · [Rust bindings](../../../examples/declarative/toolbar_import.rs)

The Qt Designer, GTK 3, GTK 4 and QML fixtures passed `just ui-check`
with Qt 6.10.3, GTK 3.24.52 and GTK 4.24.2. Validate GTK 3 directly.
GTK 4's migration tool retained the GTK 3 AtkObject in the converted file,
which GTK 4 rejected. Both source files passed their own validators.

`cargo test -p declarative import` compares all four sources and Slint
against the ECS reference. Runtime and generated descriptions matched.
Geometry, Spanish text, keyboard focus, semantics, CPU pixels and Save
dispatch matched on the toolbar. A reordered document retained the draft,
selection and focus through rejection of a subsequent invalid command.
This exercises reconciliation directly. File watching remains a reader check.

The generated-only normal dependency graphs for `declarative` and
`markdown-window-slint` exclude importer crates, XML parsing and the Syna
parser. Use `cargo tree -e normal,no-proc-macro --no-default-features
--features generated --prefix none --format '{p} {f}' -p PACKAGE`.

## 41.4 — Reader parity and delivery

[ADR 0091](../adr/0091-imported-readers.md) records the approved design.
Each reader has a standalone package, an explicit frontend and a source
hierarchy. See [running and editing the readers](../../ui-importers.md#run-the-markdown-readers).

| Reader | Layout ownership | Interaction and localization |
|---|---|---|
| [Designer](../../../examples/markdown-window-qtdesigner/src/reader.ui) | Named layouts and ordinary widget placeholders | Rust maps names to registered controls, conditions, commands and localized expressions. |
| [GTK 3](../../../examples/markdown-window-gtkbuilder/src/reader-gtk3.ui) and [GTK 4](../../../examples/markdown-window-gtkbuilder/src/reader-gtk4.ui) | Independent GtkBuilder trees with version-specific accessible names | The same XML port contract handles both dialects. Select GTK 3 with the `gtk3` feature. |
| [QML](../../../examples/markdown-window-qml/src/reader.qml) | Typed comparisons, conditional tracks, Loader and Repeater | Explicit component mappings, root inputs, typed navigation and localized values. |

The [shared XML bindings](../../../examples/markdown-common/declarative/xml_ports.rs)
rely on matching object IDs. Syna applies the responsive geometry. Native
previews contain placeholders and cannot show the live Markdown component.
The QML control interfaces support independent linting. The importer executes
no JavaScript. Keep the shared editor, reader behavior, registry and
[comparison contract](../future-plan.md#markdown-adapter-comparison) common.

### Verification

- `just ui-check` validated all four reader sources with their native tools.
- `just ui-reader-test` runs reader tests with both delivery modes and reload
  enabled. The XML test changes a translated caption. The QML test changes
  the outline width. Both reject a broken edit and recover the original
  source while retaining the document entity, draft and selection.
- macOS debug smoke runs presented all four before input and again after
  resizing, switching palette and type size, entering edit mode and
  committing Japanese text. GTK 3 used the runtime override. These runs
  did not test VoiceOver speech.
- Generated-only desktop graphs exclude all importers, XML parsing, source
  tokenization and reload dependencies. Runtime graphs select only the
  requested importer. `just markdown-compare` also checks the generated
  headless graphs.
- `just markdown-compare` matched ECS at all 19 captures and the command
  trace across 13 candidates. Each ran 52 steps, 16 commands and two
  independent 34-step keyboard replays. The eight new candidates cover
  both delivery modes of all four sources.
- Workspace build, nightly formatting and Clippy passed. The workspace
  suite passed 684 tests with 46 ignored. The overlapping reader suites
  passed 225 tests across the four configurations with 24 ignored.

### Release measurements

Run `just profile-import` and `just profile-adapters` separately from
compilation-heavy work. For a single configuration, replace the package
and features below. Use `headless,generated` for generated Rust and add
`gtk3` for GTK 3.

```sh
cargo test --release --locked -p markdown-window-qml --no-default-features \
    --features headless,runtime phase36_startup -- --ignored --nocapture
cargo test --release --locked -p markdown-window-qml --no-default-features \
    --features headless,runtime phase37_reader_frames -- --ignored --nocapture
cargo build --release --locked -p markdown-window-qml --no-default-features \
    --features headless,runtime
strip -x -o target/qml-reader target/release/markdown-window-qml
wc -c target/qml-reader
/usr/bin/time -l target/qml-reader --compare target/qml-measure
```

The timing probes take 31 samples per configuration. Load includes reading
and parsing the runtime source or constructing the generated document.
First frame includes reader construction and loading through a headless
frame at 800 × 440. Resize crosses the responsive breakpoint to 520 × 440.
The palette probe switches theme at the narrow size. Process startup and
GPU presentation are outside these probes. Size and maximum resident memory
cover release headless executables and the comparison replay on macOS.
Use the same headless Slint build as a baseline for these figures.

**Repeat run, 2026-12-22, Apple silicon.** The initial samples had large
outliers and may have overlapped sleep. After compilation finished, we ran
the same binaries three times with idle sleep inhibited by `caffeinate -i`.
We reversed the order on the second pass and rotated it on the third.
A 100 ms wall-clock heartbeat recorded a longest interval of 105.1 ms.
No sleep-length gap appeared. The table uses the median of the three
per-pass p50 values and the median of the three per-pass p95 values.
Peak RSS is the median of three process maxima.

| Reader | Load µs p50 / p95 | First frame ms p50 / p95 | Resize ms p50 / p95 | Palette ms p50 / p95 | Stripped bytes | Peak RSS MiB |
|---|---:|---:|---:|---:|---:|---:|
| Slint generated | 6.38 / 13.33 | 1.78 / 2.42 | 0.65 / 0.76 | 0.15 / 0.20 | 15,129,424 | 32.1 |
| Slint runtime | 100.38 / 164.00 | 2.03 / 2.74 | 0.67 / 0.81 | 0.16 / 0.20 | 15,180,656 | 32.2 |
| Qt Designer generated | 6.92 / 13.42 | 1.85 / 2.48 | 0.64 / 0.79 | 0.16 / 0.20 | 15,112,888 | 31.9 |
| Qt Designer runtime | 91.46 / 141.79 | 1.85 / 2.42 | 0.65 / 0.77 | 0.16 / 0.19 | 15,250,024 | 32.3 |
| GTK 4 generated | 6.38 / 12.58 | 1.79 / 2.30 | 0.65 / 0.81 | 0.16 / 0.20 | 15,112,888 | 32.0 |
| GTK 4 runtime | 99.38 / 150.17 | 1.89 / 2.36 | 0.65 / 0.78 | 0.16 / 0.20 | 15,233,448 | 32.1 |
| GTK 3 generated | 6.42 / 13.62 | 1.78 / 2.49 | 0.65 / 0.76 | 0.16 / 0.20 | 15,112,880 | 31.9 |
| GTK 3 runtime | 103.79 / 154.75 | 1.93 / 2.42 | 0.66 / 0.78 | 0.16 / 0.20 | 15,233,440 | 32.0 |
| QML generated | 6.79 / 11.46 | 1.79 / 2.32 | 0.64 / 0.72 | 0.15 / 0.18 | 15,129,424 | 32.0 |
| QML runtime | 97.62 / 167.33 | 1.89 / 2.44 | 0.65 / 0.78 | 0.16 / 0.19 | 15,180,640 | 31.9 |

QML runtime first-frame p95 was 2.59, 2.33 and 2.44 ms. The earlier
10.07 ms result did not recur. Generated Rust reduced description loading
across all formats. These headless measurements do not establish display
frame pacing.
