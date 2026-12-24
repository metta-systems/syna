# Syna developer tasks

Run these commands from the workspace root. Cargo builds the task runner
automatically. Just provides shortcuts for the same tasks.

| Cargo command | Just shortcut | What it does |
|---|---|---|
| `cargo xtask check-deps` | `just check-deps` | Check the facade dependency rule |
| `cargo xtask host-headless` | `just -f Justfile.testing host-headless` | Check the portable dependency graph and run the host replay |
| `cargo xtask markdown-compare` | `just -f Justfile.testing markdown-compare` | Compare reader captures and keyboard traces across 16 configurations |
| `cargo xtask crates` | `just crates` | Check dependencies and refresh [the diagrams](../doc/crates.md) |
| `cargo xtask windows-smoke [seconds]` | `just windows-smoke` | Build and run the [Windows demos](../doc/windows.md) |
| `cargo xtask linux-smoke [seconds]` | `just linux-smoke` | Build and run the [Linux demos](../doc/linux.md) with Vulkan |
| `cargo xtask web-tools` | `just web-tools` | Install the pinned WASM packager locally |
| `cargo xtask web-build [profile]` | `just web-build` | Package the demos using the dev profile by default |
| `cargo xtask web-dom-build` | `just web-dom-build` | Package the release DOM comparison |
| `cargo xtask serve [port]` | — | Serve the existing bundle on loopback, default port 8080 |

Run `just -f Justfile.testing headless` for the host, counter, chat, keyboard
and Markdown replays together. On Windows this recipe and `just web` use
Windows PowerShell and Cargo without requiring Git Bash or Cygwin.

The desktop tasks need a graphical session. The default timeout is 60 seconds
per program. For the [web demos](../crates/syna-host-web/README.md), install
the Rust WASM target first. Use `just web` (also `just web-profile`) for
optimized demos, `just web-dev` for unoptimized builds and `just web-dom`
for the DOM comparison. Each shortcut packages and serves the files.
