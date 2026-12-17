# ADR 0016 — Flexible rows and columns

Accepted on 2026-12-17 for [phase 11](../plan/11-flexible-layout.md).

Use logical f32 pixels and intrinsic, fixed or flexible sizes with minimum and maximum limits. Split free space by grow weight and deficits by shrink weight. Freeze children at their limits and redistribute the remainder. Unbounded axes take their natural size. Clip unresolved overflow and remeasure text at the allocated width.

Keep fractional coordinates through layout. Round shared edges at rasterization. Support nested rows and columns, padding, gaps, start, centre, end, stretch and row baselines. Defer percentages, wrapping of flex lines, scrolling containers and grid.

[ADR 0029](0029-independent-layouts.md) supersedes the following crate placement.

Keep the algorithm in syna-layout, tracked properties in syna-core and builders in syna-widgets. Preserve [fixed viewport isolation](0008-layout-and-scheduling.md). A fresh layout and a seeded incremental trace must agree on geometry, clips and targets.
