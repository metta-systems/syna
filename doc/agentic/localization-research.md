# Localization approaches for Syna

Update — [ADR 0037](adr/0037-fluent.md) selects full Fluent with source keys. The initial evaluation below records the alternatives and gettext experiments.

Original proposal for [phase 28](plan/28-localization.md). The closest fit is [Slint](https://docs.slint.dev/latest/docs/slint/guide/development/translations/) with [Qt’s disambiguation](https://doc.qt.io/qt-6/i18n-source-translation.html). Write the actual sentence at the call site. Add a short semantic tag only when different uses need independent translations. Give translators standard bilingual PO files. Keep runtime storage and locale formatting separate choices.

## What should identify a message?

| Approach | What to borrow | Cost for Syna |
| --- | --- | --- |
| [Gettext via Weblate](https://docs.weblate.org/en/latest/formats/gettext.html), Slint, Qt text-based translation | Extract source, optional context, translator notes and plurals. English works with no catalog. | Copy changes need translation review. Implicit class or file contexts also churn during refactors. |
| [Lingui](https://lingui.dev/introduction) | Generate IDs from source and context and compile catalogs. Developers can still read the sentence. | Generated IDs also change with source edits. Hashing alone buys no continuity. |
| [Flutter ARB](https://docs.flutter.dev/ui/internationalization), [Android resources](https://developer.android.com/guide/topics/resources/string-resource) | Generate accessors and check typed parameters. Stable keys survive copy edits. | Developers maintain identifiers alongside prose. Old translations can outlive a change in meaning. |
| [i18next](https://www.i18next.com/translation-function/essentials), [rust-i18n](https://docs.rs/rust-i18n/latest/rust_i18n/) | Namespace resources by owner and support fallback. | Dynamic keys complicate extraction and removal of unused messages. |
| [Apple string catalogs](https://developer.apple.com/documentation/xcode/localizing-and-varying-text-with-a-string-catalog) | Review variants together, including device-specific wording. | Platform-specific authoring tools would complicate a portable build. |

Use the owning package’s catalog as the domain. Within it, identity is the optional context plus singular source. Two buttons with the same meaning can share a translation. A translator comment explains usage without changing identity. Keep command IDs, shortcuts and test selectors independent of translated labels.

## How much grammar belongs in a translation?

- **Gettext** handles whole sentences and integer plurals. The catalog’s Plural-Forms rule selects a numbered translation. Never assume that index zero means “one” or substitute a fixed ordering of [CLDR categories](https://docs.rs/icu_plurals/latest/icu_plurals/). English fallback selects singular only for one.
- **[ICU MessageFormat](https://unicode-org.github.io/icu/userguide/format_parse/messages/)** supports nested plural and select branches. [MessageFormat 2](https://messageformat.unicode.org/) separates variables, functions and matching. Prefer this family if applications need several independent selectors in one sentence. Embedding another grammar in PO would require matching validation and editor support.
- **[Fluent](https://projectfluent.org/fluent/guide/selectors.html)** lets translators introduce language-specific branches and reuse terms. Attributes can group a label, tooltip and accessible description. This is the strongest alternative for grammatical variation. It normally uses named messages and a [different Weblate editing model](https://docs.weblate.org/en/latest/formats/fluent.html).
- **[ICU4X](https://docs.rs/icu/latest/icu/)** complements any catalog. Start with [locale handling](https://docs.rs/icu_locale/latest/icu_locale/) and [decimal formatting](https://docs.rs/icu_decimal/latest/icu_decimal/). Pass the original integer to plural selection and display its localized representation. Measure data size before adding dates, currencies and lists.

Start with complete sentences, reorderable named arguments and count plurals. Avoid concatenating fragments. A context tag distinguishes fixed meanings. It cannot express a grammatical choice that depends on a runtime value.

## Proposed Rust surface

```rust
// TRANSLATORS: Menu item that opens a file.
tr!("Open", context = "file action")       // Abrir
tr!("Open", context = "connection state")  // Abierta
tr!("Save")
tr!("Hello {name}").arg("name", name)
trn!("{count} message", "{count} messages", count, context = "inbox")
```

These expressions would describe messages. Resolution happens in the consuming widget’s locale scope. Reserve the second argument of `tr!` exclusively for literal context. Reserve `count` for `trn!`. Check argument names against the source, permit reordering and allow a plural translation to omit the displayed count. Treat substituted text as data, including braces and [mixed-direction names](https://www.w3.org/International/articles/inline-bidi-markup/uba-basics).

## Extraction experiment

On the host, GNU gettext-tools 1.0 processed the five expressions above as Rust source. The macros need no implementation for extraction. Reproduce in a scratch directory with the sample in `messages.rs`.

```sh
xgettext -L Rust --keyword= --keyword='tr!:1' --keyword='tr!:1,2c' \
  --keyword='trn!:1,2' --keyword='trn!:1,2,4c' \
  --add-comments=TRANSLATORS: --package-name=syna -o messages.pot messages.rs
msginit --no-translator -l es -i messages.pot -o es.po
# Fill in the translations before compiling.
msgfmt --check --statistics -o es.mo es.po
msgunfmt es.mo
```

All five Spanish messages survived compilation, including both contexts and both plural forms. The POT retained the translator note. Format checking rejected a renamed placeholder and allowed a singular without the count. After changing “Hello” to “Welcome”, `msgmerge --previous es.po revised.pot -o merged.po` retained the old wording for review. Default compilation included four messages and skipped the fuzzy one.

Two limitations affect the API. A second argument such as `name = "Jill"` became the context “Jill”. Chaining `.arg()` avoided that error. Imported bare macros worked inside widget calls and with trailing commas. Qualified `syna::tr!()` and method calls were missed in the probe. Require a fixture and a check for unsupported call sites before relying on extraction.

## Translator and runtime workflow

Use one [Weblate gettext component](https://docs.weblate.org/en/latest/formats/gettext.html) per domain, for example file mask `po/reader/*.po` and template `po/reader/messages.pot`. Merge template changes in one place to avoid conflicting updates. Test a real Weblate round trip before claiming integration. [XLIFF](https://docs.weblate.org/en/latest/formats/xliff.html) is an exchange option for teams that require it.

| Rust option | Evaluation |
| --- | --- |
| [tr and xtr](https://docs.rs/tr/latest/tr/macro.tr.html) | Existing Rust macros and extractor. Compare if GNU extraction constraints prove awkward. |
| [gettext-rs](https://docs.rs/gettext-rs/latest/gettextrs/) | Native bindings suit a desktop adapter. Avoid process locale changes for simultaneous languages. |
| [gettext Catalog](https://docs.rs/gettext/latest/gettext/struct.Catalog.html) | Try bundled MO bytes with explicit catalogs first. Verify misses separately from translations identical to source before choosing a reader. |
| [i18n-embed](https://docs.rs/i18n-embed/latest/i18n_embed/), [fluent-bundle](https://docs.rs/fluent-bundle/latest/fluent_bundle/) | Evaluate for embedded resources or richer grammar if their locale ownership fits scoped views. |
| [polib](https://docs.rs/polib/latest/polib/), [include-po](https://docs.rs/include-po/latest/include_po/) | Build-time PO processing could emit immutable tables, move validation earlier and reduce startup work. Verify plural rules, fuzzy exclusion, binary size and portability first. |

Keep translation maintenance tools off the ordinary application build path. Compare readers with identical fixtures. Future Vesper work must verify allocation, data and standard-library requirements independently.
