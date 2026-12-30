# 0105 — Pen and touch share pointer routing

Accepted for the [prototype](../plan/pen-input.md) on 2026-12-30.

Use the existing pointer phases, coordinate system and capture IDs for
mouse, touch and pen. Keep platform types in adapters. The user requested
synthetic verification before pen hardware is available. A separate ink
event stream would duplicate targeting and exclude ordinary buttons.

Carry optional axes with each sample so a missing measurement differs from
zero. Store tilt in degrees and derive orientation when needed. Preserve
one primary hover target for widget styling. Touch has no persistent hover.
Native palm filtering and application gestures need real device traces.
