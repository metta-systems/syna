# Flutter layout coverage in Syna

Phase 37.3 compares the [Flutter layout catalog](https://docs.flutter.dev/ui/widgets/layout)
with the algorithms shipped in this workspace. The names below describe behavior.
A matching row does not imply identical Dart constructors, defaults or edge cases.

See the [native layout implementation plan](agentic/plan/37-native-layouts.md) for milestones and acceptance checks.

## Direct building blocks

| Flutter widgets | Syna implementation |
|---|---|
| Row, Column, Flex, Expanded | [Flex and FlexItem](../crates/syna-layout-flex/src/lib.rs) with an axis and weights. The adapter exposes Row, Column and Expanded. |
| [Wrap](../crates/syna-layout-wrap/src/lib.rs), [OverflowBar](../crates/syna-layout-overflow/src/lib.rs) | Use `Layout::new(Wrap::default())` or `Layout::new(OverflowBar::default())`. Wrap can flow vertically or horizontally. OverflowBar switches the entire row to a column. |
| [AspectRatio, FractionallySizedBox](../crates/syna-layout-sizing/src/lib.rs) | Fit a ratio within both axes, or center a child sized as a fraction of each finite maximum. |
| [FittedBox](../crates/syna-layout-fit/src/lib.rs) | Center and clip a subtree with any of the seven BoxFit modes. Use `Image::fitted(bitmap, BoxFit::Contain)` for a bitmap with a known source size. |
| [IntrinsicWidth, IntrinsicHeight](../crates/syna-layout-intrinsic/src/lib.rs) | Tighten one axis to the child's maximum intrinsic extent. An IntrinsicHeight around a row lets stretched siblings match the tallest wrapped label. |
| Center, Padding, Stack | [Stack](../crates/syna-layout-stack/src/lib.rs), StackPlacement and Insets. Use centered alignment on both axes for Center. |
| Positioned | [AbsolutePlacement](../crates/syna-layout-absolute/src/lib.rs) inside Absolute. Overlay a separate absolute layer for mixed flow and pinned children. |
| CustomSingleChildLayout, CustomMultiChildLayout | Implement [LayoutAlgorithm](../crates/syna-layout/src/lib.rs) and supply its placement type. Syna can also consult child measurements when sizing the parent. |
| Transform | PaintStyle transforms affect painting and hit testing. Layout keeps the original measured bounds. |
| SliverFixedExtentList, SliverToBoxAdapter | [SliverList::builder and SliverToBoxAdapter](../crates/syna-flutters/src/tree/scroll.rs) accept explicit extents. |

## Partial equivalents

| Flutter widgets | Boundary |
|---|---|
| [LayoutBuilder](../crates/syna-flutters/src/tree/responsive.rs) | Receives tight bounds for the local allocation. [App Center](../examples/app-center/src/screens.rs) uses this for the featured banner. Loose and unbounded measurement probes are unavailable. |
| Align, Baseline | Stack offers discrete alignment and Flex aligns sibling baselines. Arbitrary fractional alignment, size factors and an explicit baseline offset require additional logic. |
| Container, SizedBox, ConstrainedBox, Flexible, Spacer, ListBody | Combine decoration, padding and flex item limits, weight and basis. Parent-specific placement rules differ from a box that modifies constraints for any child. |
| Table | [Grid](../crates/syna-layout-grid/src/lib.rs) has fixed, automatic and fractional tracks with spans. Table column policies and table semantics are separate concerns. |
| Offstage, IndexedStack | The navigator retains covered pages and filters input and semantics. A general subtree visibility policy with independent layout and focus behavior is missing. |
| CustomScrollView, GridView, ListView, SliverList, SliverGrid, SliverChildBuilderDelegate, SliverChildListDelegate | Mixed runs support indexed lazy construction and stable keys. Each run has one extent and lane count. The caller supplies viewport size. Syna's [KeyedList](../crates/syna-widgets/src/list.rs) supports variable heights separately. |
| SliverPersistentHeader, SliverAppBar, SliverFillRemaining, SliverPadding | [Section geometry](../crates/syna-layout-viewport/src/lib.rs) supports pinned collapse, minimum fill and four-edge padding. App Center supplies its own header visuals. Floating headers, stretch and overscroll remain open. |
| SliverLayoutBuilder | Header and fill builders receive local geometry. Arbitrary replacement of a section during layout is unsupported. |
| CarouselView | [Carousel](../crates/syna-layout-viewport/src/carousel.rs) supports explicit widths and symmetric three-slot weights with snapping. Arbitrary weight sequences are open. |
| Flow | [Flow](../crates/syna-widgets/src/flow.rs) delegates transforms after measuring children with a regular layout. Sibling paint order remains fixed. |

## No direct built-in equivalent

| Flutter widgets | Reproducible difference |
|---|---|
| LimitedBox, [UnconstrainedBox](https://api.flutter.dev/flutter/widgets/UnconstrainedBox-class.html), OverflowBox, SizedOverflowBox | See the [toolbar and preview cases](agentic/plan/37-native-layouts.md#375-results) for clipped substitutes and missing policies. |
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

## Building from allocated size

Observe a stable pane with `let size = ui.observe_size(pane)`. Inside an ECS
binding, use `context.read(size)?` to get its optional size. Select an axis or
other layout property from the result. Equal outputs skip the follow-up pass.

For Flutter-style descriptions, use a parent with a definite allocation.

```rust
LayoutBuilder::new(|_, bounds| {
    if bounds.max().width >= 560. {
        Widget::label("Wide")
    } else {
        Widget::label("Compact")
    }
})
```

`Tree::frame` reconciles the selected child automatically. Custom frame loops
pass `|ui| tree.after_layout(ui)` to `Ui::update_frame_with_layout` and honor
the returned frame deadline. A newly mounted nested builder can need the next
frame. Avoid using the child to determine the observed pane's own size.
