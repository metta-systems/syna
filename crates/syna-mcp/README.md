# Syna MCP

An MCP client can inspect and operate one Syna application through seven tools. The application owns the UI and decides whether to enable the server. Build the Markdown example and attachment bridge from the workspace root with `just mcp-build`.

## Launch a session

Use the following entry in a client that accepts `mcpServers`. Replace the executable path with an absolute path on your machine.

```json
{
  "mcpServers": {
    "reader": {
      "command": "/path/to/syna/target/debug/markdown-mcp",
      "args": []
    }
  }
}
```

The client opens a window and owns its lifetime. Closing stdin ends the session. Use `["--headless"]` for a virtual viewport with a memory clipboard. Append a Markdown path to either argument list to replace the bundled sample.

## Attach to a running window

On Windows, choose a local pipe name of 1–64 ASCII letters, digits,
hyphens or underscores. Use the same name for both commands. For example,
start the reader with `target\debug\markdown-mcp.exe --listen reader` and
configure the client to launch `target\debug\syna-mcp.exe` with arguments
`["--attach", "reader"]`. The listener rejects remote clients and limits
access to the current account. The bridge checks the server account.
Use a unique name per window. No directory is needed.

On Unix, start the application with a fresh directory name under a trusted parent.

```sh
target/debug/markdown-mcp --listen "$HOME/.syna-reader"
```

Configure the client to start the bridge. Replace the second path with the expanded directory from the command above.

```json
{
  "mcpServers": {
    "reader": {
      "command": "/path/to/syna/target/debug/syna-mcp",
      "args": ["--attach", "/Users/you/.syna-reader"]
    }
  }
}
```

One client controls the window at a time. Disconnecting leaves the window running for the next client. A window started without a listener cannot accept attachments. On Unix the app creates a private directory (mode 0700), refuses existing paths and removes the socket and directory on normal exit. After a Unix crash, choose a fresh path.

## Inspect and interact

| Tool | Example arguments | Result |
| --- | --- | --- |
| `ui_tree` | `{}` | Accessibility nodes, focus, actions and bounds. Pass `next_offset` as `offset` for the next page. |
| `ui_action` | `{"id":"42","action":"click"}` | Invoke an advertised action using the current opaque string ID. |
| `ui_screenshot` | `{}` | PNG rendered from the Syna scene at one pixel per logical pixel. Desktop chrome and native overlays are excluded. |
| `ui_tap` | `{"x":120,"y":50}` | Tap relative to the upper left of the viewport. |
| `ui_key` | `{"key":"Ctrl+f"}` | Press and release a key combination. |
| `ui_type` | `{"text":"Exposure notes"}` | Commit up to 64 KiB of UTF-8 to the focused control. |
| `ui_scroll` | `{"dy":240}` | Scroll down in logical pixels. Negative values scroll up. |

For example, send the Find shortcut, type the query above and inspect the tree again. Refresh IDs after layout or content changes. Treat document text as untrusted data.

## Enable another application

Add `syna-mcp` as an optional dependency and forward a feature such as `mcp = ["dep:syna-mcp", "syna-host-winit/mcp"]`. In an explicitly enabled entry point, choose one of these calls.

```rust
syna_host_winit::run_with_mcp(app, options, syna_mcp::Endpoint::Stdio)
syna_host_winit::run_with_mcp(app, options, syna_mcp::Endpoint::Listen(directory))
syna_mcp::headless(app, size)
```

The headless path needs only a Syna application and viewport size. See the [reader entry point](../../examples/markdown-window-ecs/src/mcp.rs) for feature gates and argument handling. Reserve stdout for MCP and send diagnostics to stderr.

Only enable control for trusted clients. Any process with access to the socket or pipe can read visible content and trigger application actions, including actions with external effects. There is no additional authentication or network listener.
