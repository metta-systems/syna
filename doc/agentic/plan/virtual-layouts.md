# Virtual layouts

[Decision 0106](../adr/0106-variable-viewports.md) · [Field notes demo](../../../examples/virtual-layouts/src/main.rs)

Run `cargo run -p virtual-layouts`. Resize the window and scroll past the
pinned header and two-column grid into 100,000 wrapping notes.

## Choosing a viewport

Use `CustomScrollView::auto()` in a bounded slot. In a vertical column,
give the viewport the remaining height with `Expanded::new(view)`. A nested
column needs a bounded height too. Keep `CustomScrollView::new(size)` when
the caller already knows the viewport dimensions.

For short collections, `.shrink_wrap(true)` requests the estimated content
length subject to parent constraints. An unbounded parent can allow the
entire collection to mount. Avoid this combination for large data sets.

## Choosing a row policy

Both SliverList and SliverGrid support three constructors.

- `builder` uses fixed strides and arithmetic indexing without per-row storage.
- `variable` accepts a measurement callback receiving the item index and
  available cell breadth after padding and gaps. Return the content length
  without the gap. This avoids waiting for mounted children.
- `estimated` queries mounted widgets after layout. Estimates include the gap.
  A grid row takes the largest cell extent, including a partial final row.

```rust
let rows = SliverList::estimated(100_000, 48., |index| {
    Text::new(format!("Observation {index}")).into()
}).keyed(|index| format!("observation-{index}"));
let view = Expanded::new(CustomScrollView::auto().sliver(rows));
```

For mutable data use stable model IDs as keys. The viewport preserves the
leading key and its local offset when possible. Finding a moved key can scan
the section. Keep durable state outside recycled widgets.

`Tree::frame` schedules follow-up frames for changed allocations and intrinsic
measurements. Manual drivers call `Tree::after_layout` in the layout callback
and `Tree::refine_viewports` after the final pass, rebuilding if it returns
true. Offscreen rows keep estimates, so total scroll length can change.

## Verification

- `cargo test -p syna-layout-viewport -p syna-flutters -p virtual-layouts`
  checks visible ranges, pinned overlap, fill, partial grids, resizing, keyed
  edits, focus, logical positions and return to idle.
- `cargo test --release -p syna-layout-viewport profile_visible_rows -- --ignored --nocapture`
  compares geometry over 10,000 scroll steps in a 100,000-item grid. A local
  run took 0.56 µs per fixed step and 7.09 µs per variable step with fresh
  measurement revisions. This excludes widget construction, shaping and paint.
