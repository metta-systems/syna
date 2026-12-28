//! Static one-line captions and named substitutions. Rich messages require Fluent.
use {
    crate::Table,
    alloc::{
        string::{String, ToString},
        vec::Vec,
    },
};

#[derive(Debug)]
pub struct Message<S = &'static str> {
    pub source: S,
    pub context: Option<S>,
    pub pattern: S,
    arguments: Vec<(&'static str, String)>,
}

impl Message {
    #[doc(hidden)]
    pub fn new(source: &'static str, context: Option<&'static str>, pattern: &'static str) -> Self {
        Self {
            source,
            context,
            pattern,
            arguments: Vec::new(),
        }
    }

    #[doc(hidden)]
    pub fn argument(mut self, name: &'static str, value: impl ToString) -> Self {
        self.arguments.push((name, value.to_string()));
        self
    }
}

impl<S: AsRef<str>> Message<S> {
    pub fn english(&self) -> Result<String, String> {
        self.render(self.pattern.as_ref())
    }

    fn render(&self, mut pattern: &str) -> Result<String, String> {
        if pattern.contains(['\n', '\r']) {
            return Err("multiline entries require Fluent".into());
        }
        let mut output = String::new();
        while let Some((prefix, rest)) = pattern.split_once('{') {
            if prefix.contains('}') {
                return Err("unmatched closing brace".into());
            }
            output.push_str(prefix);
            let (expression, tail) = rest.split_once('}').ok_or("unclosed argument")?;
            let name = expression
                .trim()
                .strip_prefix('$')
                .ok_or("expression requires Fluent")?;
            let (_, value) = self
                .arguments
                .iter()
                .find(|(key, _)| *key == name)
                .ok_or("unknown argument or unsupported expression")?;
            // Isolate substitutions in mixed-direction text as Fluent does.
            let isolate = !output.is_empty() || !tail.is_empty();
            if isolate {
                output.push('\u{2068}');
            }
            output.push_str(value);
            if isolate {
                output.push('\u{2069}');
            }
            pattern = tail;
        }
        if pattern.contains('}') {
            return Err("unmatched closing brace".into());
        }
        output.push_str(pattern);
        Ok(output)
    }
}

pub struct Catalog {
    locale: String,
    rtl: bool,
    table: Table<'static>,
}

impl Catalog {
    pub fn from_table(locale: &str, table: Table<'static>) -> Result<Self, String> {
        let language = locale
            .parse::<icu_locale::LanguageIdentifier>()
            .map_err(|_| "invalid locale")?;
        let rtl = icu_locale::LocaleDirectionality::new_common().is_right_to_left(&language);
        for (id, entry) in table.entries {
            let (key, value) = entry.split_once('=').ok_or("missing message value")?;
            if key.trim() != *id || value.trim().is_empty() {
                return Err("invalid static message entry".into());
            }
        }
        Ok(Self {
            locale: language.to_string(),
            rtl,
            table,
        })
    }

    pub fn locale(&self) -> String {
        self.locale.clone()
    }

    pub fn is_rtl(&self) -> bool {
        self.rtl
    }

    pub fn format(&self, message: &Message<impl AsRef<str>>) -> Result<String, String> {
        let context = message.context.as_ref().map(AsRef::as_ref);
        match self.table.entry(message.source.as_ref(), context) {
            Some(entry) => message.render(entry.split_once('=').unwrap().1.trim()),
            None => message.english(),
        }
    }
}

#[test]
fn static_messages_preserve_context_and_reject_rich_expressions() {
    use crate::tr;
    let catalog = Catalog::from_table(
        "he-IL",
        Table {
            keys: &[
                ("Open", Some("action"), "open"),
                ("Hello {name}", None, "hello"),
                ("Rich", None, "rich"),
            ],
            entries: &[
                ("open", "open = פתח"),
                ("hello", "hello = שלום { $name }"),
                ("rich", "rich = { -term }"),
            ],
        },
    )
    .unwrap();
    assert!(catalog.is_rtl());
    assert_eq!(
        catalog.format(&tr!("Open"; context = "action")).unwrap(),
        "פתח"
    );
    assert_eq!(catalog.format(&tr!("Open")).unwrap(), "Open");
    let name = "Ada";
    assert_eq!(
        catalog.format(&tr!("Hello {name}")).unwrap(),
        "שלום \u{2068}Ada\u{2069}"
    );
    assert!(catalog.format(&tr!("Rich")).is_err());
}
