# 0099 — Windows MCP attachment

Accepted 2026-12-24 for [phase 45](../plan/45-mcp.md). Extends
[ADR 0098](0098-mcp.md) to Windows.

The user chose a short pipe name for both `--listen` and `--attach`.
A directory containing a pipe locator would preserve Unix path syntax
but require file permissions, cleanup and stale locator handling.
Keep the existing `Endpoint::Listen(PathBuf)` shape and interpret its
value as a single name on Windows. Unix keeps directory paths.

The [listener](../../../crates/syna-mcp/src/transport.rs) claims the first
pipe instance exclusively, rejects remote clients and grants access to the
process user SID. The [bridge](../../../crates/syna-mcp/src/main.rs)
checks the server process user SID before forwarding data. These checks
preserve the same-account trust model. A pipe name is public.

Serve one session at a time and reserve the next instance before serving
the current client. Disconnecting ends only that session. Verify duplicate
name rejection, invalid names, sequential clients and name reuse after
shutdown in the [attachment test](../../../crates/syna-mcp/tests/attach.rs).
