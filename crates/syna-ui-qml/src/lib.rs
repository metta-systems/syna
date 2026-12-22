//! A bounded Qt Quick subset. Resolve root properties and signals explicitly.
//! No JavaScript execution, module loading or filesystem access.
use {
    std::collections::{BTreeMap, BTreeSet},
    syna_syntax::{
        Diagnostic, Document, Expr, Node, Property, Span,
        lexer::{Token, tokens},
    },
};

type Result<T> = core::result::Result<T, Diagnostic>;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind {
    String,
    Bool,
    Number,
    Model,
    Id,
    Tracks,
}

#[derive(Default)]
pub struct Importer {
    inputs: BTreeMap<String, (Kind, Expr)>,
    components: BTreeMap<String, (String, String)>,
    properties: BTreeMap<String, (String, Kind)>,
    id_signals: BTreeSet<String>,
    signals: BTreeMap<String, String>,
}

impl Importer {
    pub fn input(&mut self, property: &str, kind: Kind, port: &str) {
        self.value(property, kind, Expr::Reference(port.into()));
    }

    pub fn value(&mut self, property: &str, kind: Kind, value: Expr) {
        self.inputs.insert(property.into(), (kind, value));
    }

    /// Register a type declared by an explicit local import. Never read the module.
    pub fn component(&mut self, module: &str, class: &str, target: &str) {
        self.components
            .insert(class.into(), (module.into(), target.into()));
    }

    pub fn property(&mut self, source: &str, target: &str, kind: Kind) {
        self.properties.insert(source.into(), (target.into(), kind));
    }

    /// A signal taking a single stable row identifier.
    pub fn id_signal(&mut self, signal: &str, command: &str) {
        self.signal(signal, command);
        self.id_signals.insert(signal.into());
    }

    pub fn signal(&mut self, signal: &str, command: &str) {
        self.id_signals.remove(signal);
        self.signals.insert(signal.into(), command.into());
    }

    pub fn parse(&self, file: &str, source: &str) -> Result<Document> {
        let mut parser = Parser {
            file,
            importer: self,
            stream: tokens(file, source)?,
            index: 0,
            ids: BTreeSet::new(),
            root_id: None,
            locals: BTreeMap::new(),
            delegate: None,
            budget: 100_000,
            inputs: BTreeSet::new(),
            signals: BTreeSet::new(),
            modules: BTreeSet::new(),
        };
        if parser.take("pragma") {
            parser.expect("ComponentBehavior")?;
            parser.expect(":")?;
            parser.expect("Bound")?;
        }
        while parser.take("import") {
            if parser.peek().starts_with('"') {
                let module = parser.peek().trim_matches('"');
                if !self
                    .components
                    .values()
                    .any(|(registered, _)| registered == module)
                {
                    return Err(parser.error("unregistered component module"));
                }
                parser.index += 1;
                parser.modules.insert(module);
                parser.take(";");
                continue;
            }
            parser.expect("QtQuick")?;
            let module = if parser.take(".") {
                let name = parser.identifier()?;
                if !matches!(name, "Controls" | "Layouts") {
                    return Err(parser.error("unsupported QtQuick module"));
                }
                name
            } else {
                "QtQuick"
            };
            parser.modules.insert(module);
            parser.take(";");
        }
        let root = parser.element(0)?;
        if !parser.peek().is_empty() {
            return Err(parser.error("unexpected trailing QML"));
        }
        let missing_input = self
            .inputs
            .keys()
            .find(|name| !parser.inputs.contains(name.as_str()));
        let missing_signal = self
            .signals
            .keys()
            .find(|name| !parser.signals.contains(name.as_str()));
        if let Some(name) = missing_input.or(missing_signal) {
            return Err(parser.error(format!("undeclared mapping '{name}'")));
        }
        Ok(Document {
            file: file.into(),
            root,
        })
    }
}

struct Parser<'a> {
    file: &'a str,
    importer: &'a Importer,
    stream: Vec<Token<'a>>,
    index: usize,
    ids: BTreeSet<&'a str>,
    root_id: Option<&'a str>,
    locals: BTreeMap<&'a str, (Kind, Expr)>,
    delegate: Option<usize>,
    budget: usize,
    inputs: BTreeSet<&'a str>,
    signals: BTreeSet<&'a str>,
    modules: BTreeSet<&'a str>,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> &'a str {
        self.stream[self.index].text
    }

    fn span(&self) -> Span {
        self.stream[self.index].span.clone()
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

    fn identifier(&mut self) -> Result<&'a str> {
        let value = self.peek();
        if !value.starts_with(|letter: char| letter.is_ascii_alphabetic() || letter == '_')
            || value.contains('-')
        {
            return Err(self.error("expected QML identifier"));
        }
        self.index += 1;
        Ok(value)
    }

    fn string(&mut self) -> Result<String> {
        let value = self
            .peek()
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'))
            .filter(|text| !text.contains('\\'))
            .ok_or_else(|| self.error("expected unescaped string literal"))?;
        self.index += 1;
        Ok(value.into())
    }

    fn reference(&mut self) -> Result<&'a str> {
        if Some(self.identifier()?) != self.root_id {
            return Err(self.error("expected root id"));
        }
        self.expect(".")?;
        self.identifier()
    }

    fn atom(&mut self) -> Result<(Kind, Expr)> {
        if self.take("qsTr") {
            self.expect("(")?;
            let text = self.string()?;
            let context = if self.take(",") {
                Some(self.string()?)
            } else {
                None
            };
            self.expect(")")?;
            return Ok((Kind::String, Expr::Translate(text, context)));
        }
        if self.peek().starts_with('"') {
            return Ok((Kind::String, Expr::Text(self.string()?)));
        }
        if matches!(self.peek(), "true" | "false") {
            let enabled = self.peek() == "true";
            self.index += 1;
            return Ok((Kind::Bool, Expr::Bool(enabled)));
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
                .ok_or_else(|| self.error("expected finite number"))?;
            self.index += 1;
            return Ok((Kind::Number, Expr::Number(number)));
        }
        if self.delegate.is_some() && self.take("modelData") {
            self.expect(".")?;
            let field = self.identifier()?;
            let kind = if field == "id" {
                Kind::Id
            } else {
                Kind::String
            };
            return Ok((kind, Expr::Reference(format!("modelData.{field}"))));
        }
        let name = self.reference()?;
        if let Some((kind, value)) = self.locals.get(name) {
            // Expanding a chain of readonly expressions must remain bounded.
            self.budget = self
                .budget
                .checked_sub(weight(value))
                .ok_or_else(|| self.error("expression expansion limit"))?;
            return Ok((*kind, value.clone()));
        }
        if !self.inputs.contains(name) {
            return Err(self.error(format!("undeclared property '{name}'")));
        }
        Ok(self.importer.inputs[name].clone())
    }

    fn expression(&mut self, expected: Kind) -> Result<Expr> {
        if expected == Kind::Tracks {
            self.expect("[")?;
            let mut tracks = Vec::new();
            loop {
                tracks.push(if self.take("\"1fr\"") {
                    Expr::Fraction(1.)
                } else {
                    self.expression(Kind::Number)?
                });
                if !self.take(",") {
                    break;
                }
            }
            self.expect("]")?;
            return Ok(Expr::Tracks(tracks));
        }
        self.conditional(expected, 0)
    }

    fn conditional(&mut self, expected: Kind, depth: usize) -> Result<Expr> {
        if depth >= 32 {
            return Err(self.error("expression nesting limit"));
        }
        let negate = self.take("!");
        let (mut kind, mut value) = self.atom()?;
        if negate {
            if kind != Kind::Bool {
                return Err(self.error("expected boolean after !"));
            }
            value = Expr::Compare("==".into(), Box::new(value), Box::new(Expr::Bool(false)));
        }
        if matches!(self.peek(), "<" | ">" | ">=" | "<=" | "==" | "!=") {
            let operator = self.peek();
            self.index += 1;
            let (other_kind, other) = self.atom()?;
            if kind != other_kind
                || !(kind == Kind::Number
                    || (kind == Kind::Bool && matches!(operator, "==" | "!=")))
            {
                return Err(self.error("incompatible comparison"));
            }
            value = Expr::Compare(operator.into(), Box::new(value), Box::new(other));
            kind = Kind::Bool;
        }
        if self.take("?") {
            if kind != Kind::Bool {
                return Err(self.error("expected a boolean condition"));
            }
            let yes = self.conditional(expected, depth + 1)?;
            self.expect(":")?;
            let no = self.conditional(expected, depth + 1)?;
            return Ok(Expr::Choose(Box::new(value), Box::new(yes), Box::new(no)));
        }
        if kind != expected {
            return Err(self.error(format!("expected {expected:?}, found {kind:?}")));
        }
        Ok(value)
    }

    fn member(&mut self) -> Result<()> {
        let local = self.take("readonly");
        if local || self.take("required") {
            self.expect("property")?;
            let kind = match self.identifier()? {
                "string" => Kind::String,
                "bool" => Kind::Bool,
                "real" => Kind::Number,
                "var" if !local => Kind::Model,
                _ => return Err(self.error("unsupported property type")),
            };
            let name = self.identifier()?;
            if self.locals.contains_key(name) {
                return Err(self.error("duplicate property"));
            }
            if local {
                if self.inputs.contains(name)
                    || self.signals.contains(name)
                    || self.importer.inputs.contains_key(name)
                {
                    return Err(self.error("shadowed property"));
                }
                self.expect(":")?;
                let value = self.expression(kind)?;
                if weight(&value) > 512 {
                    return Err(self.error("readonly expression limit"));
                }
                self.locals.insert(name, (kind, value));
                return Ok(());
            }
            if self.signals.contains(name)
                || !self.inputs.insert(name)
                || self.importer.inputs.get(name).map(|input| input.0) != Some(kind)
            {
                return Err(
                    self.error(format!("duplicate, missing or incompatible input '{name}'"))
                );
            }
        } else {
            self.expect("signal")?;
            let name = self.identifier()?;
            if self.inputs.contains(name)
                || self.locals.contains_key(name)
                || !self.signals.insert(name)
                || !self.importer.signals.contains_key(name)
            {
                return Err(self.error(format!("duplicate or unmapped signal '{name}'")));
            }
            self.expect("(")?;
            if self.importer.id_signals.contains(name) {
                self.expect("int")?;
                self.identifier()?;
            }
            self.expect(")")?;
        }
        Ok(())
    }

    fn control_flow(&mut self, class: &str, span: Span, depth: usize) -> Result<Node> {
        let repeat = class == "Repeater";
        self.expect("{")?;
        self.expect(if repeat { "model" } else { "active" })?;
        self.expect(":")?;
        let value_span = self.span();
        let value = self.expression(if repeat { Kind::Model } else { Kind::Bool })?;
        let mut properties = vec![Property {
            name: if repeat { "modelData" } else { "condition" }.into(),
            span: span.clone(),
            value_span,
            value,
        }];
        self.take(";");
        self.expect(if repeat {
            "delegate"
        } else {
            "sourceComponent"
        })?;
        self.expect(":")?;
        if repeat {
            if self.delegate.is_some() {
                return Err(self.error("nested Repeater is unsupported"));
            }
            properties.push(Property {
                name: "key".into(),
                span: span.clone(),
                value_span: span.clone(),
                value: Expr::Reference("modelData.id".into()),
            });
            self.delegate = Some(depth + 1);
        }
        let child = self.element(depth + 1)?;
        if repeat {
            self.delegate = None;
        }
        self.take(";");
        self.expect("}")?;
        Ok(Node {
            name: if repeat { "for" } else { "if" }.into(),
            span,
            properties,
            children: vec![child],
        })
    }

    fn element(&mut self, depth: usize) -> Result<Node> {
        if depth > 64 {
            return Err(self.error("QML nesting exceeds 64 levels"));
        }
        let span = self.span();
        let class = self.identifier()?;
        if matches!(class, "Loader" | "Repeater") && self.modules.contains("QtQuick") && depth > 0 {
            return self.control_flow(class, span, depth);
        }
        let custom = self.importer.components.get(class);
        let (module, name) = if let Some((module, target)) = custom {
            (module.as_str(), target.as_str())
        } else {
            match class {
                "Text" => ("QtQuick", "label"),
                "ColumnLayout" => ("Layouts", "column"),
                "RowLayout" => ("Layouts", "row"),
                "Label" => ("Controls", "label"),
                "Button" => ("Controls", "button"),
                "TextField" | "TextArea" => ("Controls", "text-field"),
                _ => return Err(self.error(format!("unsupported QML type '{class}'"))),
            }
        };
        if !self.modules.contains(module) {
            return Err(self.error(format!("missing import for {module}")));
        }
        self.expect("{")?;
        let mut node = Node {
            name: name.into(),
            span: span.clone(),
            properties: vec![],
            children: vec![],
        };
        let mut seen = BTreeSet::new();
        if class == "TextArea" {
            node.properties.push(Property {
                name: "multiline".into(),
                span: span.clone(),
                value_span: span,
                value: Expr::Bool(true),
            });
        }
        if self.delegate == Some(depth) {
            self.expect("required")?;
            self.expect("property")?;
            self.expect("var")?;
            self.expect("modelData")?;
            self.take(";");
        }
        while !self.take("}") {
            if depth == 0 && matches!(self.peek(), "required" | "signal" | "readonly") {
                self.member()?;
                self.take(";");
                continue;
            }
            if self
                .stream
                .get(self.index + 1)
                .is_some_and(|token| token.text == "{")
            {
                if module != "Layouts" && custom.is_none() {
                    return Err(self.error("expected a layout parent"));
                }
                node.children.push(self.element(depth + 1)?);
                continue;
            }
            let span = self.span();
            let mut key = self.identifier()?.to_owned();
            if self.take(".") {
                key.push('.');
                key.push_str(self.identifier()?);
            }
            if !seen.insert(key.clone()) {
                return Err(self.error(format!("duplicate property '{key}'")));
            }
            self.expect(":")?;
            let value_span = self.span();
            let (target, value) = match (name, key.as_str()) {
                (_, "id") => {
                    let id = self.identifier()?;
                    if !self.ids.insert(id) {
                        return Err(self.error(format!("duplicate id '{id}'")));
                    }
                    if depth == 0 {
                        self.root_id = Some(id);
                        self.take(";");
                        continue;
                    }
                    ("key", Expr::Text(id.into()))
                }
                ("label" | "button", "text") => ("text", self.expression(Kind::String)?),
                ("button", "enabled") => ("enabled", self.expression(Kind::Bool)?),
                (_, "onClicked") if name == "button" || custom.is_some() => {
                    let signal = self.reference()?;
                    if !self.signals.contains(signal) {
                        return Err(self.error("undeclared signal"));
                    }
                    self.expect("(")?;
                    let command = self.importer.signals[signal].clone();
                    let handler = if self.importer.id_signals.contains(signal) {
                        Expr::Invoke(command, vec![self.expression(Kind::Id)?])
                    } else {
                        Expr::Handler(command)
                    };
                    self.expect(")")?;
                    ("on click", handler)
                }
                ("text-field", "Accessible.name") if self.modules.contains("QtQuick") => {
                    ("name", self.expression(Kind::String)?)
                }
                ("column" | "row", "spacing")
                | ("text-field", "Layout.preferredWidth" | "Layout.preferredHeight") => (
                    match key.as_str() {
                        "spacing" => "gap",
                        "Layout.preferredWidth" => "width",
                        _ => "height",
                    },
                    self.expression(Kind::Number)?,
                ),
                _ if self.importer.properties.contains_key(&key) => {
                    let (target, kind) = &self.importer.properties[&key];
                    (target.as_str(), self.expression(*kind)?)
                }
                _ => {
                    return Err(Diagnostic::new(
                        self.file,
                        span,
                        format!("unsupported {class} property '{key}'"),
                    ));
                }
            };
            if name == "text-field" && target == "absolute.height" {
                node.properties.push(Property {
                    name: "height".into(),
                    value: value.clone(),
                    span: span.clone(),
                    value_span: value_span.clone(),
                });
            }
            node.properties.push(Property {
                name: target.into(),
                span,
                value_span,
                value,
            });
            self.take(";");
        }
        Ok(node)
    }
}

fn weight(expr: &Expr) -> usize {
    match expr {
        Expr::Compare(_, left, right) => 1 + weight(left) + weight(right),
        Expr::Choose(test, yes, no) => 1 + weight(test) + weight(yes) + weight(no),
        _ => 1,
    }
}
