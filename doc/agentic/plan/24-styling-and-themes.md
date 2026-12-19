# Phase 24 — Styling and themes

[Roadmap](../implementation-plan.md) · [Typed properties](../adr/0007-typed-properties.md) · [Bindings](../adr/0009-reactive-bindings.md) · [Widgets](../adr/0015-widgets.md) · [Markdown view](../adr/0030-markdown-view.md)

## Existing behavior

[Property resolution](../../../crates/syna-world/src/property/resolution.rs) already supports inheritance, world theme defaults and reset. Keep the priority of a local literal or binding, then the closest inheritable ancestor, world theme and descriptor default. Reset skips ancestors. Clearing restores inheritance.

[Buttons](../../../crates/syna-widgets/src/lib.rs) inherit a palette but write computed colors directly to their parts. The [Markdown view](../../../crates/syna-markdown-view/src/lib.rs) and [host](../../../examples/markdown-window-ecs/src/reader.rs) duplicate colors. The view caches row heights by width and content. Changing typography must invalidate those heights even when width stays fixed.

## Accepted decisions

[ADR 0031](../adr/0031-styling-and-themes.md) records the dedicated theme crate, independent inherited properties and component-owned style mapping.

## Implementation sequence

1. Record the current reader, typing and button baselines. Test property precedence, explicit reset, equal-valued overrides, binding replacement and reparenting across scopes.
2. Introduce light and dark presets with semantic surface, text, accent, focus, selection and typography values. Keep token resolution on the UI side. Validate sizes before publishing changes. Test an application-defined token outside the shared crate.
3. Resolve component defaults without replacing application literals or bindings. Preserve disabled, pressed, hovered and normal priority with independent keyboard focus. Exercise a themed button, a locally overridden sibling and a custom control.
4. Replace literal styles in the reader, outline, code, links, selection, caret and controls. Add live color and typography switches. Test two mounted views with different scopes and rows recycled after a theme change.
5. Separate paint from measurement. Assert that palette changes cause no shaping, measurement or arrangement. Remeasure affected text on typography changes, update virtual heights and keep the reading anchor and caret visible. Preserve source, selection, undo, focus and IME preedit.
6. Follow [workspace validation](README.md#validation-across-phases). Compare retained and fresh output at 1× and 1.5× on CPU and GPU. Measure paint and typography changes separately across 1k, 10k and 100k entities, including override boundaries and idle frames. Report p99 against 8.33 ms and retain counter, chat and editor regressions.

## Host walkthrough

Run `cargo run --release -p markdown-window-ecs`. Use **Theme** or F3 to switch light and dark colors. Use **Aa** or F4 to switch document text between 100% and 125%. Both controls expose AccessKit click actions. Try scrolling to a heading, resizing and switching while editing a selection.

Use `Colors::DARK.apply(&mut ui.world)?` for the whole world or `ui.world.set(view.root(), Theme::TEXT, ink)?` for one view. Set `Theme::SCALE` independently. Button palettes override the corresponding tokens. Components use `World::set_style` for defaults so application literals, bindings and resets retain ownership. Call `view.update(&mut ui)?` before UI layout to commit bindings and reconcile mounted rows.

## Verification

Workspace build, tests, Clippy and formatting passed. Tests cover two scopes, recycled rows, custom properties, equal overrides, button states, reparenting, pointer and accessibility actions, focus, selection, undo and IME. The color switch produced zero new shapes, text layouts, measurements or arrangements in the reader test. Scaling preserved the first visible block and offset. CPU pixels matched a newly mounted view at 1× and 1.5×. Retained Metal frames matched full redraws within one channel level. Two native `--smoke` attempts timed out before presentation while macOS reported a locked screen. Subsequent [phase 25 smoke runs](25-declarative-animations.md#results) verified startup and resize.

### Profiling

Apple M3, macOS arm64, release build on parent `157b22de` with phase 24 changes. Run `cargo bench -p syna-theme --bench tokens`. Values are p99 milliseconds over 100 changes including draining the property journal. Single-token fixtures use 100 groups under one extra root. The full preset changes 17 colors on a flat tree.

| Entities | Text color | Scale | Color with 90% overridden | Scale with 90% overridden | Full preset |
| ---: | ---: | ---: | ---: | ---: | ---: |
| 1k | 0.027 | 0.026 | 0.006 | 0.006 | 0.453 |
| 10k | 0.274 | 0.275 | 0.038 | 0.040 | 4.420 |
| 100k | 2.802 | 2.753 | 0.350 | 0.433 | 56.841 |

Repeated identical writes averaged 30–56 ns. A global preset on 100k live entities produces 1.7 million changes and exceeds 8.33 ms before rendering. Keep long collections virtualized. Investigate tracking consumers before animating global tokens. Allocation counts, cache misses and per-entity memory were unavailable.

Run the Markdown example with `--replay`, `--gpu-replay` and `--typing`. UI changes include extraction over 100 switches after resize. Scroll times cover 120 frames. All values below are p99 milliseconds.

| Viewport | Colors UI | Scale UI | CPU scroll before → after | Metal scroll |
| --- | ---: | ---: | ---: | ---: |
| 1000 × 760 at 1× | 0.238 | 0.354 | 2.593 → 2.602 | 5.059 |
| 480 × 600 at 1.5× | 0.192 | 0.626 | 1.980 → 1.853 | 3.447 |

The memory run peaked at 30,605,312 resident bytes. Wide CPU scroll varied under concurrent workspace validation, reaching 21.64 ms. These timings exclude native presentation. At 10k blocks ordinary typing took 0.55 ms and structural edits still exceeded budget at 14.74 ms. The counter CPU trace matched the baseline byte for byte. Chat with 100k messages mounted at most 63 entities and stayed below 0.25 ms for scrolling and typing at both sizes.
