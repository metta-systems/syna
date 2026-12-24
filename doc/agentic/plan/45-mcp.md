# Phase 45 — MCP application control

[Decision 0098](../adr/0098-mcp.md) · [Client and application setup](../../../crates/syna-mcp/README.md)

Implemented launch for headless and winit applications and local attachment for Unix windows. The ECS Markdown reader exercises both paths.

**Check** Run `cargo test -p syna-mcp` for socket isolation, reconnect and cleanup. Run `cargo test -p markdown-window-ecs --features mcp --test mcp` for tool discovery, tree pagination, input, rendered output, invalid targets and shutdown. On macOS, launch a visible reader and repeat through two consecutive attachments. Verify that disconnecting preserves the window.

Windows attachment and mobile hosts remain outside this phase.
