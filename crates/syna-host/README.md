# Hosting a Syna application

The [counter](../../examples/host/src/lib.rs) uses one UI world and extractor for both backends. Its [entry point](../../examples/host/src/main.rs) selects the backend. Run it with `cargo run -p host-demo --features live-inspector` and press F12 to inspect the world and accessibility tree. Run `just host-headless` to verify the same client without desktop dependencies.

## Application callbacks

1. Implement `syna::host::Application` and `syna::messaging::Handler<Message, HostContext<'_>>`. Use a typed enum for worker results. Keep mutable UI state on the receiving side.
2. Save the messenger passed to `started` if another task needs to reach the window. Sending enqueues work. Handle `SendError::Full` and `SendError::Closed` according to the message's importance. Avoid blocking the owner for space.
3. Handle input in `event`. Coordinates and IME rectangles use logical units. Keep wheel lines distinct from pixel deltas. Use key text for typing and logical keys for commands. Clear composition and capture on focus loss.
4. Call `request_redraw()` after mutations. Use `request_frame_at` with an absolute timestamp on the same timeline as `host.now`. The earliest pending deadline wins. Return layout statistics and the incremental transaction from `frame`. Keep the extractor current so the backend can snapshot after rejection.
5. Override `semantics` for component providers. Desktop projection happens on demand. A presentation event carries a scene epoch, which may repeat on expose or animation. Resource retirement is separate.

## Backend responsibilities

Create a `Window` with a scheduler wake hook. Deliver the first viewport before input. Dispatch one bounded message batch before checking for due work. Supply a monotonic clock and a clipboard for each callback. Apply title and IME requests after callbacks. Pause presentation while hidden or zero-sized and redraw on restore.

A backend owns its surface, presentation transport, and retry policy. On a broken delta chain, mark recovery, wait for credit and submit an authoritative snapshot with outstanding animation commands. Report successful presentation and retire resources only when safe. Deliver `Closing` before releasing the window. See the [winit adapter](../syna-host-winit/src/lib.rs) and [headless adapter](../syna-host-headless/src/hosted.rs).
