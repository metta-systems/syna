# Flutter layout coverage in Syna

Phase 37.3 compares the [Flutter layout catalog](https://docs.flutter.dev/ui/widgets/layout)
with the algorithms shipped in this workspace. The names below describe behavior.
A matching row does not imply identical Dart constructors, defaults or edge cases.

See the [native layout implementation plan](agentic/plan/37-native-layouts.md) for milestones and acceptance checks.

## Direct building blocks

| Flutter widgets | Syna implementation |
|---|---|
| Row, Column, Flex, Expanded | [Flex and FlexItem](../crates/syna-layout-flex/src/lib.rs) with an axis and weights. The adapter exposes Row, Column and Expanded. |
| Center, Padding, Stack | [Stack](../crates/syna-layout-stack/src/lib.rs), StackPlacement and Insets. Use centered alignment on both axes for Center. |
| Positioned | [AbsolutePlacement](../crates/syna-layout-absolute/src/lib.rs) inside Absolute. Overlay a separate absolute layer for mixed flow and pinned children. |
| CustomSingleChildLayout, CustomMultiChildLayout | Implement [LayoutAlgorithm](../crates/syna-layout/src/lib.rs) and supply its placement type. Syna can also consult child measurements when sizing the parent. |
| Transform | PaintStyle transforms affect painting and hit testing. Layout keeps the original measured bounds. |
| SliverFixedExtentList, SliverToBoxAdapter | [SliverList::builder and SliverToBoxAdapter](../crates/syna-flutters/src/tree/scroll.rs) accept explicit extents. |

## Partial equivalents

| Flutter widgets | Boundary |
|---|---|
| Align, Baseline | Stack offers discrete alignment and Flex aligns sibling baselines. Arbitrary fractional alignment, size factors and an explicit baseline offset require additional logic. |
| Container, SizedBox, ConstrainedBox, Flexible, Spacer, ListBody | Combine decoration, padding and flex item limits, weight and basis. Parent-specific placement rules differ from a box that modifies constraints for any child. |
| Table | [Grid](../crates/syna-layout-grid/src/lib.rs) has fixed, automatic and fractional tracks with spans. Table column policies and table semantics are separate concerns. |
| Offstage, IndexedStack | The navigator retains covered pages and filters input and semantics. A general subtree visibility policy with independent layout and focus behavior is missing. |
| CustomScrollView, GridView, ListView, SliverList, SliverGrid, SliverChildBuilderDelegate, SliverChildListDelegate | Mixed runs support indexed lazy construction and stable keys. Each run has one extent and lane count. The caller supplies viewport size. Syna's [KeyedList](../crates/syna-widgets/src/list.rs) supports variable heights separately. |
| SliverPadding | A gap or a padded child covers common cases. Per-edge scroll geometry needs separate handling. |

## No direct built-in equivalent

| Flutter widgets | Reproducible difference |
|---|---|
| [LayoutBuilder](https://api.flutter.dev/flutter/widgets/LayoutBuilder-class.html), [SliverLayoutBuilder](https://api.flutter.dev/flutter/widgets/SliverLayoutBuilder-class.html) | Put a reader in a split pane. Drag the divider without resizing the window. BuildContext.viewport stays fixed while local constraints change. |
| [Wrap](https://api.flutter.dev/flutter/widgets/Wrap-class.html), OverflowBar | Put three 100 px buttons in 240 px. Flex cannot move the third onto another run or switch to a column based on measured overflow. |
| AspectRatio, FractionallySizedBox, FittedBox | Keep a 16:9 preview inside a changing slot, use a fraction of available height or scale an arbitrary rendered child to fit. A fractional grid track divides remaining space among siblings. |
| IntrinsicWidth, IntrinsicHeight | Syna exposes intrinsic metrics, but lacks these general sizing wrappers. Try equalizing a row to the tallest child's intrinsic height under a width limit. |
| LimitedBox, [UnconstrainedBox](https://api.flutter.dev/flutter/widgets/UnconstrainedBox-class.html), OverflowBox, SizedOverflowBox | Pass a different bound to the child while preserving the parent's own size, or apply a maximum only along an unbounded axis. |
| Flow, CarouselView | A delegate can move children during painting or vary tile sizes continuously with scroll position. Fixed runs do neither automatically. |
| SliverFillRemaining, SliverPersistentHeader, SliverAppBar | Fill the viewport space left by earlier sections or pin and shrink a header as content scrolls. |
| CupertinoSliverNavigationBar, CupertinoSliverRefreshControl | Large-title collapse and overscroll refresh also require platform-specific controls and gesture behavior. |

## Using the adapter

The [reader](../examples/markdown-window-flutter/src/reader/screen.rs) uses ordinary
Syna placements. This declaration puts the document in the second column.

```rust
Layout::new(Grid::new(
    [Track::Fixed(224.), Track::Fraction(1.)],
    [Track::Fraction(1.)],
))
.child(outline)
.placed(GridPlacement::cell(0, 1), document)
```

Use [Component::new](../crates/syna-flutters/src/native.rs) for an existing Syna owner.
A stable sibling key retains the instance. The mount closure runs on creation only.
Borrow it through `tree.component_mut::<MarkdownView>("document")` for later operations.
Use unique lookup keys across the active page because key lookup searches depth first.
Call `tree.unmount(ui)` when removing a whole tree from a live UI.
