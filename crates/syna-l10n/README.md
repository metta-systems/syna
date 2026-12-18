# Source-keyed Fluent messages

Import `syna::prelude::*`. Use the source sentence as the lookup key. Add a stable context only where the same wording has different meanings.

```rust
let name = "Mira";
let count = 4;
let welcome = tr!("Hello, {name}!");
let action = tr!("Open"; context = "file action");
let inbox = tr!("{count} messages"; 0 = "Empty", one = "One message");
let arrival = tr!("{name} joined.", gender = "female");
let detail = tr!(fluent r#"{ $count ->
    [one] One message
   *[other] { $count } messages
}"#, count);
```

Shorthand captures Rust identifiers and recognizes doubled braces. Supply explicit values after a comma. Options after the semicolon describe the source. Numeric variants take priority over categories. The original sentence supplies the default branch. Raw patterns take explicit arguments and use the exact source literal as the key. Put a `// TRANSLATORS:` comment immediately above a call to attach a note.

Use `container.localized_label(&mut ui, welcome)` or `container.localized_button(&mut ui, action)`. Assign `Some(Arc::new(catalog))` to `Localization::CATALOG` on an ancestor. Changes update dependent labels, their shaping language and direction, and accessible names. Plain document labels keep automatic paragraph direction. Set `LayoutStyle::DIRECTION` separately. Use `ui.translate(entity, &message)` for custom providers.

## Maintain one catalog domain

Run `just l10n` from the workspace root after changing messages or translations. This requires Bash and GNU gettext’s `msgfmt`. The [Justfile](../../Justfile) extracts literal calls into `source.ftl` and `keys.rs` under each example’s `locales/` directory. The reader includes the Markdown accessibility provider. Chat includes the widget list descriptions. It handles qualified and nested calls, without expanding code generators or resolving aliases.

Review both generated files. The readable ID includes a digest of source and context. Moving a call preserves it. Changing the key creates a new ID, so review references and migrate translations. Keep target FTL files under translator control. Use the generated English template `source.ftl` as the source for a Fluent translation component in [Weblate](https://docs.weblate.org/en/latest/formats/fluent.html).

Keep `en.ftl` separate for English overrides. In the reader, `tr!("{count} words")` extracts a single pattern. English adds its singular in `en.ftl`. Arabic supplies six categories in `ar.ftl`. The English attribution ignores the gender argument while Hebrew uses it to select the verb.

## Choose storage

- Load FTL with `Catalog::new(locale, resource, keys)`. The reader uses `include_str!` and `include!` to ship a single binary. Chain explicit parent catalogs with `with_fallback`. Lookup errors remain observable.
- The extractor’s `table` command generates Rust entries. Include the resulting slice in `Table { keys, entries }` and use `Catalog::from_table`. With default features off, `Table::entry` retrieves a complete Fluent entry without allocation. Formatting still requires the host evaluator.
- The extractor’s `po` command produces a transport catalog for `msgfmt`. Load bytes with `Catalog::from_mo`. Reserve the `syna:fluent` context for serialized entries. Ordinary UTF-8 revision-zero MO strings are treated literally. Use Fluent selectors for plurals. Native gettext plural arrays are rejected.

Run `cargo test -p syna-l10n -p syna-l10n-macros` for syntax, extraction drift, formatting and catalog parity. Run `cargo test -p syna-l10n --no-default-features` for static lookup.

## Refresh the reader fixtures

`just l10n` also rebuilds the reader’s Arabic and Hebrew fixtures and the library’s Spanish fixture. It stages the generated files before replacing them, leaves all language FTL files untouched and runs the localization, extractor, reader and chat tests. The demo checks flag stale and missing generated IDs. Update Fluent references to renamed messages as well as definitions. Normal builds and tests use the checked-in fixtures without requiring gettext.
