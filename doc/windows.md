# Running Syna on Windows

Use the Rust MSVC toolchain with the Visual Studio C++ build tools and
Windows SDK. Run these commands in PowerShell from the workspace root
in an interactive desktop session with a wgpu-compatible graphics driver.

```powershell
cargo build --workspace
powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File examples/windows-smoke.ps1
```

With Just installed, `just windows-smoke` runs both commands. The script
discovers the default binaries under `examples` from Cargo metadata. It
runs `counter` and `declarative` directly and passes `--smoke` to each
desktop demo. Windows should open and close automatically. A nonzero
exit or a timeout fails the suite. Pass `-TimeoutSeconds 120` to the
script to allow two minutes per program on a slower machine.

To try a window interactively, run `cargo run -p counter-window` or
`cargo run -p markdown-window-ecs`. Leave `WGPU_BACKEND` unset for
automatic selection. To check a specific installed backend, set
`$env:WGPU_BACKEND = 'dx12'` or `$env:WGPU_BACKEND = 'vulkan'` before
launching. Clear the override with `Remove-Item Env:WGPU_BACKEND`.

## Attach an MCP client to a running reader

```powershell
cargo build --locked -p markdown-window-ecs --features mcp --bin markdown-mcp -p syna-mcp --bin syna-mcp
.\target\debug\markdown-mcp.exe --listen reader
```

Configure the client to launch `target\debug\syna-mcp.exe` with arguments
`["--attach", "reader"]` under the same Windows account. Use a distinct
name for each window. Disconnecting leaves the reader open for another
client. See the [MCP guide](../crates/syna-mcp/README.md) for permissions
and the alternative client-owned stdio session.
