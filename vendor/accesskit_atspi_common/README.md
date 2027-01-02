# AccessKit common AT-SPI translation layer

This crate contains common logic for translating between AccessKit and AT-SPI. It is shared by the AccessKit Unix adapter and the new, experimental GNOME accessibility stack (code-named Newton) which is based on pushing AccessKit tree updates to the assistive technology.

## Syna patch

Vendored from the crates.io release of `accesskit_atspi_common` 0.21.2, upstream commit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8`. The workspace patch reports a list's explicit set size on the list itself and keeps Component available for focusable nodes without mounted bounds. Orca asks for the name of the destination cell, so an otherwise unnamed cell uses its value. When a cell has one label that repeats that value, the AT-SPI focus state and events refer to the cell. Rows without a selection action retain their selected state without advertising Selectable.

`src/node/table.rs` resolves dimensions, coordinates, spans, selected rows and headers of indexed read-only tables against the current consumer tree. The companion [Unix adapter](../accesskit_unix/README.md) exposes the queries over D-Bus. When upgrading, recheck both patches with `cargo test -p syna-a11y-accesskit --lib atspi_tests` and `just linux-a11y`. Retire each change when upstream provides equivalent behavior. Check the generated speech for virtual list totals, missing cells and repeated text.
