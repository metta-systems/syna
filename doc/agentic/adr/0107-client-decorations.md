# 0107 — Application-drawn desktop window controls

Implementation choice for [phase 47](../plan/47-app-center.md), 2026-12-25.
Extends [0055](0055-portable-host.md) and [0062](0062-host-services.md).

The user requested the integrated Ubuntu title bar, including working window
controls. Follow the existing host request model. Applications can opt into
client decorations before window creation. Other applications retain native
decorations. A winit-only API would make widget callbacks depend on the
particular runner and prevent portable input replay.

The [host](../../../crates/syna-host/src/lib.rs) carries minimize, toggle
maximize and drag requests. Close uses the existing host lifecycle. The
[winit adapter](../../../crates/syna-host-winit/src/lib.rs) owns native
handles, tracks actual maximization and translates border presses into
native resizing. Dispatch drags during the originating pointer press.
App Center draws and labels its own controls on Linux and leaves other
platforms unchanged.

Test control actions and keyboard order headlessly, then exercise the
window manager in a private desktop. Check resize cursors, edge drags,
maximize and restore, minimize, title dragging and close. Repeat under
Wayland when validating compositor integration.
