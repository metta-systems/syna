//! Import a checked subset of Slint into Syna's shared source description.
//! Imports resolve only through explicit mappings. No file access or Slint runtime.
mod lexer;

use {
    std::collections::{BTreeMap, BTreeSet},
    syna_syntax::{Diagnostic, Document, Expr, Node, Property, Span},
};

type Result<T> = core::result::Result<T, Diagnostic>;

#[derive(Clone)]
enum Import {
    Component(String),
    Record,
}

#[derive(Default)]
pub struct Importer {
    imports: BTreeMap<(String, String), Import>,
    inputs: BTreeMap<String, (String, Expr)>,
}

impl Importer {
    /// Map an exported Slint name to a registered Syna component or layout.
    pub fn component(&mut self, file: &str, name: &str, target: &str) {
        self.imports
            .insert((file.into(), name.into()), Import::Component(target.into()));
    }

    /// Allow a record type in a repeated model. Its fields come from the collection contract.
    pub fn record(&mut self, file: &str, name: &str) {
        self.imports
            .insert((file.into(), name.into()), Import::Record);
    }

    /// Bind an input to a port, collection or localized expression.
    pub fn input(&mut self, name: &str, slint_type: &str, value: Expr) {
        self.inputs.insert(name.into(), (slint_type.into(), value));
    }

    pub fn parse(&self, file: &str, source: &str) -> Result<Document> {
        Parser {
            file,
            importer: self,
            tokens: lexer::tokens(file, source)?,
            index: 0,
            components: BTreeMap::new(),
            inputs: BTreeMap::new(),
            callbacks: BTreeMap::new(),
            ids: BTreeSet::new(),
            rows: Vec::new(),
        }
        .document()
    }
}

struct Parser<'a> {
    file: &'a str,
    importer: &'a Importer,
    tokens: Vec<lexer::Token<'a>>,
    index: usize,
    components: BTreeMap<String, Import>,
    inputs: BTreeMap<String, Expr>,
    callbacks: BTreeMap<String, usize>,
    ids: BTreeSet<String>,
    rows: Vec<String>,
}

fn node(name: &str, span: Span) -> Node {
    Node {
        name: name.into(),
        span,
        properties: vec![],
        children: vec![],
    }
}

fn property(name: &str, span: &Span, value: Expr) -> Property {
    Property {
        name: name.into(),
        span: span.clone(),
        value_span: span.clone(),
        value,
    }
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &'a str {
        self.tokens[self.index].text
    }

    fn span(&self) -> Span {
        self.tokens[self.index].span.clone()
    }

    fn error(&self, message: impl Into<String>) -> Diagnostic {
        Diagnostic::new(self.file, self.span(), message)
    }

    fn take(&mut self, text: &str) -> bool {
        if self.peek() != text {
            return false;
        }
        self.index += 1;
        true
    }

    fn expect(&mut self, text: &str) -> Result<()> {
        if self.take(text) {
            Ok(())
        } else {
            Err(self.error(format!("expected {text}, found '{}'", self.peek())))
        }
    }

    fn name(&mut self) -> Result<String> {
        let text = self.peek();
        if !text.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_') {
            return Err(self.error("expected identifier"));
        }
        self.index += 1;
        Ok(text.replace('_', "-"))
    }

    fn string(&mut self) -> Result<String> {
        let Some(text) = self
            .peek()
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'))
        else {
            return Err(self.error("expected quoted string"));
        };
        let mut chars = text.chars();
        let mut value = String::new();
        while let Some(letter) = chars.next() {
            value.push(if letter == '\\' {
                match chars.next() {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some(ch @ ('"' | '\\')) => ch,
                    _ => return Err(self.error("unsupported string escape or interpolation")),
                }
            } else {
                letter
            });
        }
        self.index += 1;
        Ok(value)
    }

    fn import(&mut self) -> Result<()> {
        self.expect("{")?;
        let mut names = vec![];
        loop {
            let span = self.span();
            names.push((span, self.name()?));
            if !self.take(",") {
                break;
            }
        }
        self.expect("}")?;
        self.expect("from")?;
        let file = self.string()?;
        self.expect(";")?;
        for (span, name) in names {
            let target = match (file.as_str(), name.as_str()) {
                ("std-widgets.slint", "Button") => Import::Component("button".into()),
                ("std-widgets.slint", "LineEdit" | "TextEdit") => {
                    Import::Component("text-field".into())
                }
                _ => self
                    .importer
                    .imports
                    .get(&(file.clone(), name.clone()))
                    .cloned()
                    .ok_or_else(|| {
                        Diagnostic::new(
                            self.file,
                            span.clone(),
                            format!("unmapped import {name} from {file}"),
                        )
                    })?,
            };
            if self.components.insert(name, target).is_some() {
                return Err(Diagnostic::new(self.file, span, "duplicate import"));
            }
        }
        Ok(())
    }

    fn document(mut self) -> Result<Document> {
        while self.take("import") {
            self.import()?
        }
        self.expect("export")?;
        self.expect("component")?;
        self.name()?;
        self.expect("inherits")?;
        self.expect("Window")?;
        self.expect("{")?;
        let mut locals = vec![];
        loop {
            let span = self.span();
            if self.take("callback") {
                let name = self.name()?;
                self.expect("(")?;
                let arity = usize::from(self.take("int"));
                self.expect(")")?;
                self.expect(";")?;
                if self.callbacks.insert(name, arity).is_some() {
                    return Err(self.error("duplicate callback"));
                }
            } else if matches!(self.peek(), "in" | "private") {
                let private = self.take("private");
                if !private {
                    self.expect("in")?
                }
                self.expect("property")?;
                self.expect("<")?;
                let array = self.take("[");
                let kind = self.name()?;
                if array {
                    self.expect("]")?
                }
                if !(matches!(
                    kind.as_str(),
                    "int" | "float" | "length" | "string" | "bool"
                ) || array && matches!(self.components.get(&kind), Some(Import::Record)))
                {
                    return Err(Diagnostic::new(
                        self.file,
                        span,
                        "unsupported property type",
                    ));
                }
                self.expect(">")?;
                let name = self.name()?;
                let value = if private {
                    self.expect(":")?;
                    let mut local = node("let", span.clone());
                    local.properties.push(self.binding(&name, span)?);
                    locals.push(local);
                    Expr::Reference(name.clone())
                } else if let Some((expected, value)) = self.importer.inputs.get(&name) {
                    let actual = if array { format!("[{kind}]") } else { kind };
                    if &actual != expected {
                        return Err(Diagnostic::new(
                            self.file,
                            span,
                            format!("expected {name} to have type {expected}, found {actual}"),
                        ));
                    }
                    value.clone()
                } else {
                    Expr::Reference(name.clone())
                };
                if self.inputs.insert(name, value).is_some() {
                    return Err(self.error("duplicate property"));
                }
                self.expect(";")?;
            } else {
                break;
            }
        }
        let mut root = self.element(0, false)?;
        root.children.splice(..0, locals);
        self.expect("}")?;
        if !self.peek().is_empty() {
            return Err(self.error("expected a single exported component"));
        }
        Ok(Document {
            file: self.file.into(),
            root,
        })
    }

    fn binding(&mut self, name: &str, span: Span) -> Result<Property> {
        let mut value_span = self.span();
        let value = self.expression(0)?;
        value_span.bytes.end = self.tokens[self.index - 1].span.bytes.end;
        Ok(Property {
            name: name.into(),
            span,
            value,
            value_span,
        })
    }

    fn expression(&mut self, depth: usize) -> Result<Expr> {
        if depth > 64 {
            return Err(self.error("expression nesting limit"));
        }
        let mut value = self.atom(depth)?;
        if matches!(self.peek(), ">=" | "<=" | ">" | "<" | "==" | "!=") {
            let operator = self.peek();
            self.index += 1;
            value = Expr::Compare(
                operator.into(),
                Box::new(value),
                Box::new(self.atom(depth)?),
            );
        }
        if self.take("?") {
            let yes = self.expression(depth + 1)?;
            self.expect(":")?;
            value = Expr::Choose(
                Box::new(value),
                Box::new(yes),
                Box::new(self.expression(depth + 1)?),
            );
        }
        Ok(value)
    }

    fn atom(&mut self, depth: usize) -> Result<Expr> {
        let span = self.span();
        if self.take("(") {
            let value = self.expression(depth + 1)?;
            self.expect(")")?;
            return Ok(value);
        }
        if self.take("[") {
            let mut tracks = vec![];
            loop {
                tracks.push(self.expression(depth + 1)?);
                if !self.take(",") {
                    break;
                }
            }
            self.expect("]")?;
            return Ok(Expr::Tracks(tracks));
        }
        if self.take("@") {
            self.expect("tr")?;
            self.expect("(")?;
            let first = self.string()?;
            let value = if self.take("=>") {
                Expr::Translate(self.string()?, Some(first))
            } else {
                Expr::Translate(first, None)
            };
            self.expect(")")?;
            return Ok(value);
        }
        if self.peek().starts_with('"') {
            return Ok(Expr::Text(self.string()?));
        }
        if self
            .peek()
            .starts_with(|letter: char| letter.is_ascii_digit())
        {
            let number = self
                .peek()
                .parse::<f32>()
                .ok()
                .filter(|value| value.is_finite())
                .ok_or_else(|| self.error("invalid number"))?;
            self.index += 1;
            if self.take("%") {
                return Ok(Expr::Fraction(number / 100.));
            }
            self.take("px");
            return Ok(Expr::Number(number));
        }
        if self.take("true") {
            return Ok(Expr::Bool(true));
        }
        if self.take("false") {
            return Ok(Expr::Bool(false));
        }
        let owner = self.name()?;
        self.expect(".")?;
        let field = self.name()?;
        if owner == "root" {
            return self.inputs.get(&field).cloned().ok_or_else(|| {
                Diagnostic::new(self.file, span, format!("undeclared root property {field}"))
            });
        }
        if self.rows.contains(&owner) {
            return Ok(Expr::Reference(format!("{owner}.{field}")));
        }
        Err(Diagnostic::new(
            self.file,
            span,
            "expected root or a repeated item",
        ))
    }

    fn handler(&mut self, span: Span) -> Result<Property> {
        self.expect("=>")?;
        self.expect("{")?;
        let value_span = self.span();
        self.expect("root")?;
        self.expect(".")?;
        let command = self.name()?;
        self.expect("(")?;
        let args = if self.peek() == ")" {
            vec![]
        } else {
            vec![self.expression(0)?]
        };
        if self.callbacks.get(&command) != Some(&args.len()) {
            return Err(Diagnostic::new(
                self.file,
                value_span,
                "undeclared callback or wrong argument count",
            ));
        }
        self.expect(")")?;
        self.expect(";")?;
        self.expect("}")?;
        let value = if args.is_empty() {
            Expr::Handler(command)
        } else {
            Expr::Invoke(command, args)
        };
        Ok(Property {
            name: "on click".into(),
            span,
            value,
            value_span,
        })
    }

    fn element(&mut self, depth: usize, absolute: bool) -> Result<Node> {
        if depth >= 96 {
            return Err(self.error("element nesting limit"));
        }
        let span = self.span();
        if self.take("if") {
            let mut branch = node("if", span.clone());
            let negate = self.take("!");
            let mut condition = self.binding("condition", span)?;
            if negate {
                condition.value = Expr::Compare(
                    "==".into(),
                    Box::new(condition.value),
                    Box::new(Expr::Bool(false)),
                )
            }
            branch.properties.push(condition);
            self.expect(":")?;
            branch.children.push(self.element(depth + 1, absolute)?);
            return Ok(branch);
        }
        if self.take("for") {
            let mut repeat = node("for", span.clone());
            let item = self.name()?;
            self.expect("in")?;
            repeat.properties.push(self.binding(&item, span.clone())?);
            repeat.properties.push(property(
                "key",
                &span,
                Expr::Reference(format!("{item}.id")),
            ));
            self.expect(":")?;
            self.rows.push(item);
            repeat.children.push(self.element(depth + 1, absolute)?);
            self.rows.pop();
            return Ok(repeat);
        }
        let mut kind = self.name()?;
        let key = if self.take(":=") {
            if !self.ids.insert(kind.clone()) {
                return Err(Diagnostic::new(self.file, span, "duplicate element ID"));
            }
            Some(core::mem::replace(&mut kind, self.name()?))
        } else {
            None
        };
        let target = match kind.as_str() {
            "HorizontalLayout" => "row",
            "VerticalLayout" => "column",
            "Text" => "label",
            _ => match self.components.get(&kind) {
                Some(Import::Component(target)) => target,
                _ => {
                    return Err(Diagnostic::new(
                        self.file,
                        span,
                        format!("unsupported element {kind}"),
                    ));
                }
            },
        };
        let mut element = node(target, span.clone());
        if let Some(key) = key {
            element
                .properties
                .push(property("key", &span, Expr::Text(key)))
        }
        if kind == "TextEdit" {
            element
                .properties
                .push(property("multiline", &span, Expr::Bool(true)))
        }
        self.expect("{")?;
        let mut assigned = BTreeSet::new();
        while !self.take("}") {
            let location = self.span();
            if self
                .tokens
                .get(self.index + 1)
                .is_some_and(|token| matches!(token.text, ":" | "=>"))
                && !assigned.insert(self.peek().replace('_', "-"))
            {
                return Err(self.error("duplicate property or callback handler"));
            }
            if self.take("clicked") {
                element.properties.push(self.handler(location)?);
            } else if self
                .tokens
                .get(self.index + 1)
                .is_some_and(|token| token.text == ":")
            {
                let name = self.name()?;
                self.expect(":")?;
                let mapped = match name.as_str() {
                    "spacing" => "gap",
                    "accessible-label" => "name",
                    "grid-column" => "grid.column",
                    "grid-row-span" => "grid.row_span",
                    "padding-top" => "top",
                    "padding-left" => "left",
                    "padding-right" => "right",
                    "x" if absolute => "absolute.left",
                    "y" if absolute => "absolute.top",
                    "inset-right" if absolute => "absolute.right",
                    "inset-bottom" if absolute => "absolute.bottom",
                    "height" if absolute => "absolute.height",
                    "width" if absolute => "absolute.width",
                    "key" | "multiline" | "gap" => {
                        return Err(Diagnostic::new(
                            self.file,
                            location,
                            "unsupported Slint property",
                        ));
                    }
                    _ => &name,
                };
                let binding = self.binding(mapped, location)?;
                if element.name == "text-field" && mapped == "absolute.height" {
                    element.properties.push(Property {
                        name: "height".into(),
                        ..binding.clone()
                    });
                }
                element.properties.push(binding);
                self.expect(";")?;
            } else {
                element
                    .children
                    .push(self.element(depth + 1, element.name == "absolute")?);
            }
        }
        Ok(element)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_inputs_and_normalized_ids_survive_import() {
        let source = r#"export component App inherits Window {
            in property <string> display-name;
            VerticalLayout { user_name := Text { text: root.display_name; } }
        }"#;
        let mut importer = Importer::default();
        importer.input(
            "display-name",
            "string",
            Expr::Reference("user.name".into()),
        );
        let document = importer.parse("user.slint", source).unwrap();
        let label = &document.root.children[0];
        assert_eq!(label.properties[0].value, Expr::Text("user-name".into()));
        assert_eq!(
            label.properties[1].value,
            Expr::Reference("user.name".into())
        );
        let invalid = source.replace("<string>", "<bool>");
        let error = importer.parse("user.slint", &invalid).unwrap_err();
        assert_eq!(error.span.line, 2);
        assert!(error.message.contains("expected display-name"));
    }

    #[test]
    fn rejects_unmapped_imports_and_unsupported_handlers_at_source() {
        let source = include_str!("../../../examples/declarative/ui/toolbar.slint");
        for (invalid, token) in [
            (source.replace("std-widgets.slint", "other.slint"), "Button"),
            (
                source.replace("root.save();", "root.save(); root.save();"),
                "root",
            ),
            (
                source.replace("root.document-title", "root.missing"),
                "root",
            ),
            (source.replace("root.save();", "root.missing();"), "root"),
            (source.replace("title :=", "toolbar :="), "toolbar"),
            (source.replace("6px", "6rem"), "rem"),
            (source.replace("6px;", "6px; spacing: 5px;"), "spacing"),
        ] {
            let error = Importer::default()
                .parse("test.slint", &invalid)
                .unwrap_err();
            assert_eq!(&invalid[error.span.bytes.clone()], token, "{error}");
        }
    }
}
