# 0085 — Specialized layouts

Accepted 2026-12-22 for [37.6](../plan/37-native-layouts.md#376-results).

- **1A.** Extract section geometry and the cumulative extent index to
  `syna-layout-viewport`. Keep owner reconciliation, provider subscriptions and
  Flutter constructors in the adapter. Other frontends can use the same
  geometry without depending on widget lifecycles.
- **2B.** Support variable widths and weighted carousels. Changing weights
  during scrolling changes layout. Measure that work separately from paint.
- **3B.** A reusable Flow delegate reads measured child sizes and animation
  progress to place children at paint time. Route the result through shared
  transforms so hit testing and accessible bounds follow the visuals.
  Pure motion must leave measurement and arrangement idle.
