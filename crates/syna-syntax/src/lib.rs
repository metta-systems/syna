//! Source descriptions shared by the build tool, runtime and catalog extractor.
use core::{fmt, ops::Range};

#[cfg(feature = "tokens")]
pub mod lexer;

#[cfg(feature = "xml")]
pub mod xml;

#[cfg(feature = "parser")]
mod parser;

#[cfg(feature = "parser")]
pub use parser::{generate_rust, parse};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Span {
    pub bytes: Range<usize>,
    pub line: usize,
    pub column: usize,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Diagnostic {
    pub file: String,
    pub span: Span,
    pub message: String,
    pub repair: Box<Repair>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Repair {
    pub expected: String,
    pub suggestion: String,
}

impl Diagnostic {
    pub fn new(file: &str, span: Span, message: impl Into<String>) -> Self {
        let message = message.into();
        Self {
            file: file.into(),
            span,
            message,
            repair: Box::new(Repair {
                expected: "a valid declaration".into(),
                suggestion: "Check the indicated declaration against its component contract."
                    .into(),
            }),
        }
    }

    pub fn with_repair(
        mut self,
        expected: impl Into<String>,
        suggestion: impl Into<String>,
    ) -> Self {
        self.repair = Box::new(Repair {
            expected: expected.into(),
            suggestion: suggestion.into(),
        });
        self
    }
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            out,
            "{}:{}:{}: {}",
            self.file, self.span.line, self.span.column, self.message
        )
    }
}

impl core::error::Error for Diagnostic {}

#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    pub file: String,
    pub root: Node,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Node {
    pub name: String,
    pub span: Span,
    pub properties: Vec<Property>,
    pub children: Vec<Node>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: String,
    pub span: Span,
    pub value: Expr,
    pub value_span: Span,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Expr {
    Text(String),
    Bool(bool),
    Number(f32),
    Reference(String),
    Translate(String, Option<String>),
    Handler(String),
    Invoke(String, Vec<Expr>),
    Localized(String, Option<String>, Vec<(String, Expr)>),
    Compare(String, Box<Expr>, Box<Expr>),
    Choose(Box<Expr>, Box<Expr>, Box<Expr>),
    Tracks(Vec<Expr>),
    Fraction(f32),
    Id(u64),
}

impl Node {
    pub fn visit_messages(&self, visit: &mut impl FnMut(&str, Option<&str>, &Span)) {
        self.visit_translations(&mut |source, context, _, span| visit(source, context, span))
    }

    pub fn visit_translations(
        &self,
        visit: &mut impl FnMut(&str, Option<&str>, &[(String, Expr)], &Span),
    ) {
        fn walk(
            expr: &Expr,
            span: &Span,
            visit: &mut impl FnMut(&str, Option<&str>, &[(String, Expr)], &Span),
        ) {
            match expr {
                Expr::Translate(source, context) => visit(source, context.as_deref(), &[], span),
                Expr::Localized(source, context, args) => {
                    visit(source, context.as_deref(), args, span)
                }
                Expr::Choose(_, yes, no) => {
                    walk(yes, span, visit);
                    walk(no, span, visit)
                }
                _ => {}
            }
        }
        for property in &self.properties {
            walk(&property.value, &property.value_span, visit)
        }
        for child in &self.children {
            child.visit_translations(visit)
        }
    }
}

/// Convert source placeholders to the Fluent fallback used by both delivery modes.
pub fn pattern(source: &str, args: &[(String, Expr)]) -> Result<String, String> {
    let mut result = String::new();
    let mut rest = source;
    while let Some((before, after)) = rest.split_once('{') {
        if before.contains('}') {
            return Err("unexpected }".into());
        }
        let (name, tail) = after.split_once('}').ok_or("missing }")?;
        if !args.iter().any(|(arg, _)| arg == name) {
            return Err(format!("missing argument {name}"));
        }
        result.push_str(before);
        result.push_str(&format!("{{ ${name} }}"));
        rest = tail;
    }
    if rest.contains('}') {
        return Err("unexpected }".into());
    }
    result.push_str(rest);
    Ok(result)
}

#[cfg(feature = "parser")]
mod accessors;

#[cfg(feature = "parser")]
pub use accessors::generate_accessors;

#[cfg(feature = "macros")]
pub mod macros;
