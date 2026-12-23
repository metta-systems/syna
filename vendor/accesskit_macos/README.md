# AccessKit macOS adapter

This is the macOS adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the Cocoa `NSAccessibility` protocol.

## Known issues

- The selected state of ListBox items is not reported ([#520](https://github.com/AccessKit/accesskit/issues/520))

## Syna patch

Vendored from the crates.io release of `accesskit_macos` 0.27.3, upstream commit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8`. The workspace patch adds the AppKit cell row and column range methods and their selector guards in `src/node.rs`. All other Rust source files are unchanged.

Remove the patch when the upstream adapter passes `cargo test -p syna-a11y-accesskit --test native_table` on macOS and the sample table exposes correct coordinates for all twelve cells.
