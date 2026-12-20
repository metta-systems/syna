default:
    @just --list

# Build the workspace.
build:
    cargo build --workspace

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
    sources=("$reader/src/reader.rs" "$reader/src/reader/find.rs" examples/markdown-window-syna/src/reader.syna crates/syna-markdown-view/src/accessibility.rs)
    extract_messages ftl "${sources[@]}" > "$stage/source.ftl"
    extract_messages rust "${sources[@]}" > "$stage/keys.rs"
    extract_messages ftl examples/declarative/ui/*.syna > "$stage/toolbar.ftl"
    extract_messages rust examples/declarative/ui/*.syna > "$stage/toolbar.rs"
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
    cp "$stage/chat.ftl" "$chat/locales/source.ftl"
    cp "$stage/chat.rs" "$chat/locales/keys.rs"
    cp "$stage"/{source.ftl,keys.rs} "examples/markdown-common/locales/"
    cp "$stage"/{ar,he}.{rs,mo} "examples/markdown-common/checks/catalogs/"
    cp "$stage"/es.{rs,mo} "$data/"
    cargo test -p declarative -p syna-l10n -p syna-l10n-macros -p markdown-window-ecs -p markdown-window-syna -p list-window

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

# Exercise each delivery mode independently, including parser-free generation.
markdown-compare:
    #!/usr/bin/env bash
    set -euo pipefail
    for mode in ecs runtime generated; do
        package=markdown-window-syna
        features=headless,$mode
        if [[ $mode == ecs ]]; then
            package=markdown-window-ecs
            features=headless
        fi
        flags=(--locked -p "$package" --no-default-features --features "$features")
        dependencies=$(cargo tree "${flags[@]}" --edges normal,no-proc-macro --prefix none --format '{p} {f}')
        if grep -E '^(syna-host-winit|winit|wgpu|accesskit|arboard) ' <<< "$dependencies"; then
            echo "Desktop dependency in $mode replay" >&2
            exit 1
        fi
        if [[ $mode == generated ]] && grep -E '^syna-syntax .* parser' <<< "$dependencies"; then
            echo "Runtime parser in generated reader" >&2
            exit 1
        fi
        output=target/markdown-comparison/$mode
        cargo run --release "${flags[@]}" -- --compare "$output"
        cargo run --release "${flags[@]}" -- --headless examples/markdown-common/keyboard.kdl "$output/keyboard"
    done
    cargo run --release --locked -p markdown-common --example compare -- target/markdown-comparison/ecs target/markdown-comparison/runtime target/markdown-comparison/generated

# Watch resources and trusted Rust, rebuilding and restoring drafts automatically.
[positional-arguments]
dev package *args:
    shift && cargo run --locked -p syna-patch -- {{quote(package)}} -- "$@"

# Verify production builds exclude development dependencies.
check-shipping:
    #!/usr/bin/env bash
    set -euo pipefail
    for package in markdown-window-syna markdown-window-ecs list-window; do
        flags=(--locked -p "$package" --no-default-features)
        case "$package" in
            markdown-window-syna) flags+=(--features desktop,generated) ;;
            markdown-window-ecs) flags+=(--features desktop) ;;
        esac
        graph=$(cargo tree "${flags[@]}" --edges normal,build --prefix none)
        if grep -E '^(syna-reload|syna-patch|syna-patch-macros|syna-live-inspector|notify|grass|subsecond|syna-style-css) v' <<< "$graph"; then
            echo "Development dependency in $package" >&2
            exit 1
        fi
        cargo build --release "${flags[@]}"
    done
