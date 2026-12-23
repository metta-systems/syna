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

# Replay the PDF viewer twice without native window or file dialog dependencies.
pdf-headless:
    cargo run --locked -p pdf-window --no-default-features --features headless -- --headless examples/pdf-window/reader.kdl

# Build the workspace.
build:
    cargo build --workspace

# Check portable libraries and link the standalone counter replay without a window system.
wasm-check:
    cargo check --target wasm32-unknown-unknown -p syna
    cargo check --target wasm32-unknown-unknown -p syna -p syna-a2ui -p syna-markdown -p syna-markdown-view \
        -p syna-flutters -p syna-providers -p syna-declarative \
        --features syna/render,syna-declarative/runtime,syna-markdown-view/declarative
    cargo check --target wasm32-unknown-unknown -p syna --features wgpu
    cargo check --target wasm32-unknown-unknown --no-default-features \
        -p host-demo -p a2ui-search -p a2ui-search-syna -p markdown-window-ecs \
        --example web-counter --example web-a2ui-search --example web-a2ui-search-syna --example web-markdown-window-ecs
    cargo rustc --target wasm32-unknown-unknown -p host-demo --example wasm-counter --no-default-features --features headless -- -C strip=debuginfo

# Check all workspace targets.
clippy:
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

# Check the portable application without any desktop adapter.
host-headless:
    #!/usr/bin/env bash
    set -euo pipefail
    flags=(--locked -p host-demo --no-default-features --features headless)
    dependencies=$(cargo tree "${flags[@]}" --edges normal --prefix none)
    if grep -E '^(syna-host-winit|winit|wgpu|accesskit|arboard) ' <<< "$dependencies"; then
        echo "Desktop dependency in portable replay" >&2
        exit 1
    fi
    cargo run "${flags[@]}"

# Verify scripted CPU replays and save PNG and JSON checkpoints.
headless: host-headless
    cargo run --release --locked -p counter-window --features headless -- --headless examples/counter-window/counter.kdl target/headless
    cargo run --release --locked -p list-window --features headless -- --headless examples/list-window/chat.kdl target/headless
    cargo run --release --locked -p list-window --features headless -- --headless examples/list-window/keyboard.kdl target/headless
    cargo run --release --locked -p markdown-window-ecs --no-default-features --features headless -- --headless examples/markdown-common/keyboard.kdl target/headless
    just markdown-compare

# Validate standard Slint source independently (cargo install slint-compiler --version 1.19.1 --locked).
slint-check:
    slint-compiler -f rust examples/declarative/ui/toolbar.slint -o /dev/null
    slint-compiler -f rust examples/markdown-window-slint/src/reader.slint -o /dev/null

# Time warm document loading and construction through the first headless frame.
profile-import:
    #!/usr/bin/env bash
    set -euo pipefail
    for adapter in syna slint qtdesigner gtkbuilder gtk3 qml; do
        package=markdown-window-${adapter/gtk3/gtkbuilder}
        features=headless
        if [[ $adapter == gtk3 ]]; then features+=,gtk3; fi
        for mode in generated runtime; do
            echo "$adapter $mode"
            cargo test --release --locked -p "$package" --no-default-features --features "$features,$mode" phase36_startup -- --ignored --nocapture
        done
    done

# Exercise each delivery mode independently, including parser-free generation.
markdown-compare:
    #!/usr/bin/env bash
    set -euo pipefail
    outputs=()
    for mode in ecs dioxus leptos flutter runtime generated {slint,qtdesigner,gtkbuilder,gtk3,qml}-{runtime,generated}; do
        adapter=${mode%-*}
        features=headless
        case "$adapter" in
            ecs|flutter|dioxus|leptos) ;;
            runtime|generated) adapter=syna; features+=",$mode" ;;
            gtk3) adapter=gtkbuilder; features+=",gtk3,${mode##*-}" ;;
            *) features+=",${mode##*-}" ;;
        esac
        package=markdown-window-$adapter
        flags=(--locked -p "$package" --no-default-features --features "$features")
        dependencies=$(cargo tree "${flags[@]}" --edges normal,no-proc-macro --prefix none --format '{p} {f}')
        if grep -E '^(syna-host-winit|winit|wgpu|accesskit|arboard) ' <<< "$dependencies"; then
            echo "Desktop dependency in $mode replay" >&2
            exit 1
        fi
        if [[ $mode == *generated || $mode == dioxus || $mode == leptos ]] && grep -E '^(syna-ui-|dioxus-rsx |rstml |roxmltree |syna-syntax .* (parser|xml|tokens))' <<< "$dependencies"; then
            echo "Runtime parser in compiled reader" >&2
            exit 1
        fi
        output=target/markdown-comparison/$mode
        outputs+=("$output")
        cargo run --release "${flags[@]}" -- --compare "$output"
        cargo run --release "${flags[@]}" -- --headless examples/markdown-common/keyboard.kdl "$output/keyboard"
    done
    cargo run --release --locked -p markdown-common --example compare -- --keyboard "${outputs[@]}"

# Watch resources and trusted Rust, rebuilding and restoring drafts automatically.
[positional-arguments]
dev package *args:
    shift && cargo run --locked -p syna-patch -- {{quote(package)}} -- "$@"

# Verify production builds exclude development dependencies.
check-shipping profile="release":
    #!/usr/bin/env bash
    set -euo pipefail
    for package in markdown-window-syna markdown-window-slint markdown-window-gtkbuilder markdown-window-qtdesigner markdown-window-qml markdown-window-ecs markdown-window-flutter markdown-window-dioxus markdown-window-leptos list-window; do
        flags=(--locked -p "$package" --no-default-features)
        case "$package" in
            markdown-window-syna|markdown-window-slint|markdown-window-gtkbuilder|markdown-window-qtdesigner|markdown-window-qml) flags+=(--features desktop,generated) ;;
            markdown-window-ecs|markdown-window-flutter|markdown-window-dioxus|markdown-window-leptos) flags+=(--features desktop) ;;
        esac
        graph=$(cargo tree "${flags[@]}" --edges normal,build --prefix none)
        if grep -E '^(syna-reload|syna-patch|syna-patch-macros|syna-live-inspector|notify|grass|subsecond|syna-style-css) v' <<< "$graph"; then
            echo "Development dependency in $package" >&2
            exit 1
        fi
        cargo build --profile {{quote(profile)}} "${flags[@]}"
    done

# Isolate reader storage, entities, lifecycle and accessibility in fresh test processes.
profile-reader blocks="100000":
    #!/usr/bin/env bash
    set -euo pipefail
    export SYNA_PROFILE_BLOCKS={{quote(blocks)}}
    for workload in storage entities cycles cycles-on off on; do
        SYNA_PROFILE_CASE=$workload cargo test --release --locked -p markdown-window-ecs --bin markdown-window-ecs --features profile-heap phase35_profile -- --ignored --nocapture
    done
    cargo test --release --locked -p markdown-window-ecs --bin markdown-window-ecs phase27_profile -- --ignored --nocapture

# Measure allocated-slot delivery and continuous resize in both readers.
profile-resize:
    cargo test --release --locked -p declarative layout_pass_cost -- --ignored --nocapture
    cargo test --release --locked -p markdown-window-ecs -p markdown-window-syna phase35_resize_ -- --ignored --nocapture --test-threads=1

# Replay mode switches, inline delimiters and line splits with accessibility off and on.
profile-editing blocks="100000":
    SYNA_PROFILE_BLOCKS={{quote(blocks)}} SYNA_PROFILE_CASE=editing cargo test --release --locked -p markdown-window-ecs --bin markdown-window-ecs --features profile-heap phase35_profile -- --ignored --nocapture
    SYNA_PROFILE_BLOCKS={{quote(blocks)}} SYNA_PROFILE_CASE=editing-on cargo test --release --locked -p markdown-window-ecs --bin markdown-window-ecs --features profile-heap phase35_profile -- --ignored --nocapture

# Measure separately linked shipping binaries with the macOS strip tool.
profile-packages profile="release": (check-shipping profile)
    #!/usr/bin/env bash
    set -euo pipefail
    profile={{quote(profile)}}
    output=target/phase354
    if [[ $profile != release ]]; then output="$output/$profile"; fi
    mkdir -p "$output"
    for package in counter counter-window; do
        cargo build --locked --profile "$profile" --no-default-features -p "$package"
    done
    for package in counter counter-window list-window markdown-window-ecs markdown-window-flutter markdown-window-syna markdown-window-slint markdown-window-gtkbuilder markdown-window-qtdesigner markdown-window-qml markdown-window-dioxus markdown-window-leptos; do
        strip -x -o "$output/$package.stripped" "target/$profile/$package"
        wc -c "target/$profile/$package" "$output/$package.stripped"
    done

# Run CPU traces serially to avoid competing with another benchmark.
profile-global:
    cargo test --release --locked -p syna-render --test replay phase35_staged_recovery -- --ignored --nocapture
    cargo test --release --locked -p markdown-window-ecs --bin markdown-window-ecs --features profile-heap phase35_localization -- --ignored --nocapture
    cargo bench --locked -p syna-world --bench hierarchy
    cargo bench --locked -p syna-extract --bench extract
    cargo bench --locked -p syna-theme --bench tokens
    SYNA_TRACE=all SYNA_SAMPLES=101 cargo bench --locked -p counter-window --bench frame

# Check the active mode and high-refresh options on connected Mac displays.
[macos]
display-modes:
    #!/usr/bin/env swift
    import CoreGraphics
    var count: UInt32 = 0
    precondition(CGGetActiveDisplayList(0, nil, &count) == .success)
    var displays = [CGDirectDisplayID](repeating: 0, count: Int(count))
    precondition(CGGetActiveDisplayList(count, &displays, &count) == .success)
    for display in displays.prefix(Int(count)) {
        let kind = CGDisplayIsBuiltin(display) != 0 ? "internal" : "external"
        print("Display \(display) (\(kind))")
        func describe(_ mode: CGDisplayMode) -> String {
            let rate = mode.refreshRate > 0 ? "\(mode.refreshRate) Hz" : "refresh unknown"
            return "\(mode.width)×\(mode.height) (\(mode.pixelWidth)×\(mode.pixelHeight) pixels) \(rate)"
        }
        if let current = CGDisplayCopyDisplayMode(display) {
            print("  active", describe(current))
        }
        let modes = CGDisplayCopyAllDisplayModes(display, nil) as? [CGDisplayMode] ?? []
        let fast = Set(modes.filter { $0.refreshRate >= 119 }.map(describe))
        for mode in fast.sorted() { print("  available", mode) }
        if fast.isEmpty { print("  No high-refresh mode reported") }
    }

# Compare warm application rebuilds and stripped release sizes on macOS.
profile-macro-builds:
    #!/usr/bin/env bash
    set -euo pipefail
    output="${CARGO_TARGET_DIR:-target}/macro-builds"
    mkdir -p "$output"
    for adapter in ecs syna dioxus leptos; do
        package=markdown-window-$adapter
        features=headless
        if [[ $adapter == syna ]]; then features+=,generated; fi
        options=(--release --locked -p "$package" --no-default-features --features "$features")
        cargo build "${options[@]}"
        strip -x -o "$output/$package" "${CARGO_TARGET_DIR:-target}/release/$package"
        wc -c "$output/$package"
        # Vary an unused flag to force only the binary crate to rebuild.
        for sample in 1 2 3; do
            time -p cargo rustc "${options[@]}" --bin "$package" -- --cfg "syna_rebuild_$sample"
        done
    done

# Repeat the headless probes and collect peak replay memory on macOS.
profile-macro-frames:
    #!/usr/bin/env bash
    set -euo pipefail
    output="${CARGO_TARGET_DIR:-target}/macro-builds"
    for order in "ecs syna dioxus leptos" "leptos dioxus syna ecs" "syna leptos ecs dioxus"; do
        just profile-adapters $order
        for adapter in $order; do
            echo "$adapter replay"
            /usr/bin/time -l "$output/markdown-window-$adapter" --compare "$output/$adapter"
        done
    done

# Compare construction, breakpoint changes and palette updates without presentation.
[positional-arguments]
profile-adapters *adapters:
    #!/usr/bin/env bash
    set -euo pipefail
    if [[ $# == 0 ]]; then
        set -- ecs flutter syna slint qtdesigner gtkbuilder gtk3 qml dioxus leptos
    fi
    for adapter in "$@"; do
        features=headless
        case "$adapter" in
            ecs|flutter|dioxus|leptos) ;;
            *) features+=,generated ;;
        esac
        if [[ $adapter == gtk3 ]]; then adapter=gtkbuilder; features+=,gtk3; fi
        cargo test --release --locked -p "markdown-window-$adapter" --no-default-features --features "$features" phase37_reader_frames -- --ignored --nocapture
    done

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

# Validate the imported toolbar fixtures using the native toolkits.
ui-check uic="uic" qmllint="qmllint" gtk3="gtk-builder-tool" gtk4="gtk4-builder-tool":
    {{quote(uic)}} examples/declarative/ui/toolbar.ui > /dev/null
    {{quote(qmllint)}} examples/declarative/ui/toolbar.qml
    {{quote(gtk3)}} validate examples/declarative/ui/toolbar-gtk3.ui
    {{quote(gtk4)}} validate examples/declarative/ui/toolbar-gtk4.ui
    {{quote(uic)}} examples/markdown-window-qtdesigner/src/reader.ui > /dev/null
    {{quote(qmllint)}} examples/markdown-window-qml/src/reader.qml
    {{quote(gtk3)}} validate examples/markdown-window-gtkbuilder/src/reader-gtk3.ui
    {{quote(gtk4)}} validate examples/markdown-window-gtkbuilder/src/reader-gtk4.ui

# Exercise parser/generator parity and live edits, including both GTK sources.
ui-reader-test:
    cargo test --locked --no-default-features --features headless,runtime,generated,reload \
        -p markdown-window-qtdesigner -p markdown-window-gtkbuilder -p markdown-window-qml
    cargo test --locked --no-default-features --features headless,runtime,generated,reload,gtk3 \
        -p markdown-window-gtkbuilder
