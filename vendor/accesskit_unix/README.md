# AccessKit Unix adapter

This is the Unix adapter for [AccessKit](https://accesskit.dev/). It exposes an AccessKit accessibility tree through the AT-SPI protocol.

## Compatibility with async runtimes

While this crate's API is purely blocking, it internally spawns asynchronous tasks on an executor.

- If you use tokio, make sure to enable the `tokio` feature of this crate.
- If you use another async runtime or if you don't use one at all, the default feature will suit your needs.

## Syna patch

Vendored from the crates.io release of `accesskit_unix` 0.24.2, upstream commit `6d0a5fef47a2b4a4395b8689eb6db9d35874f7f8`. The workspace registers Table and TableCell in `src/atspi/bus.rs`. The implementations in `src/atspi/interfaces/table.rs` use the [common adapter](../accesskit_atspi_common/README.md) to return existing accessible objects, zero-based indices, spans, headers and row selection. Selection mutations are unsupported. The libatspi 2.60.4 client expects four integers for GetRowColumnSpan.

Remove the patch once the upstream adapter passes `just linux-a11y`, including Orca cell navigation and column header queries.
