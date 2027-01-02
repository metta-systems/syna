set windows-shell := ["powershell.exe", "-NoLogo", "-NoProfile", "-Command"]

default:
    @just --list

# Format workspace targets and shared Rust files loaded with include!
[positional-arguments]
fmt *args:
    cargo +nightly fmt --all -- "$@"
    rustfmt +nightly --edition 2024 "$@" \
        examples/declarative/toolbar_import.rs \
        examples/markdown-common/checks/headless.rs \
        examples/markdown-common/checks/reader.rs \
        examples/markdown-common/declarative/entry.rs \
        examples/markdown-common/declarative/generate.rs \
        examples/markdown-common/declarative/xml_reload_tests.rs

# Rustfmt preserves missing blank lines between adjacent declarations.
fmt-check:
    #!/usr/bin/env bash
    set -euo pipefail
    just fmt --check
    find crates examples -name '*.rs' -exec awk '
        function report(message) {
            print FILENAME ":" FNR ": " message
            failed = 1
        }
        FNR > 1 && previous ~ /^ *}$/ {
            declaration = $0
            sub(/^ *(pub(\([^)]*\))? )?(async )?(unsafe )?/, "", declaration)
            if (declaration ~ /^(fn |impl[ <]|struct |enum |trait |mod |#\[(test|derive))/)
                report("add a blank line before the declaration")
        }
        /^ *macro_rules! [[:alnum:]_]+\{/ { report("add a space before the macro body") }
        { previous = $0 }
        END { exit failed }
    ' {} +

# Build the workspace.
build:
    cargo build --workspace

# Launch Windows desktop demos and run both console demos.
windows-smoke:
    cargo xtask windows-smoke

# Launch every desktop demo on Linux Vulkan and run both console demos.
linux-smoke:
    cargo xtask linux-smoke

# Keep the umbrella crate at the application boundary.
check-deps:
    cargo xtask check-deps

# Refresh the dependency arrows in doc/crates.md.
crates:
    cargo xtask crates

# Check all workspace targets.
clippy: check-deps
    cargo clippy --workspace --all-targets

# Run workspace tests.
test:
    cargo test --workspace

# Exercise Linux D-Bus actions and report Orca speech in an isolated X11 session.
[linux]
linux-a11y:
    cargo test --locked -p syna-a11y-accesskit --lib atspi_tests
    cargo build --locked -p markdown-window-ecs -p list-window -p ui-editor
    /usr/bin/python3 crates/syna-a11y-accesskit/tests/linux.py

# Run macOS accessibility selectors and real window actions (requires Accessibility permission).
[macos]
macos-a11y:
    cargo test -p syna-a11y-accesskit --test native_table
    cargo test -p syna-host-winit voice_over
    cargo build -p markdown-window-ecs -p list-window -p ui-editor
    swift crates/syna-a11y-accesskit/tests/desktop.swift

# Regenerate localization templates, lookup keys and test catalogs, then verify them.
l10n:
    #!/usr/bin/env bash
    set -euo pipefail
    command -v msgfmt >/dev/null || { echo "Install GNU gettext for msgfmt." >&2; exit 1; }
    reader=examples/markdown-window-ecs
    chat=examples/list-window
    data=crates/syna-l10n/tests/data
    stage=$(mktemp -d)
    trap 'rm -rf "$stage"' EXIT

    extract_messages() {
        cargo run --quiet --bin syna-extract-messages -- "$@"
    }

    # Stage all outputs before replacing any checked-in files.
    sources=("$reader/src/reader.rs" "$reader/src/reader/find.rs" examples/markdown-window-syna/src/reader.syna crates/syna-markdown-view/src/accessibility.rs
             examples/markdown-window-flutter/src/reader.rs examples/markdown-window-flutter/src/reader/screen.rs
             examples/markdown-window-{dioxus,leptos}/src/frontend.rs)
    extract_messages ftl "${sources[@]}" > "$stage/source.ftl"
    extract_messages rust "${sources[@]}" > "$stage/keys.rs"
    extract_messages ftl examples/declarative/ui/*.syna > "$stage/toolbar.ftl"
    extract_messages rust examples/declarative/ui/*.syna > "$stage/toolbar.rs"
    extract_messages ftl examples/app-center/src/screens.rs > "$stage/store.ftl"
    extract_messages rust examples/app-center/src/screens.rs > "$stage/store.rs"
    chat_sources=("$chat/src/chat.rs" "$chat/src/chat/menu.rs" "$chat/src/accessibility.rs" crates/syna-widgets/src/accessibility.rs)
    extract_messages ftl "${chat_sources[@]}" > "$stage/chat.ftl"
    extract_messages rust "${chat_sources[@]}" > "$stage/chat.rs"
    for source in "examples/markdown-common/locales/ar.ftl" "examples/markdown-common/locales/he.ftl" "$data/es.ftl"; do
        locale=$(basename "$source" .ftl)
        extract_messages table "$source" > "$stage/$locale.rs"
        extract_messages po "$source" | msgfmt -o "$stage/$locale.mo" -
    done

    cp "$stage/toolbar.ftl" examples/declarative/locales/source.ftl
    cp "$stage/toolbar.rs" examples/declarative/locales/keys.rs
    cp "$stage/store.ftl" examples/app-center/locales/source.ftl
    cp "$stage/store.rs" examples/app-center/locales/keys.rs
    cp "$stage/chat.ftl" "$chat/locales/source.ftl"
    cp "$stage/chat.rs" "$chat/locales/keys.rs"
    cp "$stage"/{source.ftl,keys.rs} "examples/markdown-common/locales/"
    cp "$stage"/{ar,he}.{rs,mo} "examples/markdown-common/checks/catalogs/"
    cp "$stage"/es.{rs,mo} "$data/"
    cargo test -p app-center -p declarative -p syna-l10n -p syna-l10n-macros -p markdown-window-ecs -p markdown-window-flutter -p markdown-window-dioxus -p markdown-window-leptos -p markdown-window-syna -p list-window

# Run application watched in dev mode with hot reload.
[positional-arguments]
dev package *args:
    shift && cargo run --locked -p syna-patch -- {{quote(package)}} -- "$@"

run-markdown-window-syna:
  cargo run --release -p markdown-window-syna

[positional-arguments]
run-pdf-window *args:
  cargo run --release -p pdf-window -- "$@"

[positional-arguments]
run-ui-editor *args:
  cargo run --release -p ui-editor -- "$@"

# Install the matching WASM packager locally, outside the served directory.
web-tools:
    cargo xtask web-tools

# Package each application independently so a page loads only its chosen adapter.
web-build profile="dev":
    cargo xtask web-build {{quote(profile)}}

# Produce the headless reference frames for apps-check.html?reference.
web-reference:
    cargo run -p markdown-window-ecs --no-default-features --features headless -- --compare target/web/reference

# Serve optimized demos so CPU canvas rendering stays responsive.
web port="8080": (web-build "release")
    cargo xtask serve {{quote(port)}}

# Use unoptimized WASM for faster development builds.
web-dev port="8080": (web-build "dev")
    cargo xtask serve {{quote(port)}}

alias web-profile := web

# Compare native HTML with the release canvas search form at /dom.html?check.
web-dom-build:
    cargo xtask web-dom-build

web-dom port="8080": web-dom-build
    cargo xtask serve {{quote(port)}}

# Build the opt-in Markdown MCP application and local attachment bridge.
mcp-build:
    cargo build --locked -p markdown-window-ecs --features mcp --bin markdown-mcp -p syna-mcp --bin syna-mcp

# Build the counter or Markdown reader for the ARM64 iOS simulator.
ios-build app="counter":
    bash examples/host/mobile/build-ios.sh {{quote(app)}}

ios-run device="booted" app="counter": (ios-build app)
    xcrun simctl install {{quote(device)}} target/mobile/Syna{{capitalize(app)}}.app
    xcrun simctl launch --terminate-running-process {{quote(device)}} dev.syna.{{app}}

# Sign and run the counter or Markdown reader on a paired iPhone.
ios-device device team bundle app="counter":
    bash examples/host/mobile/build-ios.sh {{quote(app)}} {{quote(device)}} {{quote(team)}} {{quote(bundle)}}

# Build a debug-signed ARM64 APK with the installed SDK and NDK.
android-build:
    bash examples/host/mobile/build-android.sh

android-run: android-build
    #!/usr/bin/env bash
    set -euo pipefail
    sdk="${ANDROID_HOME:-$HOME/Library/Android/sdk}"
    if [[ -z "${ANDROID_HOME:-}" && "$(uname -s)" == Linux ]]; then sdk="$HOME/Android/Sdk"; fi
    adb_bin="$sdk/platform-tools/adb"
    "$adb_bin" install --no-incremental -r target/mobile/counter.apk
    "$adb_bin" shell am start -W -n dev.syna.counter/dev.syna.host.SynaActivity

# Check Metta rendering and drive the counter through QEMU USB input.
metta-probe:
    python3 metta/probe.py

# Run the interactive counter. Optionally pass --keyboard VID:PID or --mouse VID:PID.
[positional-arguments]
metta-run *args:
    python3 metta/probe.py --display "$@"

# Assemble a physical Raspberry Pi image without QEMU flags.
metta-image:
    python3 metta/probe.py --hardware

# Upload to Vesper chainboot and follow the UART console.
metta-boot port: metta-image
    just --justfile ../vesper/Justfile chainofcommand
    cd ../vesper && target/debug/chainofcommand $(just --set chainboot_serial {{quote(port)}} --evaluate chainofcommand_args) --rate-reset false --kernel target/syna-hw/syna.bin
