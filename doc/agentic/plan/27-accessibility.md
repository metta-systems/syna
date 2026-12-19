# Phase 27 — Framework accessibility

[Roadmap](../implementation-plan.md#native-editing-and-accessibility) · [Accepted decisions](../adr/0035-accessibility.md) · [Commands](../adr/0023-overlays-and-commands.md) · [Text positions](../adr/0024-editor-commands.md) · [Geometry](../adr/0027-transforms-and-compositing.md)

**Goal** — Mount two independent Markdown views alongside ordinary controls in one window. Both must be accessible without application code building a semantic tree.

## Implementation steps

1. **Capture existing behavior.** Preserve fixtures from the [chat adapter](../../../examples/list-window/src/accessibility.rs), [reader](../../../examples/markdown-window-ecs/src/reader.rs) and native table test before moving code. Record typing, scrolling, idle and animation costs with accessibility inactive and active.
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

## Host results

Implemented under [ADR 0035](../adr/0035-accessibility.md). The default `syna` path exposes `a11y`. The normal dependency graph for Syna, widgets and Markdown view excludes AccessKit, winit and AppKit. Full dependency support for Vesper remains separate.

### Using the framework

- Keep one `syna::a11y::Window` per UI window. After layout call `ui.accessibility(&mut window, "Title", [])` for standard labels and buttons. A custom subtree replaces its owner's visual descendants. Give each semantic child a stable local key and retire it before reuse.
- For documents, supply `view.accessibility_update(&ui, &window)` for each mount. The [two-view fixture](../../../crates/syna-markdown-view/tests/accessibility.rs) also demonstrates complete snapshots. A stable revision keeps roles, actions and child order fixed. Scrolling updates visible geometry. Editing compares source lines, retaining unchanged runs until the line count changes.
- Enable `syna/accesskit` on the host. Attach `Adapter` before showing the window, forward winit events, and call `Adapter::event` for proxy events. Compose into `Bridge::window` inside `update_if_active` and return `bridge.update(scale)`. Dispatch requests by owner to the control or provider. The application decides which commands to run and how to open URLs.
- The inspector reads `bridge.snapshot()`. When the platform is inactive the accessibility tab can request a projection on demand. Presentation ticks update control geometry without rebuilding document text.

### Verification

The portable test exercised overlapping local keys, focus, Unicode edits, links, an ordinary button and stale requests after unmount. Backend tests compared incremental delivery with full reconstruction across scrolling, resize, scale, mode changes and IME. They checked recycled rows in a 100,000-item list and rejected partial selections inside oversized grapheme clusters. The native macOS test queried four rows, the text child and cell index ranges. Both native window smoke tests passed, including presentation after closing the inspector.

VoiceOver was off during verification. With it enabled, check reading order, enter the sample table and traverse all three columns. Verify spoken values and column indices, then confirm that chat announces positions against the full list.

### Timings

Run `SYNA_PROFILE_BLOCKS=10000 cargo test --release -p markdown-window-ecs --bin markdown-window-ecs phase27_profile -- --ignored --nocapture`. The fixture takes 100 samples after warmup on macOS arm64. Active measurements include composition and AccessKit translation. Idle means a requested frame with no mutations. Animation measures the geometry callback alone. Timings exclude native delivery, GPU work and presentation.

| Blocks | Accessibility | Idle p99 ms | Geometry p99 µs | Scroll p99 ms | Typing p99 ms |
| ---: | --- | ---: | ---: | ---: | ---: |
| 1,000 | Off | 0.053 | 0.042 | 0.184 | 0.881 |
| 1,000 | On | 0.081 | 0.334 | 0.231 | 0.985 |
| 10,000 | Off | 0.050 | 0.042 | 0.171 | 7.265 |
| 10,000 | On | 0.137 | 0.417 | 0.261 | 8.506 |
| 100,000 | Off | 0.120 | 0.042 | 0.440 | 88.660 |
| 100,000 | On | 0.686 | 0.417 | 0.808 | 97.503 |

The original example at 1,000 blocks measured 1.095 ms scrolling and 1.800 ms typing with accessibility active. The first shared implementation rebuilt all 10,000 blocks and measured 41.124 ms scrolling and 33.427 ms typing. Retention brought scrolling within the 8.33 ms budget. Large-document typing still exceeds it. A separate 100,000-block run peaked at 2,521,120,768 resident bytes for the entire test process. Per-node allocation and cache-miss counts were unavailable. Revisit full-source editing, tree memory and structural changes in the resource optimization phase.
