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

## Verify accessibility

Run `cargo test -p syna-a11y-accesskit --lib atspi_tests` on any desktop.
These tests send the Linux role mapping through AccessKit’s AT-SPI adapter
in process. They cover focus, selection, editing offsets, virtual list totals,
menu dismissal and control states. They do not connect to a session bus.

On Ubuntu, run `just linux-a11y` to repeat these checks and inspect live
Markdown, chat and UI Editor windows. The [Linux test](../crates/syna-a11y-accesskit/tests/linux.py)
uses Xvfb, a private D-Bus session, a temporary home and a separate X11
clipboard. It uses the system Python with PyGObject and AT-SPI introspection.
Install `xvfb`, `xauth`, `xdotool`, `xclip`, `dbus-daemon`, `python3-gi`,
`gir1.2-atspi-2.0`, `at-spi2-core`, `orca`, `speech-dispatcher` and
`speech-dispatcher-espeak-ng`. The recipe never replaces an existing reader.
If Orca is already running, the test uses `unshare` from `util-linux` to give
the test reader a private process namespace. On systems without unprivileged
user namespaces, run from a separate login without Orca.

The test checks paragraph and link focus, table and cell interfaces, header
relationships, row selection and all twelve coordinates. Starting at Vega,
Orca's Alt+Shift+Right, Down, Left and Up must reach Overhead, South,
Lagoon Nebula and Vega. Check the printed speech against the expected
100000 items, table values, coordinates and checkbox changes. Speech
Dispatcher sends audio to the ALSA null device. A successful exit confirms
the assertions and presence of Orca output. It does not certify speech accuracy.

For the live check, run Orca and an AT-SPI inspector in the same graphical
session as each demo. Record the session type, input method and Orca version.
Compare the inspector output with what Orca says for each step.

1. Run `cargo run -p markdown-window-ecs`. Navigate to Reading the sky.
   Check the column headers and move between Vega, Overhead and Naked eye.
   Record whether Orca can navigate by cell and report row and column positions.
   Press F2 to edit and select text containing Hebrew, an emoji and a combining
   accent. Check the selection and caret after leaving and returning to the field.
2. Run `cargo run -p list-window`. Use Home, End and Home. Check positions
   1, 100000 and 1 against a total of 100000. Open the message menu with
   Shift-F10, check the disabled command, then press Escape and verify focus
   returns to the message.
3. Run `cargo run -p ui-editor`. Toggle Blink caret twice and check both states.

The Linux desktop Markdown readers use the host font helper to append
available CJK fallback fonts. On Ubuntu, `fonts-droid-fallback` supplies
the standalone Droid Sans Fallback face used to check IBus Cangjie input.

Record results in [Phase 50.4](agentic/plan/50-desktop-accessibility.md#504--linux-and-orca).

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

Native Xorg, interactive Wayland accessibility and
[120 Hz pacing](agentic/adr/0072-windows-baselines.md) remain unverified.
See [phase 50.4](agentic/plan/50-desktop-accessibility.md#504--linux-and-orca)
for isolated X11 clipboard, IME and Orca results.
