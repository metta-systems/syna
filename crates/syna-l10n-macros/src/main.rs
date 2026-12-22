//! Extract literal tr! invocations, including qualified paths and nested macros.
mod syntax;

use {
    core::fmt::Write,
    proc_macro2::{TokenStream, TokenTree},
    std::collections::{BTreeMap, BTreeSet},
    syntax::Message,
};

type Key = (String, Option<String>);

#[derive(PartialEq)]
struct Entry {
    pattern: String,
    names: BTreeSet<String>,
    location: String,
    comment: String,
}

#[derive(Default)]
struct Extractor(BTreeMap<Key, Entry>);

fn translator_comment(lines: &[&str], line: usize) -> String {
    lines
        .get(line.wrapping_sub(2))
        .and_then(|text| text.trim().strip_prefix("// TRANSLATORS:"))
        .unwrap_or("")
        .trim()
        .into()
}

impl Extractor {
    fn insert(&mut self, key: Key, entry: Entry) -> Result<(), String> {
        if let Some(previous) = self.0.get(&key) {
            if previous.pattern != entry.pattern || previous.names != entry.names {
                return Err(format!(
                    "conflicting source contracts at {} and {}",
                    previous.location, entry.location
                ));
            }
        } else {
            self.0.insert(key, entry);
        }
        Ok(())
    }

    fn source(&mut self, file: &str, source: &str) -> Result<(), String> {
        let lines = source.lines().collect::<Vec<_>>();
        if file.ends_with(".syna") {
            let document = syna_syntax::parse(file, source).map_err(|error| error.to_string())?;
            let mut result = Ok(());
            document
                .root
                .visit_translations(&mut |text, context, args, span| {
                    if result.is_ok() {
                        let key = (text.to_owned(), context.map(str::to_owned));
                        let entry = Entry {
                            pattern: syna_syntax::pattern(text, args)
                                .expect("parser validated placeholders"),
                            names: args.iter().map(|(name, _)| name.clone()).collect(),
                            location: format!("{file}:{}", span.line),
                            comment: translator_comment(&lines, span.line),
                        };
                        result = self.insert(key, entry);
                    }
                });
            result
        } else {
            self.scan(
                source.parse().map_err(|error| format!("{file}: {error}"))?,
                file,
                &lines,
            )
        }
    }

    fn scan(&mut self, tokens: TokenStream, file: &str, lines: &[&str]) -> Result<(), String> {
        let mut tokens = tokens.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                TokenTree::Group(group) => self.scan(group.stream(), file, lines)?,
                TokenTree::Ident(name)
                    if name == "tr"
                        && matches!(
                            tokens.peek(),
                            Some(TokenTree::Punct(mark)) if mark.as_char() == '!'
                        ) =>
                {
                    tokens.next();
                    let Some(TokenTree::Group(group)) = tokens.next() else {
                        return Err(format!("invalid tr! in {file}"));
                    };
                    let line = name.span().start().line;
                    let location = format!("{file}:{line}");
                    let message = syn::parse2::<Message>(group.stream())
                        .map_err(|error| format!("{location}: {error}"))?;
                    let key = (
                        message.source.value(),
                        message.context.map(|tag| tag.value()),
                    );
                    let entry = Entry {
                        pattern: message.pattern,
                        names: message
                            .arguments
                            .iter()
                            .map(|(name, _)| name.to_string())
                            .collect(),
                        location,
                        comment: translator_comment(lines, line),
                    };
                    self.insert(key, entry)?;
                    self.scan(group.stream(), file, lines)?;
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn emit(&self, rust: bool) -> Result<String, String> {
        let mut output = String::new();
        if rust {
            output.push_str("&[\n");
        }
        let mut assigned = BTreeSet::new();
        for ((source, context), entry) in &self.0 {
            // Derive readable IDs independently of traversal order. The exact
            // source and context remain the lookup key, even on a hash collision.
            let words = source
                .split(|letter: char| !letter.is_ascii_alphanumeric())
                .filter(|word| !word.is_empty())
                .take(5)
                .collect::<Vec<_>>()
                .join("-")
                .to_lowercase();
            let hash = source
                .bytes()
                .chain([0xff])
                .chain(context.as_deref().unwrap_or("").bytes())
                .fold(0xcbf29ce484222325u64, |state, byte| {
                    (state ^ u64::from(byte)).wrapping_mul(0x100000001b3)
                });
            let id = format!("msg-{words}-{hash:016x}");
            if !assigned.insert(id.clone()) {
                return Err(format!("duplicate generated id {id}"));
            }
            if rust {
                writeln!(output, "    ({source:?}, {context:?}, {id:?}),").unwrap();
            } else {
                if let Some(tag) = context {
                    writeln!(output, "# Context: {tag:?}").unwrap();
                }
                if !entry.comment.is_empty() {
                    writeln!(output, "# {}", entry.comment).unwrap();
                }
                for name in &entry.names {
                    writeln!(output, "# ${name}").unwrap();
                }
                writeln!(output, "{id} = {}\n", entry.pattern).unwrap();
            }
        }
        if rust {
            output.push_str("]\n");
        }
        Ok(output)
    }
}

/// Package translated FTL without interpreting selectors as gettext plurals.
fn package(file: &str, rust: bool) -> Result<String, String> {
    use fluent_syntax::{
        ast::{Entry, Resource},
        parser, serializer,
    };
    let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
    let parsed = parser::parse(text.as_str()).map_err(|(_, errors)| format!("{errors:?}"))?;
    let mut output = if rust {
        String::from("&[\n")
    } else {
        String::from("msgid \"\"\nmsgstr \"Content-Type: text/plain; charset=UTF-8\\n\"\n\n")
    };
    let mut names = BTreeSet::new();
    for entry in parsed.body {
        let id = match &entry {
            Entry::Message(message) => message.id.name.to_owned(),
            Entry::Term(term) => format!("-{}", term.id.name),
            _ => continue,
        };
        if !names.insert(id.clone()) {
            return Err(format!("duplicate Fluent identifier {id}"));
        }
        let translation = serializer::serialize(&Resource { body: vec![entry] });
        if rust {
            writeln!(output, "    ({id:?}, {translation:?}),").unwrap();
        } else {
            let escaped = translation
                .trim_end_matches('\n')
                .replace('\\', "\\\\")
                .replace('"', "\\\"")
                .replace('\n', "\\n")
                .replace('\r', "\\r");
            writeln!(
                output,
                "msgctxt \"syna:fluent\"\nmsgid {id:?}\nmsgstr \"{escaped}\"\n"
            )
            .unwrap();
        }
    }
    if rust {
        output.push_str("]\n");
    }
    Ok(output)
}

/// Extract messages or package a Fluent catalog.
#[derive(argh::FromArgs)]
struct Options {
    #[argh(subcommand)]
    command: Command,
}

#[derive(argh::FromArgs)]
#[argh(subcommand)]
enum Command {
    Rust(Rust),
    Ftl(Ftl),
    Po(Po),
    Table(Table),
}

/// Extract Rust lookup keys.
#[derive(argh::FromArgs)]
#[argh(subcommand, name = "rust")]
struct Rust {
    #[argh(positional)]
    files: Vec<String>,
}

/// Extract a Fluent template.
#[derive(argh::FromArgs)]
#[argh(subcommand, name = "ftl")]
struct Ftl {
    #[argh(positional)]
    files: Vec<String>,
}

/// Convert one Fluent catalog to PO.
#[derive(argh::FromArgs)]
#[argh(subcommand, name = "po")]
struct Po {
    #[argh(positional)]
    file: String,
}

/// Compile one Fluent catalog to a Rust table.
#[derive(argh::FromArgs)]
#[argh(subcommand, name = "table")]
struct Table {
    #[argh(positional)]
    file: String,
}

fn main() -> Result<(), String> {
    let Options { command } = argh::from_env();
    let (files, rust) = match command {
        Command::Rust(args) => (args.files, true),
        Command::Ftl(args) => (args.files, false),
        Command::Po(args) => {
            print!("{}", package(&args.file, false)?);
            return Ok(());
        }
        Command::Table(args) => {
            print!("{}", package(&args.file, true)?);
            return Ok(());
        }
    };
    let mut extractor = Extractor::default();
    for file in files {
        let source = std::fs::read_to_string(&file).map_err(|error| format!("{file}: {error}"))?;
        extractor.source(&file, &source)?;
    }
    if extractor.0.is_empty() {
        return Err("no source messages found".into());
    }
    print!("{}", extractor.emit(rust)?);
    Ok(())
}

#[test]
fn nested_contexts_and_contract_conflicts() {
    let mut extracted = Extractor::default();
    let source = r#"panel!(syna::tr!("Open"; context = "action"),tr!("Open"; context = "state"));
    tr!("Welcome {name}", gender = "f");"#;
    extracted
        .scan(source.parse().unwrap(), "one.rs", &[])
        .unwrap();
    assert_eq!(extracted.0.len(), 3);
    assert!(extracted.emit(false).unwrap().contains("# $gender"));
    assert!(extracted.emit(true).unwrap().contains("Some(\"action\")"));
    assert!(
        extracted
            .scan(r#"tr!("Welcome {name}")"#.parse().unwrap(), "two.rs", &[])
            .unwrap_err()
            .contains("one.rs")
    );
}

#[test]
fn checked_in_reader_catalog_matches_the_source() {
    let mut extracted = Extractor::default();
    for (name, source) in [
        (
            "reader.rs",
            include_str!("../../../examples/markdown-window-ecs/src/reader.rs"),
        ),
        (
            "find.rs",
            include_str!("../../../examples/markdown-window-ecs/src/reader/find.rs"),
        ),
        (
            "accessibility.rs",
            include_str!("../../syna-markdown-view/src/accessibility.rs"),
        ),
        (
            "flutter/reader.rs",
            include_str!("../../../examples/markdown-window-flutter/src/reader.rs"),
        ),
        (
            "flutter/screen.rs",
            include_str!("../../../examples/markdown-window-flutter/src/reader/screen.rs"),
        ),
        (
            "dioxus/frontend.rs",
            include_str!("../../../examples/markdown-window-dioxus/src/frontend.rs"),
        ),
        (
            "leptos/frontend.rs",
            include_str!("../../../examples/markdown-window-leptos/src/frontend.rs"),
        ),
    ] {
        extracted
            .scan(
                source.parse().unwrap(),
                name,
                &source.lines().collect::<Vec<_>>(),
            )
            .unwrap();
    }
    extracted
        .source(
            "reader.syna",
            include_str!("../../../examples/markdown-window-syna/src/reader.syna"),
        )
        .unwrap();
    assert_eq!(
        extracted.emit(false).unwrap(),
        include_str!("../../../examples/markdown-common/locales/source.ftl")
    );
    assert_eq!(
        extracted.emit(true).unwrap(),
        include_str!("../../../examples/markdown-common/locales/keys.rs")
    );
}

#[test]
fn chat_catalog_matches_widget_and_application_sources() {
    let mut extracted = Extractor::default();
    for (name, source) in [
        (
            "chat.rs",
            include_str!("../../../examples/list-window/src/chat.rs"),
        ),
        (
            "menu.rs",
            include_str!("../../../examples/list-window/src/chat/menu.rs"),
        ),
        (
            "accessibility.rs",
            include_str!("../../../examples/list-window/src/accessibility.rs"),
        ),
        (
            "widgets.rs",
            include_str!("../../syna-widgets/src/accessibility.rs"),
        ),
    ] {
        extracted
            .scan(
                source.parse().unwrap(),
                name,
                &source.lines().collect::<Vec<_>>(),
            )
            .unwrap();
    }
    assert_eq!(
        extracted.emit(false).unwrap(),
        include_str!("../../../examples/list-window/locales/source.ftl")
    );
    assert_eq!(
        extracted.emit(true).unwrap(),
        include_str!("../../../examples/list-window/locales/keys.rs")
    );
}

#[test]
fn translated_demo_catalogs_have_no_stale_or_missing_source_keys() {
    use fluent_syntax::{ast::Entry, parser};
    fn keys(resource: &str) -> BTreeSet<&str> {
        parser::parse(resource)
            .unwrap()
            .body
            .into_iter()
            .filter_map(|entry| match entry {
                Entry::Message(message) if message.id.name.starts_with("msg-") => {
                    Some(message.id.name)
                }
                _ => None,
            })
            .collect()
    }
    for domain in ["list-window", "markdown-common"] {
        let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples")
            .join(domain)
            .join("locales");
        let source = std::fs::read_to_string(directory.join("source.ftl")).unwrap();
        let current = keys(&source);
        for locale in ["es", "ta", "ar", "he"] {
            let resource =
                std::fs::read_to_string(directory.join(format!("{locale}.ftl"))).unwrap();
            let translated = keys(&resource);
            let stale = translated.difference(&current).collect::<Vec<_>>();
            let missing = current.difference(&translated).collect::<Vec<_>>();
            assert!(
                stale.is_empty() && missing.is_empty(),
                "{domain}/{locale}.ftl — review stale IDs {stale:?}, their references and new keys {missing:?}"
            );
        }
    }
}

#[test]
fn markup_and_rust_share_catalog_keys_and_context() {
    let mut catalog = Extractor::default();
    catalog
        .source(
            "toolbar.syna",
            include_str!("../../../examples/declarative/ui/toolbar.syna"),
        )
        .unwrap();
    let mut rust = Extractor::default();
    rust.source(
        "toolbar.rs",
        r#"tr!("Save"; context="document action"); tr!("Subject"); tr!("Notes")"#,
    )
    .unwrap();
    for keys in [false, true] {
        assert_eq!(catalog.emit(keys).unwrap(), rust.emit(keys).unwrap());
    }
    assert!(
        catalog
            .source("bad.syna", "label text=tr(123)")
            .unwrap_err()
            .starts_with("bad.syna:1:")
    );
}

#[test]
fn markup_preserves_placeholders_and_selector_only_arguments() {
    let mut catalog = Extractor::default();
    catalog
        .source(
            "test.syna",
            r#"row {
        label text=tr("{count} words",count=document.words)
        label text=tr("Last edited by {author}",author=editor.name,gender=editor.gender)
    }"#,
        )
        .unwrap();
    let mut rust = Extractor::default();
    rust.source(
        "test.rs",
        r#"tr!("{count} words"); tr!("Last edited by {author}",author,gender)"#,
    )
    .unwrap();
    for keys in [false, true] {
        assert_eq!(catalog.emit(keys).unwrap(), rust.emit(keys).unwrap());
    }
}
