# AccessKit macOS adapter

This is the macOS adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the Cocoa `NSAccessibility` protocol.

## Known issues

- The selected state of ListBox items is not reported ([#520](https://github.com/AccessKit/accesskit/issues/520))

## Syna patch

Vendored from the crates.io release of `accesskit_macos` 0.22.2, upstream commit `5801c4a49ff9b2c9ec3f77b3c31272d0da4c5cd3`. The workspace patch adds the AppKit cell row and column range methods and their selector guards in `src/node.rs`. All other Rust source files are unchanged.

Remove the patch when the upstream adapter passes `cargo test -p markdown-window-ecs --test native_table` on macOS and the sample table exposes correct coordinates for all twelve cells.
