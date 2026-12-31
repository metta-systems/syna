# ADR 0034 — Virtualize Markdown tables as whole grids

Accepted 2026-12-18 for [phase 23](../plan/23-custom-components.md). Extends [independent layouts](0029-independent-layouts.md) and [the Markdown view](0030-markdown-view.md).

The user chose option A. Keep one keyed document block per table. When it intersects the viewport, mount one Grid with a direct child for each cell and attach GridPlacement to those children. Removing the block from the viewport releases the entire subtree.

The parser retains cell source and display ranges, column alignments and inline content. Use equal fractional columns initially so narrowing the viewport wraps text. Measure each row at its allocated widths before computing the document scroll extent. The tallest cell determines row height. Use the same slots for painting and pointer and caret geometry.

Keep the active cell editable in place. Reveal the table source when the caret enters structural syntax. Expose rows, column headers and cells in the reading tree. Keep the editor's existing source offsets.

Option B would virtualize individual rows and require synchronizing tracks across different grids. Revisit it if large-table measurements justify the additional complexity. Check alignment after resizing, cell edits and undo, scroll anchoring, accessibility and remounting.

## macOS adapter compatibility

AccessKit macOS 0.22.2 maps both `Grid` and `Table` to `AXTable`, but only `Grid` enables the native row query. Its item enumeration includes `TreeItem` (mapped to `AXRow`) and skips `Row`. The [shared backend](0035-accessibility.md) therefore uses a read-only `Grid` with `TreeItem` children on macOS. These are the names shown in the AccessKit inspector. Other hosts retain `Table` and `Row`. When upgrading the adapter, verify native row enumeration and cell values before removing this workaround.

Each cell contains a static text child so VoiceOver can enter the cell and read it. Keep a single text run for the whole table to preserve document selection offsets. Verify both the native row list and the focused text child when testing an adapter upgrade.

In reading mode with AccessKit active, Right enters the first cell and Left enters the last. Within the table, Left and Right follow reading order across rows. Up and Down stay in the same column. Moving past an edge in the direction of travel continues to the adjacent block. These bindings apply to keys delivered to the viewer. VoiceOver can handle its own navigation commands first.

The workspace [macOS adapter patch](../../../vendor/accesskit_macos/README.md) exposes the cell index ranges used by VoiceOver. Both APIs count from zero. A missing span means one track. The [native regression test](../../../crates/syna-a11y-accesskit/tests/native_table.rs) checks that AppKit permits both queries and returns the expected offsets and spans.

The 2026-12-23 upgrade to `accesskit_macos` 0.27.3 retains the cell index patch. The upstream adapter still omits both selectors. Run `cargo test -p syna-a11y-accesskit --test native_table` when updating the patch.

## Whole-row selection in reading mode

Updated 2026-12-31 after comparing VoiceOver with an AppKit NSTableView in phase 50.2. Keep row selection independent of the cell cursor. At table focus, select the first row when arriving from above or the last when arriving from below. Plain Up and Down move the selection with focus on the table. At either edge continue to the adjacent block. Once a cell has focus, retain the cell navigation rules above. Let the screen reader handle its own interaction shortcuts.

Use the keyed RowSelection in syna-widgets. The Markdown view paints the selected cells with the theme selection color and exposes the same state on the row. Preserve this selection across cell focus changes. Clear it on leaving the table or switching to editing. The accessibility backend publishes native selection changes so the screen reader can choose the announcement.
