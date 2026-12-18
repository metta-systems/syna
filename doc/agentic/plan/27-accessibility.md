# Phase 27 — Framework accessibility

[Roadmap](../implementation-plan.md#27-framework-accessibility) · [Accepted decisions](../adr/0035-accessibility.md) · [Commands](../adr/0023-overlays-and-commands.md) · [Text positions](../adr/0024-editor-commands.md) · [Geometry](../adr/0027-transforms-and-compositing.md)

**Goal** — Mount two independent Markdown views alongside ordinary controls in one window. Both must be accessible without application code building a semantic tree.

## Implementation steps

1. **Capture existing behavior.** Preserve fixtures from the [chat adapter](../../../examples/list-window/src/accessibility.rs), [reader](../../../examples/markdown-window/src/reader.rs) and native table test before moving code. Record typing, scrolling, idle and animation costs with accessibility inactive and active.
2. **Build the portable model.** Add `syna-a11y` and expose it through `syna`. Reuse existing widget semantics. Define roles, names, values, states, logical reading order, bounds, text ranges, focus and actions. Scope identities by window, mounted owner and local key. Reject stale actions after removal or key reuse.
3. **Compose ECS properties and custom subtrees.** Extract standard controls automatically. Let a provider replace the semantic descendants of a mount so its visual labels do not appear twice. Preserve virtual children, transformed bounds, clipping and overlay ownership. Route actions through the existing input and command mechanisms.
4. **Add the optional backend.** Implement `syna-a11y-accesskit` with reusable window attachment, activation, updates and action translation. Centralize physical scaling, stable platform IDs, grapheme and UTF-16 conversions, and macOS list and table adaptations. Move native regression tests with the backend.
5. **Migrate both demos.** Start with built-in labels and buttons, then keyed lists, editors and menus in chat. Move reading and editing semantics into `syna-markdown-view`, including offscreen blocks, link activation, cell navigation, selection and IME. Leave app-specific content and bindings in the examples. Remove duplicate tree builders and platform workarounds.
6. **Connect the inspector.** Inspect the same composed snapshot used for delivery. Preserve the filtered AccessKit view when available, distinguish application focus from inspector selection and keep document text out of trace history.

## Acceptance checks

- Mount two views with overlapping local keys. Move focus, select Unicode text, edit and follow a link in one. Verify the other is unchanged. Unmount and remount one view, then replay an old action and verify it is ignored.
- Compare incremental updates with a full rebuild after scrolling, resizing, changing modes and recycling list rows. Check total list counts, menu focus restoration and table reading order.
- Verify native rows, individual text children and index ranges on macOS. Separately record VoiceOver navigation and speech. Keep [Linux and Vesper integration](../future-plan.md) independent.
- Build the portable path without AccessKit. Run [workspace validation](README.md#validation-across-phases) with the backend enabled. Compare p99 against 8.33 ms and check that animation-only updates avoid rebuilding unchanged document text.
