# AccessKit macOS adapter

This is the macOS adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the Cocoa `NSAccessibility` protocol.

## Known issues

- The selected state of ListBox items is not reported ([#520](https://github.com/AccessKit/accesskit/issues/520))

## Syna patch

Vendored from the crates.io release of `accesskit_macos` 0.27.3, upstream commit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8`. The workspace patch adds the AppKit row index, cell row and column ranges, and their selector guards in `src/node.rs`. Grid rows use the AppKit table row subrole and report selection via AXSelectedRows. Cells with a single label repeating the same text expose the value on that label only and reference it through AXTitleUIElement. AXSelectedCells follows row selection unless a cell specifies its own state. AXCellForColumnAndRow resolves coordinates to the same cells, including spans. In `src/event.rs`, a focused read-only single-selection grid requests a spoken summary when its selected row changes. VoiceOver was silent on AXSelectedRowsChanged alone. Recheck for duplicate speech when updating the adapter.

The AXSelectedText setter forwards the replacement string to the existing ReplaceSelectedText action. Only enabled, editable nodes with text ranges and that action accept replacements.

Remove the patch when the upstream adapter passes `cargo test -p syna-a11y-accesskit --test native_table` and `just macos-a11y` on macOS, including table coordinates and selected text replacement.
