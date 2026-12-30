# 0106 — Variable rows and parent-sized viewports

Accepted 2026-12-30 for [virtual layouts](../plan/virtual-layouts.md).
Extends [0070](0070-viewport-resize.md) and [0081](0081-flutter-viewport.md).

Use both explicit measurement and automatic measurement of mounted widgets.
Keep the fixed extent fast path. Index rows in syna-layout-viewport and share
corrections, measurement validity and anchor calculations with KeyedList.
The largest cell determines the grid row extent. Preserve the leading key
and pixel offset as estimates change.

Keep explicit sizes and offer automatic parent allocation. Shrink-wrap is
opt-in and uses estimated totals until measured, subject to parent constraints.
An unbounded main axis can require mounting the entire collection.
