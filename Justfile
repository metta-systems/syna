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
    reader=examples/markdown-window
    chat=examples/list-window
    data=crates/syna-l10n/tests/data
    stage=$(mktemp -d)
    trap 'rm -rf "$stage"' EXIT

    extract_messages() {
        cargo run --quiet --bin syna-extract-messages -- "$@"
    }

    # Stage all outputs before replacing any checked-in files.
    sources=("$reader/src/reader.rs" "$reader/src/reader/find.rs" crates/syna-markdown-view/src/accessibility.rs)
    extract_messages ftl "${sources[@]}" > "$stage/source.ftl"
    extract_messages rust "${sources[@]}" > "$stage/keys.rs"
    chat_sources=("$chat/src/chat.rs" "$chat/src/chat/menu.rs" "$chat/src/accessibility.rs" crates/syna-widgets/src/accessibility.rs)
    extract_messages ftl "${chat_sources[@]}" > "$stage/chat.ftl"
    extract_messages rust "${chat_sources[@]}" > "$stage/chat.rs"
    for source in "$reader/locales/ar.ftl" "$reader/locales/he.ftl" "$data/es.ftl"; do
        locale=$(basename "$source" .ftl)
        extract_messages table "$source" > "$stage/$locale.rs"
        extract_messages po "$source" | msgfmt -o "$stage/$locale.mo" -
    done

    cp "$stage/chat.ftl" "$chat/locales/source.ftl"
    cp "$stage/chat.rs" "$chat/locales/keys.rs"
    cp "$stage"/{source.ftl,keys.rs} "$reader/locales/"
    cp "$stage"/{ar,he}.{rs,mo} "$reader/tests/catalogs/"
    cp "$stage"/es.{rs,mo} "$data/"
    cargo test -p syna-l10n -p syna-l10n-macros -p markdown-window -p list-window

# Verify scripted CPU replays and save PNG and JSON checkpoints.
headless:
    cargo run --release --locked -p counter-window --features headless -- --headless examples/counter-window/counter.kdl target/headless
    cargo run --release --locked -p list-window --features headless -- --headless examples/list-window/chat.kdl target/headless
    cargo run --release --locked -p list-window --features headless -- --headless examples/list-window/keyboard.kdl target/headless
    cargo run --release --locked -p markdown-window --features headless -- --headless examples/markdown-window/keyboard.kdl target/headless
