# Running Syna on Linux

Run commands from the workspace root with Cargo, a native linker and a
Wayland or X11 desktop. Install a Vulkan loader and a Vulkan driver for the
GPU. The desktop builds use winit, xkbcommon and the Wayland or X11 client
libraries. Run `cargo xtask linux-smoke` directly or use `just linux-smoke`.

On Fedora-based Nobara 44, the `rustup` RPM provides `rustup-init`.
For a new Rust installation, initialize the toolchain as your regular user
and load Cargo into the current Bash session.

```sh
sudo dnf install rustup just
rustup-init -y --profile minimal --component clippy,rustfmt
source "$HOME/.cargo/env"
```

To launch a demo with Vulkan, run either command below.

```sh
WGPU_BACKEND=vulkan cargo run -p host-demo
WGPU_BACKEND=vulkan cargo run -p markdown-window-ecs
```

Substitute any package below. A normal window stays open until closed.
The readers and PDF viewer have bundled samples. Pass a local path after
`--` to open a document.

| Demo | Cargo packages |
| --- | --- |
| Counters and chat | `host-demo`, `counter-window`, `list-window` |
| Catalog and search | `app-center`, `a2ui-search`, `a2ui-search-syna` |
| Documents and tools | `pdf-window`, `ui-editor` |
| Markdown | `markdown-window-ecs`, `markdown-window-syna`, `markdown-window-flutter`, `markdown-window-dioxus`, `markdown-window-leptos`, `markdown-window-gtkbuilder`, `markdown-window-qml`, `markdown-window-qtdesigner`, `markdown-window-slint` |
| Console | `counter`, `declarative` |

The optional MCP reader is built with `just mcp-build`. Run
`target/debug/markdown-mcp` from an MCP client that keeps stdin open,
or use `--listen` with a new private socket directory for local attachment.

## Verify the desktop paths

```sh
just linux-smoke
env -u WAYLAND_DISPLAY -u WAYLAND_SOCKET just linux-smoke
```

The first command uses winit's session selection. The second uses X11
when `DISPLAY` is set, typically through XWayland on a Wayland desktop.
The recipe builds once, forces Vulkan and runs each demo sequentially.
Windows can take focus. Leave them undisturbed and allow floating windows
so the resize checks can reach their requested sizes. Each demo has a
60-second timeout. Set `SYNA_TRACE_PRESENT=1` to log the adapter, driver
and frame timings.

The native adapter stays in `syna-host-winit` under
[ADR 0055](agentic/adr/0055-portable-host.md). The standalone
`counter-window` uses its own winit loop. Both use Vello through
`syna-wgpu`. The two console demos retain their existing behavior.

## Linux checks on 2026-12-24

All 17 windowed demos and both console demos passed on Ubuntu 26.04.1
GNOME Wayland and again through XWayland. The debug builds used Vulkan
on an AMD Radeon R9 200 / HD 7900 Series (RADV TAHITI), Mesa 26.0.8.
GNOME reported 2560×1440 at 59.95 Hz and 1× scaling. The optional
`markdown-mcp` window also returned 80 nodes on the first `ui_tree`
page and exited on stdin EOF on both paths.
The counter exercised scripted input and resizing. All nine readers
reported presentation after resizing and a simulated IME edit.

The same 19 demos passed on Nobara 44 (Fedora 44 based) with KDE Plasma
6.8.4 at 170% scaling on Wayland and XWayland. Both runs used Vulkan on
an NVIDIA GeForce RTX 5080 with driver 620.85.02. The MCP reader returned
80 nodes and exited on stdin EOF on each path.

On XWayland the Markdown readers initially timed out waiting for an exact
520 logical pixel width. The compositor returned 883×1019 physical pixels
for a 520×600 logical request. The smoke check now allows one physical
pixel of rounding on each axis and still waits for a new frame.

Native Xorg, manual clipboard and IME interaction, Orca and
[120 Hz pacing](agentic/adr/0072-windows-baselines.md) remain unverified.
