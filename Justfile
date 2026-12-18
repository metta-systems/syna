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
    data=crates/syna-l10n/tests/data
    stage=$(mktemp -d)
    trap 'rm -rf "$stage"' EXIT

    extract_messages() {
        cargo run --quiet --bin syna-extract-messages -- "$@"
    }

    # Stage all outputs before replacing any checked-in files.
    sources=("$reader/src/reader.rs" crates/syna-markdown-view/src/accessibility.rs)
    extract_messages ftl "${sources[@]}" > "$stage/source.ftl"
    extract_messages rust "${sources[@]}" > "$stage/keys.rs"
    for source in "$reader/locales/ar.ftl" "$reader/locales/he.ftl" "$data/es.ftl"; do
        locale=$(basename "$source" .ftl)
        extract_messages table "$source" > "$stage/$locale.rs"
        extract_messages po "$source" | msgfmt -o "$stage/$locale.mo" -
    done

    cp "$stage"/{source.ftl,keys.rs} "$reader/locales/"
    cp "$stage"/{ar,he}.{rs,mo} "$reader/tests/catalogs/"
    cp "$stage"/es.{rs,mo} "$data/"
    cargo test -p syna-l10n -p syna-l10n-macros -p markdown-window
