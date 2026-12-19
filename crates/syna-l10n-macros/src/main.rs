//! Extract literal tr! invocations, including qualified paths and nested macros.
mod syntax;

use proc_macro2::{TokenStream, TokenTree};
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;
use syntax::Message;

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

impl Extractor {
    fn scan(&mut self, tokens: TokenStream, file: &str, lines: &[&str]) -> Result<(), String> {
        let mut tokens = tokens.into_iter().peekable();
        while let Some(token) = tokens.next() {
            match token {
                TokenTree::Group(group) => self.scan(group.stream(), file, lines)?,
                TokenTree::Ident(name)
                    if name == "tr"
                        && matches!(tokens.peek(),Some(TokenTree::Punct(mark)) if mark.as_char()=='!') =>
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
                        comment: lines
                            .get(line.wrapping_sub(2))
                            .and_then(|text| text.trim().strip_prefix("// TRANSLATORS:"))
                            .unwrap_or("")
                            .trim()
                            .into(),
                    };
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

fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let rust = match args.next().as_deref() {
        Some(mode @ ("po" | "table")) => {
            let file = args.next().ok_or("expected an FTL file")?;
            if args.next().is_some() {
                return Err("expected one FTL file".into());
            }
            print!("{}", package(&file, mode == "table")?);
            return Ok(());
        }
        Some("rust") => true,
        Some("ftl") => false,
        _ => return Err("expected rust/ftl and Rust sources or table/po and an FTL file".into()),
    };
    let mut extractor = Extractor::default();
    for file in args {
        let source = std::fs::read_to_string(&file).map_err(|error| format!("{file}: {error}"))?;
        extractor.scan(
            source.parse().map_err(|error| format!("{file}: {error}"))?,
            &file,
            &source.lines().collect::<Vec<_>>(),
        )?;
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
            include_str!("../../../examples/markdown-window/src/reader.rs"),
        ),
        (
            "find.rs",
            include_str!("../../../examples/markdown-window/src/reader/find.rs"),
        ),
        (
            "accessibility.rs",
            include_str!("../../syna-markdown-view/src/accessibility.rs"),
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
        include_str!("../../../examples/markdown-window/locales/source.ftl")
    );
    assert_eq!(
        extracted.emit(true).unwrap(),
        include_str!("../../../examples/markdown-window/locales/keys.rs")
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
    for domain in ["list-window", "markdown-window"] {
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
