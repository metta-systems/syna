//! Source-keyed Fluent messages. Each catalog represents one domain and locale.
//!
//! ```
//! use syna_l10n::{Catalog, tr};
//! let name = "Mira";
//! let greeting = tr!("Hello, {name}!");
//! let spanish = Catalog::new("es", "hello = ¡Hola, { $name }!", &[("Hello, {name}!", None, "hello")])?;
//! assert_eq!(spanish.format(&greeting)?, "¡Hola, \u{2068}Mira\u{2069}!");
//! # Ok::<(), String>(())
//! ```
use {
    crate::{Mapping, Table, numbers},
    alloc::{collections::BTreeMap, string::String},
    fluent_bundle::{FluentArgs, FluentResource, FluentValue, concurrent::FluentBundle},
};

#[doc(hidden)]
pub use syna_l10n_macros::expand_message;

/// Capture named placeholders, pass additional variables by name, and put
/// context or count variants after a semicolon. Raw Fluent takes explicit arguments.
///
/// ```
/// use syna_l10n::tr;
/// let count = 0;
/// let message = tr!("{count} messages"; 0 = "Empty", one = "One message");
/// assert_eq!(message.english().unwrap(), "Empty");
/// let action = tr!("Open"; context = "file action");
/// let raw = tr!(fluent r#"{ $count ->
///     [0] Empty
///    *[other] { $count } messages
/// }"#, count);
/// assert_eq!(raw.english().unwrap(), "Empty");
/// ```
/// ```compile_fail
/// use syna_l10n::tr;
/// let missing = tr!("Hello {name", name = "Ada");
/// ```
#[macro_export]
macro_rules! tr {
    ($($tokens:tt)*) => {
        $crate::expand_message!($crate::Message::new, $($tokens)*)
    };
}

/// A deferred message. Values are owned so callers can retain it across locale changes.
#[derive(Debug)]
pub struct Message<S = &'static str> {
    pub source: S,
    pub context: Option<S>,
    pub pattern: S,
    arguments: FluentArgs<'static>,
}

impl Message {
    #[doc(hidden)]
    pub fn new(source: &'static str, context: Option<&'static str>, pattern: &'static str) -> Self {
        Self {
            source,
            context,
            pattern,
            arguments: FluentArgs::new(),
        }
    }

    #[doc(hidden)]
    pub fn argument<'a>(mut self, name: &'static str, value: impl Into<FluentValue<'a>>) -> Self {
        self.arguments.set(name, value.into().into_owned());
        self
    }
}

impl From<Message> for Message<String> {
    fn from(message: Message) -> Self {
        Self {
            source: message.source.into(),
            context: message.context.map(String::from),
            pattern: message.pattern.into(),
            arguments: message.arguments,
        }
    }
}

impl Message<String> {
    /// Add a runtime-defined parameter without leaking the parameter name.
    pub fn with_argument<'a>(mut self, name: String, value: impl Into<FluentValue<'a>>) -> Self {
        self.arguments.set(name, value.into().into_owned());
        self
    }

    /// A plain source key read from a UI description. No string interning is required.
    pub fn plain(source: String, context: Option<String>) -> Self {
        Self {
            pattern: source.clone(),
            source,
            context,
            arguments: FluentArgs::new(),
        }
    }
}

impl<S: AsRef<str>> Message<S> {
    /// Resolve the inline fallback without an installed English catalog.
    pub fn english(&self) -> Result<String, String> {
        if self.source.as_ref() == self.pattern.as_ref()
            && !self.source.as_ref().contains(['{', '}'])
        {
            return Ok(self.source.as_ref().into());
        }
        Catalog::new(
            "en",
            &format!("source = {}", self.pattern.as_ref()),
            &[(
                self.source.as_ref(),
                self.context.as_ref().map(AsRef::as_ref),
                "source",
            )],
        )?
        .lookup(self, None)?
        .ok_or_else(|| "missing source value".into())
    }
}

pub struct Catalog {
    bundle: FluentBundle<FluentResource>,
    ids: BTreeMap<String, BTreeMap<String, String>>,
    fallback: Option<alloc::sync::Arc<Catalog>>,
}

impl Catalog {
    pub fn locale(&self) -> String {
        self.bundle.locales[0].to_string()
    }

    pub fn is_rtl(&self) -> bool {
        self.bundle.locales[0].character_direction() == unic_langid::CharacterDirection::RTL
    }

    /// Load generated Rust entries using the same evaluator as FTL files.
    pub fn from_table(locale: &str, table: Table<'_>) -> Result<Self, String> {
        let mut resource = String::new();
        for (_, entry) in table.entries {
            resource.push_str(entry);
            resource.push('\n');
        }
        Self::new(locale, &resource, table.keys)
    }

    /// Load a Fluent resource once. Partial translations are allowed.
    pub fn new(locale: &str, ftl: &str, keys: &[Mapping<'_>]) -> Result<Self, String> {
        let language = locale
            .parse()
            .map_err(|_| format!("invalid locale {locale}"))?;
        let mut bundle = FluentBundle::new_concurrent(vec![language]);
        bundle.set_formatter(Some(numbers::format));
        bundle.add_builtins().map_err(|error| error.to_string())?;
        let resource =
            FluentResource::try_new(ftl.to_owned()).map_err(|(_, errors)| format!("{errors:?}"))?;
        bundle
            .add_resource(resource)
            .map_err(|errors| format!("{errors:?}"))?;
        let mut ids = BTreeMap::<String, BTreeMap<String, String>>::new();
        let mut assigned = alloc::collections::BTreeSet::new();
        for &(source, context, id) in keys {
            if context == Some("")
                || !assigned.insert(id)
                || ids
                    .entry(context.unwrap_or_default().into())
                    .or_default()
                    .insert(source.into(), id.into())
                    .is_some()
            {
                return Err(format!("conflicting Fluent mapping for {source:?} ({id})"));
            }
        }
        Ok(Self {
            bundle,
            ids,
            fallback: None,
        })
    }

    /// Try this explicitly chosen parent on missing entries or attributes.
    pub fn with_fallback(mut self, parent: alloc::sync::Arc<Self>) -> Self {
        self.fallback = Some(parent);
        self
    }

    /// A miss is distinct from a translation equal to its source.
    pub fn lookup(
        &self,
        message: &Message<impl AsRef<str>>,
        attribute: Option<&str>,
    ) -> Result<Option<String>, String> {
        let entry = self
            .ids
            .get(
                message
                    .context
                    .as_ref()
                    .map(AsRef::as_ref)
                    .unwrap_or_default(),
            )
            .and_then(|keys| keys.get(message.source.as_ref()))
            .and_then(|id| self.bundle.get_message(id));
        let pattern = entry.and_then(|entry| match attribute {
            Some(name) => entry.get_attribute(name).map(|attribute| attribute.value()),
            None => entry.value(),
        });
        let Some(pattern) = pattern else {
            return match &self.fallback {
                Some(parent) => parent.lookup(message, attribute),
                None => Ok(None),
            };
        };
        let mut errors = Vec::new();
        let value = self
            .bundle
            .format_pattern(pattern, Some(&message.arguments), &mut errors);
        if errors.is_empty() {
            Ok(Some(value.into_owned()))
        } else {
            Err(format!("{}: {errors:?}", message.source.as_ref()))
        }
    }

    /// Fall back on absence. Keep invalid translations observable.
    pub fn format(&self, message: &Message<impl AsRef<str>>) -> Result<String, String> {
        match self.lookup(message, None)? {
            Some(value) => Ok(value),
            None => message.english(),
        }
    }
}
