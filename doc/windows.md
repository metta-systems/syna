# Running Syna on Windows

Use the Rust MSVC toolchain with the Visual Studio C++ build tools and
Windows SDK. Run these commands in PowerShell from the workspace root
in an interactive desktop session with a Direct3D 12 graphics driver.

```powershell
cargo xtask windows-smoke
```

With Just installed, `just windows-smoke` runs the same task. It builds the workspace and
discovers the default binaries under `examples` from Cargo metadata. It
runs `counter` and `declarative` directly and passes `--smoke` to each
desktop demo. Windows should open and close automatically. A nonzero
exit or a timeout fails the suite. Run `cargo xtask windows-smoke 120`
to allow two minutes per program on a slower machine.

To try a window interactively, run `cargo run -p counter-window` or
`cargo run -p markdown-window-ecs`. The standard Windows build includes
only DX12. Leave `WGPU_BACKEND` unset.

For the [phase 35 comparison](agentic/plan/35-resource-optimization.md#windows-host),
explicitly add Vulkan to the benchmark build. Run the same executable
twice so the backend filter is the only change.

```powershell
cargo build --locked --release -p syna-wgpu -p counter-window --features wgpu/vulkan
$env:WGPU_BACKEND = 'dx12'
.\target\release\counter-window.exe
$env:WGPU_BACKEND = 'vulkan'
.\target\release\counter-window.exe
Remove-Item Env:WGPU_BACKEND
```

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
