# Phase 28 — Localization

[Roadmap](../implementation-plan.md#28-localization) · [Approaches and extraction results](../localization-research.md) · [Properties](../adr/0007-typed-properties.md) · [Styling](../adr/0031-styling-and-themes.md) · [Accessibility](../adr/0035-accessibility.md)

**Goal** — Switch the reader’s interface between English, Spanish, Tamil, Arabic and Hebrew during an edit. Keep a second view in its own language. Preserve document content, selection, focus and undo history.

## Decisions

[ADR 0036](../adr/0036-localization.md) covers the two catalog backends and five host languages. [ADR 0037](../adr/0037-fluent.md) selects full Fluent with source text and optional context.

## Developer workflow

```rust
tr!("Save")
tr!("Open"; context = "file action")
tr!("Hello, {name}!", name = user.name)
tr!("{name} joined.", name = user.name, gender = user.gender)
tr!("{count} messages", count = unread; one = "One message")
```

Use literal source and context. Forward typed arguments, including selector inputs unused in English. Reserve source options separately from variables to avoid collisions such as a variable named `one`. Lower simple placeholders and plural shorthand to Fluent. Allow full source patterns and attributes for advanced fallback. Resolve in the consuming scope.

Generate a checked-in mapping from each domain’s exact key to a readable Fluent identifier. Reuse existing assignments across moves and extraction order changes. Review references when a source edit changes an ID. Reject ambiguous mappings. Generate English FTL for Weblate and preserve translator-owned target FTL. Use Rust syntax-aware extraction because GNU keyword positions cannot distinguish context from literal values.

Generate Rust tables or package complete Fluent entries into a marked PO/MO catalog for the same evaluator. Keep ordinary gettext catalogs distinguishable. A local GNU gettext 1.0 probe round-tripped a selector, attribute and term through PO → MO → PO → MO with byte-identical MO output. The runtime parity tests below cover evaluation.

## Implementation steps

1. **Prove the catalog workflow.** Extract both meanings of “Open”, notes, attributes, escaped braces and repeated arguments. Test source edits, missing variables, stale translations, nested selectors, terms, cross-message references and an actual translator round trip. Keep extraction separate from normal Cargo builds.
2. **Test catalog readers.** Run identical fixtures against MO and direct Rust tables. Compare contextual plurals, malformed input, missing entries and translations equal to source. Resolve by domain and locale through an explicit fallback chain, then the original sentence. Preserve script distinctions. Cache parsed catalogs and number formatters per locale. Measure cold load time and packaged size.
3. **Connect retained state.** Inherit locale and UI direction independently using typed properties. Re-resolve dependent messages on locale or catalog changes. Update widget labels, command menus, accessible names and framework announcements together. Keep plain strings available. Leave document text, URLs, command identity and user input untouched.
4. **Separate layout from text direction.** Resolve logical start and end in layout crates. Keep explicit physical positions stable. Pass language and paragraph direction to shaping where supported. Reuse Parley’s visual runs and caret positions in `syna-text`. Preserve logical UTF-8 ranges for editing and accessibility. Isolate interpolated bidirectional text.
5. **Exercise the host.** Add a locale switch to the Markdown demo. Use localized strings owned by the relevant Syna crates for shared controls and accessibility. Keep the example responsible for its own copy and language selection. Inspect the same semantics delivered to AccessKit.

## Acceptance checks

- Verify both Spanish meanings of “Open”. Exercise Arabic counts 0, 1, 2, 3, 11 and 100. Compare formatted numbers, fallback, argument order and an RTL message containing an LTR filename.
- Check Tamil grapheme navigation and fallback. Test Hebrew mixed with numbers and Latin links.
- Switch one view during selection and IME composition. Check source bytes, undo, visual caret motion, link hits, table traversal, focus and accessible names. Confirm the other view stays unchanged.
- Compare incremental output with a fresh layout. Check translation expansion, clipped controls, font fallback and missing glyph diagnostics. Record color emoji rendering separately from glyph coverage.
- Run [workspace validation](README.md#validation-across-phases). Measure switching, steady-state typing and idle work for [resource optimization](../implementation-plan.md#35-resource-optimization). Report native speech separately from semantic tree tests.

## Host results

Run `cargo run -p markdown-window-ecs` and press **F5** to cycle English, Spanish, Tamil, Arabic and Hebrew. **F2** toggles editing. The sidebar follows UI direction. Document content retains its own positions. See the [API and catalog guide](../../../crates/syna-l10n/README.md).

- Source shorthand and raw patterns use the Fluent evaluator. ICU4X formats decimal output after plural selection. Generated IDs survive call-site moves. Translator review is required after source or context changes.
- Runtime tests compare FTL, GNU MO and Rust entries. They cover terms, attributes, exact numbers, selectors, malformed catalogs, explicit parent fallback and equal-to-source translations. Static lookup compiles without default features. Full evaluation still uses the standard library.
- Inherited catalog changes update bound widgets. Flex, Grid and Stack mirror logical child slots and preserve physical padding. Absolute positioning stays physical. The reader explicitly isolates document layout from chrome direction.
- The five-language editor test checks IME, focus, selection, undo, source bytes, visible captions and AccessKit names. A mixed Hebrew and Latin link test checks pointer hits and visual caret movement. The demo bundles [Noto Sans Tamil](https://github.com/google/fonts/tree/main/ofl/notosanstamil) with its [license](../../../examples/common/fonts/OFL.txt). Existing monochrome emoji tests establish glyph coverage only. Color font rendering remains separate.
- The native window presented before input and passed resize. Live Weblate exchanges, spoken VoiceOver output, translation review by native speakers and target-platform evaluation remain unverified. Carry catalog startup, binary size and switching costs into the resource optimization phase.

### Localization follow-up

Press **F5** in either `markdown-window-ecs` or `list-window`. The chat keeps an open menu, its commands and focus across a switch. The list widget formats position and selection descriptions for the macOS adapter. Other platforms retain the structured set metadata. Each example owns its catalog and includes the messages of its providers.

- [Bound labels](../../../crates/syna-widgets/src/localization.rs) pass language and base direction to Parley for measurement and layout. Both participate in the [shaping cache](../../../crates/syna-text/src/lib.rs). Plain document text keeps automatic direction.
- The [two-view test](../../../crates/syna-markdown-view/tests/accessibility.rs) exposed stale editor labels during composition. Incremental accessibility updates now include changed labels. Changing the catalog also refreshes offscreen blank cells.
- [Reader checks](../../../examples/markdown-window-ecs/src/reader.rs) exercise reading order and table navigation in Arabic and Hebrew interfaces, mixed-direction caret movement, Tamil grapheme editing and expanded captions at 340 × 300. [Catalog tests](../../../crates/syna-l10n/tests/messages.rs) cover filename isolation and migration of stale Fluent references.
- The [extractor tests](../../../crates/syna-l10n-macros/src/main.rs) compare both domains with their source calls and report stale and missing generated keys in the four translated demo catalogs. These checks run locally. A Weblate exchange and human review remain open.

**Color emoji evaluation.** The [paint test](../../../examples/list-window/src/editing_tests.rs) verifies ink for ✅. The bundled Noto Emoji face has outlines and no color tables. The macOS Apple Color Emoji file on this host has two faces with `sbix` bitmap strikes. [Text::new](../../../crates/syna-text/src/lib.rs) rejects collections and [font submission](../../../crates/syna-render/src/cpu.rs) uses face zero. Color output remains unsupported in this configuration. A future implementation needs a compatible single-face color font or face selection through shaping and rendering, plus CPU and GPU pixel checks.

### Translator-controlled status bar

The demo passes `tr!("{count} words")` and `tr!("Last edited by {author}", author = "Alex", gender)`. One random choice at startup determines the demo editor’s gender for the process. The Hebrew translation selects the verb. The Arabic translation selects all six plural categories. Press **F2** and edit the document to exercise 0, 1, 2, 3, 11 and 100 words. The count includes Unicode words in committed Markdown source, including link destinations. Splices recount only affected lines, and undo restores the cached count.

The [catalog guide](../../../crates/syna-l10n/README.md#refresh-the-reader-fixtures) explains regeneration. The same status labels reach the accessibility tree through the standard widget path. At narrow widths the status sits above the footer controls.

### Reproduce the host check

Run `cargo run -p markdown-window-ecs --all-features -- --locales` from the workspace root. Inspect `target/reader-{en,es,ta,ar,he}.png`. The replay renders the same English Markdown with five sets of controls. It checks that an unchanged follow-up frame produces no transaction.

Before adding the status bar, on Apple M3 in the debug profile, the first switch to each language took 1.90–4.09 ms. Across 100 cached switches the UI update and accessibility snapshot took 1.65 ms p50, 1.79 ms p95 and 1.86 ms p99. Image generation, GPU submission and presentation were outside the timer. The CPU replay was running concurrently. These measurements do not establish a release frame rate.

The localized Arabic reader matched a fresh CPU render at 1× and 1.5×. The general GPU replay also passed at both scales. Debug scrolling exceeded the 8.33 ms target at both sizes. Repeat in release for the resource optimization phase.

With the status bar and paragraph locale bindings enabled, the all-features debug replay on the same host measured 3.91–8.23 ms for first switches. Across 100 cached switches the UI and accessibility work took 3.19 ms p50, 4.41 ms p95 and 4.58 ms p99. The workload and build features changed, so repeat both configurations in release before attributing the difference.

[Phase 35.4](35-resource-optimization.md#localization-and-shipping-size) compares release switches with and without the status labels, holding paragraph locale bindings constant.
