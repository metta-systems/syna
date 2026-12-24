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
windows-smoke: build
    powershell.exe -NoProfile -ExecutionPolicy RemoteSigned -File examples/windows-smoke.ps1

# Launch every desktop demo on Linux Vulkan and run both console demos.
linux-smoke: build
    #!/usr/bin/env bash
    set -euo pipefail
    export WGPU_BACKEND=vulkan
    target=$(cargo metadata --no-deps --format-version 1 | python3 -c 'import json, sys; print(json.load(sys.stdin)["target_directory"])')
    for demo in counter declarative host-demo counter-window list-window app-center \
                a2ui-search a2ui-search-syna pdf-window ui-editor \
                markdown-window-{ecs,syna,flutter,dioxus,leptos,gtkbuilder,qml,qtdesigner,slint}; do
        echo "Running $demo"
        args=(--smoke)
        case "$demo" in counter|declarative) args=() ;; esac
        timeout --kill-after=5s 60s "$target/debug/$demo" "${args[@]}"
    done

# Keep the umbrella crate at the application boundary.
check-deps:
    python3 doc/crates.py

# Refresh the dependency arrows in doc/crates.md.
crates:
    python3 doc/crates.py --write

# Check all workspace targets.
clippy: check-deps
    cargo clippy --workspace --all-targets

# Run workspace tests.
test:
    cargo test --workspace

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
    cargo install wasm-bindgen-cli --locked --version 0.2.130 --bin wasm-bindgen --root target/web-tools

# Package each application independently so a page loads only its chosen adapter.
web-build profile="dev": (_web-module "host-demo" "counter" profile) (_web-module "a2ui-search" "a2ui-search" profile) (_web-module "a2ui-search-syna" "a2ui-search-syna" profile) (_web-module "markdown-window-ecs" "markdown-window-ecs" profile)
    cp examples/host/web/*.html examples/host/web/*.js examples/markdown-common/sample.md target/web/

_web-module package name profile:
    cargo build --profile {{quote(profile)}} --target wasm32-unknown-unknown -p {{quote(package)}} --example web-{{quote(name)}} --no-default-features
    target/web-tools/bin/wasm-bindgen --target web --out-dir target/web target/wasm32-unknown-unknown/{{ if profile == "dev" { "debug" } else { quote(profile) } }}/examples/web_{{quote(replace(name, "-", "_"))}}.wasm

# Produce the headless reference frames for apps-check.html?reference.
web-reference:
    cargo run -p markdown-window-ecs --no-default-features --features headless -- --compare target/web/reference

# Serve only the packaged demo and browser checks.
web port="8080": web-build
    python3 -m http.server {{quote(port)}} --bind 127.0.0.1 --directory target/web

# Serve optimized editing measurements and integration checks.
web-profile port="8080": (web-build "release")
    python3 -m http.server {{quote(port)}} --bind 127.0.0.1 --directory target/web

# Compare native HTML with the release canvas search form at /dom.html?check.
web-dom-build: (_web-module "a2ui-search" "a2ui-search" "release")
    cargo run --quiet -p a2ui-search --example dom-fixture
    cp examples/a2ui-search/web/dom.* target/web/

web-dom port="8080": web-dom-build
    python3 -m http.server {{quote(port)}} --bind 127.0.0.1 --directory target/web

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
