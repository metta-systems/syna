# Phase 45 — MCP application control

[Decision 0098](../adr/0098-mcp.md) · [Client and application setup](../../../crates/syna-mcp/README.md)

Implemented launch for headless and winit applications and local attachment for Unix windows. The ECS Markdown reader exercises both paths.

**Check** Run `cargo test -p syna-mcp` for socket isolation, reconnect and cleanup. Run `cargo test -p markdown-window-ecs --features mcp --test mcp` for tool discovery, tree pagination, input, rendered output, invalid targets and shutdown. On macOS, launch a visible reader and repeat through two consecutive attachments. Verify that disconnecting preserves the window.

The [Windows follow-up](../adr/0099-windows-mcp.md) adds local named pipes.
Repeat the two-client check on Windows with a short name such as `reader`.
On 2026-12-24 the Windows x64 MSVC check inspected the running reader's
pipe and found a protected DACL with one entry for the current user.
After that probe disconnected, a bridge opened Find and typed
`Exposure notes`. A second bridge read the same value from the paginated
UI tree of the same window. The reader closed normally. No second Windows
account or remote machine was used. Mobile hosts remain outside this phase.
