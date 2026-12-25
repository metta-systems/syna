# 0108 — Present an existing application window

Accepted 2026-12-27 for [phase 47](../plan/47-app-center.md).
Extends [0107](0107-client-decorations.md) and [0062](0062-host-services.md).

The user chose a reusable `WindowAction::Present` over an App Center
specific focus implementation. Keep the desktop launch protocol and URI
validation in [App Center](../../../examples/app-center/src/desktop.rs).
The session bus delivers the destination to the existing window mailbox.
The application can defer navigation until an active package review closes.

The [host](../../../crates/syna-host/src/lib.rs) carries a best-effort
request. The [winit adapter](../../../crates/syna-host-winit/src/lib.rs)
asks the window manager to restore and focus the window. Winit 0.30.13
implements Wayland focus as a no-op, so the adapter also requests attention
through the compositor there. An accepted request does not guarantee focus.
Headless tests can inspect the request without a native handle.

Verify delivery when minimized, preservation of a running transaction,
and that a launch without a destination keeps the current page.
