# Phase 17 — Accessible virtualized list

[Host plan](../implementation-plan.md) · [Retained widgets](../adr/0015-widgets.md) · [Input](../adr/0014-input-dispatch.md)

## Starting point

The [fixed-row prototype](../../../crates/syna-core/src/layout.rs) retains labels in the visible range and despawns departing entities. A [100,000-row test](../../../crates/syna-core/tests/layout.rs) checks surviving identity, binding teardown and a jump to the last row. The [phase 15 measurements](15-incremental-ui.md) explain why mounting offscreen bindings is costly.

## Decisions under [ADR 0022](../adr/0022-accessible-list.md)

- Build the example in a separate workspace package. Compose each row with public Syna controls and application-defined components. Keep the existing label helper working.
- Give items stable application keys. Store selection and keyboard focus independently of transient row entities. Use a single Tab stop for the list. Wheel scrolling preserves selection. Keyboard navigation reveals the active item.
- Expose portable list semantics to tests and translate them through AccessKit in the host package. Publish total count, position, selection, focus and bounds. Support navigation beyond mounted rows through list actions.

## Implementation and checks

1. Reconcile keyed variable-height row subtrees. Test partial rows, empty lists, shrinking data, reorder, repeated scrolls and resize. Keep live entities and binding edges proportional to viewport size.
2. Add wheel, arrow, Page Up, Page Down, Home and End handling. Route pointer, keyboard and accessibility activation through the same item identity. Reject stale actions after deletion or recycling.
3. Build a custom row outside the widget crate. Exercise a 100,000-item model with long labels and stable keys. Preserve the counter as a regression fixture.
4. Compare the portable semantic state and host adapter output before and after navigation. Verify offscreen navigation, focus restoration, action delivery and teardown. Report automated checks and screen-reader testing separately.
5. Replay scrolling at multiple scales and viewport sizes. Measure p50/p95/p99, live rows, binding evaluations and idle deadlines against the 8.33 ms frame budget.

## Run the demo

Run `cargo run --release -p list-window`. Scroll with the wheel or trackpad. Use arrows, Page Up, Page Down, Home and End to navigate. Click, Space and Enter toggle a saved message. Resize to rewrap the text.

The [demo](../../../examples/list-window/src/chat.rs) repeats eight message templates with unique keys and two generated RGBA landscape images. It measures each template once per width. The height table and key index scale with the model. Only visible rows retain entities, bindings and avatar transitions. Each avatar loops through two hops and a pause. Selection and activation restart that row’s animation. Reduced motion stops the loops. Saved state lasts for the session.

## Measurements before looping avatars

Apple M3, release build, phase 17 working copy based on parent d69250e8. Run `cargo run --release -p list-window -- --replay` for 600 scrolls of 32 logical pixels per case. UI times include reconciliation, layout, animation and extraction. PNG output in `target/chat-*.png` is outside the timed interval. The device scale applies during rasterization.

| Logical size and scale | Messages | Peak rows / entities | Binding evaluations total | UI p50 / p95 / p99 (µs) |
| --- | ---: | ---: | ---: | --- |
| 640 × 760 at 1× | 1,000 | 8 / 63 | 166 | 92 / 166 / 214 |
| | 10,000 | 8 / 63 | 166 | 70 / 99 / 105 |
| | 100,000 | 8 / 63 | 166 | 72 / 102 / 107 |
| 400 × 540 at 1.5× | 1,000 | 6 / 49 | 169 | 51 / 82 / 85 |
| | 10,000 | 6 / 49 | 169 | 51 / 81 / 84 |
| | 100,000 | 6 / 49 | 169 | 51 / 81 / 84 |

Each run checks one binding edge per live row and no animation deadline or submission after enabling reduced motion. The [widget tests](../../../crates/syna-widgets/tests/list.rs) check reorder, partial clips, shrinking data and stale input. Host tests compare AccessKit nodes and actions with portable state.

Run `cargo run --release -p list-window -- --gpu-replay` for 200 scrolls after one warm-up frame at 100,000 messages. Synchronous UI through offscreen Metal completion took 1.45 / 2.58 / 2.70 ms at 1× and 1.31 / 1.52 / 2.28 ms at 1.5× (p50 / p95 / p99). The final retained frame matched a full redraw within one level per channel, the variation observed between repeated full draws. These runs exclude native presentation, resize, initial indexing and assistive technology. They establish headroom against 8.33 ms for this workload. Actual display cadence remains unmeasured.

## Native checks

Run `cargo run --release -p list-window -- --smoke` on an unlocked desktop. It waits for presentation before navigating to the last message. The first run timed out with the session locked. On the unlocked desktop the first frame presented before input in 229 ms and navigation passed. Linux AT-SPI and Orca testing is tracked in the [future plan](../future-plan.md).

### VoiceOver numbering

The user confirmed that VoiceOver reads messages but announced “item 1 of 7” for a viewport with seven rows. The macOS adapter in `accesskit_macos` 0.22.2 builds `accessibilityRows` from published children and ignores the model count and index.

The [host fallback](../../../examples/list-window/src/accessibility.rs) exposes a group of actionable message buttons on macOS. Their labels include the one-based model position, total and selection. This trades native list navigation for explicit numbering while keeping the tree bounded. Other hosts retain list box roles. Tests check the first and last labels and renumbering after deletion. Verify the revised speech and navigation with VoiceOver. Revisit the fallback when the adapter supports virtual row counts.
