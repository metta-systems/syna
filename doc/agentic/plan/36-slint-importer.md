# Phase 36 — Slint importer

[ADR 0076](../adr/0076-slint.md) · [Comparison contract](../future-plan.md#markdown-adapter-comparison) · [Usage and unsupported constructs](../../slint.md)

[ADR 0090](../adr/0090-ui-importers.md) renamed the importer to `syna-ui-slint`.

## 36.0 — Toolbar

The [importer](../../../crates/syna-ui-slint/src/lib.rs) lowers Slint directly into [Document](../../../crates/syna-syntax/src/lib.rs). Source spans survive generation. Explicit imports restrict component resolution. Input mappings check declared types. IDs become keys and callbacks dispatch registered commands.

The [Slint toolbar](../../../examples/declarative/ui/toolbar.slint) covers both text fields as well as the phase 32 row. The [comparison](../../../examples/declarative/src/tests.rs) checks generated and parsed descriptions, geometry, focus, Spanish text, semantics, pixels and command counts against imperative construction. A disabled click and a binding refresh dispatch nothing. An enabled activation dispatches Save once. The Syna toolbar's explicit motion declaration is outside the Slint subset.

## 36.1 — Reader

The [Slint app](../../../examples/markdown-window-slint/src/reader.slint) owns its layout, callbacks, conditions, outline and [port mappings](../../../examples/markdown-window-slint/src/frontend.rs). [Syna markup](../../../examples/markdown-window-syna/src/reader.syna) and Slint share the [source-independent document host](../../../examples/markdown-common/declarative/) because they target the same Syna component contracts. The ECS application remains independent.

| Check | Result |
|---|---|
| Upstream syntax and type checking | Slint 1.19.1 compiled both fixtures with `just slint-check`. Imported control interfaces stand in for registered Syna implementations. |
| Runtime and generated replay | `just markdown-compare` matched all 15 captures (including the keyboard accessibility tree) and the command trace against ECS in both modes for both frontends. Each ran 44 steps and 16 commands, then repeated a separate 34-step keyboard replay. |
| Responsive layout and editing | Shared tests cover keyed row reordering, composition across breakpoints, search focus, editing, links, tables, RTL and localized footer forms. |
| Native macOS | The debug and generated-only release Slint apps presented before input and again after resizing, changing theme and typography, entering edit mode and committing Japanese text through the smoke harness. VoiceOver speech was not tested. |

## 36.2 — Delivery and reload

The [development replay](../../../examples/markdown-window-slint/src/reload_tests.rs) changes the outline width, rejects a bad callback and restores the original width. Entity, draft and selection survive all three snapshots. Run `just dev markdown-window-slint --inspect` for interactive use. The generated desktop dependency graph excludes the importer, syntax parser, Slint runtime, file watchers and patch tools.

### Measurements

Apple silicon, macOS, Cargo release, 31 warm iterations of the sample at 800 × 440. The ignored `phase36_startup` test measures description loading separately and then reader construction through the first headless frame, including loading. These timings exclude process launch and GPU presentation. Desktop sizes use separate builds with default features disabled and `strip -x`.

| Reader | Load p50 / p95 (µs) | First frame p50 / p95 (ms) | Stripped bytes |
|---|---:|---:|---:|
| Syna generated | 3.7 / 12.1 | 1.18 / 1.87 | 21,360,336 |
| Slint generated | 3.5 / 7.7 | 1.02 / 1.44 | 21,360,320 |
| Syna runtime | 41.0 / 62.1 | 1.19 / 1.74 | 21,344,320 |
| Slint runtime | 51.1 / 97.0 | 1.11 / 1.50 | 21,394,624 |

Reproduce timings with `just profile-import`. Differences between first-frame medians are within run-to-run variation. Touching only `reader.slint` and rebuilding the generated desktop app with cached dependencies took 6.46 s in one release run. The development replay instead applies markup in process.

Workspace build, Clippy, formatting and 415 tests passed. The two headless reader suites with runtime, generation and reload enabled passed 53 Slint and 56 Syna tests, including malformed edits and recovery. These suites overlap the workspace tests.
