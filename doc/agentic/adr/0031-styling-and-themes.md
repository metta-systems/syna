# ADR 0031 — Typed semantic tokens and component styles

Accepted on 2026-12-18 for [phase 24](../plan/24-styling-and-themes.md). Extends [typed properties](0007-typed-properties.md), [widget states](0015-widgets.md) and [independent adapters](0029-independent-layouts.md).

The user chose A for all three decisions.

1. Keep common tokens and color presets in `syna-theme`, depending on `syna-world`. Re-export through `syna`. Consumers own their typography, layout and mapping to visual properties.
2. Inherit tokens independently through the logical tree. A local literal or binding wins, then the nearest ancestor, world theme and descriptor default. Reset bypasses ancestors. Clear restores inheritance. Applying a color preset leaves text scale and local overrides intact.
3. Components map typed properties and interaction state to presentation. Preserve disabled, pressed, hovered and normal priority with independent focus. Framework adapters may supply their own helpers. A shared selector language and specificity rules remain outside this phase.

A component supplies styled values only on unclaimed visual fields. A literal, binding or explicit reset takes priority. Clearing the override lets the component supply its current style on the next update. Token changes schedule work through their consumers. The renderer receives resolved values only.
