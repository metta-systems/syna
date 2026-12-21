use {super::*, core::fmt::Write};

struct Parser<'a> {
    file: &'a str,
    source: &'a str,
    offset: usize,
    line: usize,
    column: usize,
}

type Result<T> = core::result::Result<T, Diagnostic>;

pub fn parse(file: &str, source: &str) -> Result<Document> {
    let mut parser = Parser {
        file,
        source,
        offset: 0,
        line: 1,
        column: 1,
    };
    parser.space(true);
    let root = parser.node(0)?;
    parser.space(true);
    if parser.peek().is_some() {
        return parser.error("expected a single root");
    }
    Ok(Document {
        file: file.into(),
        root,
    })
}

impl Parser<'_> {
    fn peek(&self) -> Option<char> {
        self.source[self.offset..].chars().next()
    }

    fn advance(&mut self) -> Option<char> {
        let letter = self.peek()?;
        self.offset += letter.len_utf8();
        if letter == '\n' {
            self.line += 1;
            self.column = 1;
        } else {
            self.column += 1;
        }
        Some(letter)
    }

    fn span(&self) -> Span {
        Span {
            bytes: self.offset..self.offset + self.peek().map_or(0, char::len_utf8),
            line: self.line,
            column: self.column,
        }
    }

    fn error<T>(&self, message: &str) -> Result<T> {
        Err(
            Diagnostic::new(self.file, self.span(), message).with_repair(
                message.strip_prefix("expected ").unwrap_or(message),
                "Check the syntax at this location and the preceding delimiter.",
            ),
        )
    }

    fn space(&mut self, lines: bool) {
        loop {
            if self.source[self.offset..].starts_with("//") {
                while !matches!(self.peek(), None | Some('\n')) {
                    self.advance();
                }
            } else if matches!(self.peek(), Some(' ' | '\t' | '\r'))
                || lines && matches!(self.peek(), Some('\n' | ';'))
            {
                self.advance();
            } else {
                break;
            }
        }
    }

    fn expect(&mut self, token: &str) -> Result<()> {
        self.space(false);
        if !self.source[self.offset..].starts_with(token) {
            return self.error(&format!("expected {token}"));
        }
        for _ in token.chars() {
            self.advance();
        }
        self.space(false);
        Ok(())
    }

    fn name(&mut self) -> Result<(String, Span)> {
        let mut span = self.span();
        if !self
            .peek()
            .is_some_and(|letter| letter.is_ascii_alphabetic() || letter == '_')
        {
            return self.error("expected identifier");
        }
        while self
            .peek()
            .is_some_and(|letter| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_'))
        {
            self.advance();
        }
        span.bytes.end = self.offset;
        Ok((self.source[span.bytes.clone()].into(), span))
    }

    fn string(&mut self) -> Result<String> {
        if self.peek() != Some('"') {
            return self.error("expected quoted string");
        }
        self.advance();
        let mut text = String::new();
        loop {
            match self.peek() {
                None | Some('\n' | '\r') => return self.error("unterminated string"),
                Some('"') => {
                    self.advance();
                    return Ok(text);
                }
                Some('\\') => {
                    self.advance();
                    text.push(match self.peek() {
                        Some('n') => '\n',
                        Some('t') => '\t',
                        Some(letter @ ('"' | '\\')) => letter,
                        _ => return self.error("unknown escape"),
                    });
                    self.advance();
                }
                Some(letter) => {
                    text.push(letter);
                    self.advance();
                }
            }
        }
    }

    fn expression(&mut self) -> Result<Expr> {
        self.expr(0)
    }

    fn expr(&mut self, depth: usize) -> Result<Expr> {
        if depth > 64 {
            return self.error("expression too deep");
        }
        let mut value = self.atom(depth)?;
        if let Some(op) = [">=", "<=", "==", "!=", ">", "<"].into_iter().find(|op| {
            self.source[self.offset..]
                .trim_start_matches([' ', '\t', '\r'])
                .starts_with(op)
        }) {
            self.expect(op)?;
            value = Expr::Compare(op.into(), Box::new(value), Box::new(self.atom(depth)?));
        }
        if self.source[self.offset..]
            .trim_start_matches([' ', '\t', '\r'])
            .starts_with('?')
        {
            self.expect("?")?;
            let yes = self.expr(depth + 1)?;
            self.expect(":")?;
            value = Expr::Choose(
                Box::new(value),
                Box::new(yes),
                Box::new(self.expr(depth + 1)?),
            );
        }
        Ok(value)
    }

    fn atom(&mut self, depth: usize) -> Result<Expr> {
        if self.peek() == Some('(') {
            self.expect("(")?;
            let value = self.expr(depth + 1)?;
            self.expect(")")?;
            return Ok(value);
        }
        if self.peek() == Some('[') {
            self.expect("[")?;
            let mut tracks = vec![];
            loop {
                let mut value = self.expr(depth + 1)?;
                self.space(false);
                if self.source[self.offset..].starts_with("fr") {
                    self.expect("fr")?;
                    let Expr::Number(weight) = value else {
                        return self.error("expected fraction");
                    };
                    value = Expr::Fraction(weight);
                }
                tracks.push(value);
                if self.peek() != Some(',') {
                    break;
                }
                self.expect(",")?;
            }
            self.expect("]")?;
            return Ok(Expr::Tracks(tracks));
        }
        match self.peek() {
            Some('"') => return Ok(Expr::Text(self.string()?)),
            Some('0'..='9' | '-') => {
                let start = self.offset;
                while matches!(self.peek(), Some('0'..='9' | '.' | '-')) {
                    self.advance();
                }
                return match self.source[start..self.offset].parse::<f32>() {
                    Ok(value) if value.is_finite() => Ok(Expr::Number(value)),
                    _ => self.error("expected finite number"),
                };
            }
            _ => {}
        }
        let (mut name, _) = self.name()?;
        match name.as_str() {
            "true" => Ok(Expr::Bool(true)),
            "false" => Ok(Expr::Bool(false)),
            "tr" => {
                self.expect("(")?;
                let source = self.string()?;
                if source.is_empty() || source.contains('\n') {
                    return self.error("empty or multiline source");
                }
                self.space(false);
                let mut context = None;
                let mut args = vec![];
                while self.peek() == Some(',') {
                    self.expect(",")?;
                    if self.peek() == Some('"') && context.is_none() && args.is_empty() {
                        context = Some(self.string()?);
                        self.space(false);
                    } else {
                        let (key, _) = self.name()?;
                        if args.iter().any(|(name, _)| name == &key) {
                            return self.error("duplicate argument");
                        }
                        self.expect("=")?;
                        args.push((key, self.expr(depth + 1)?));
                        self.space(false);
                    }
                }
                self.expect(")")?;
                if let Err(message) = pattern(&source, &args) {
                    return self.error(&message);
                }
                if args.is_empty() {
                    Ok(Expr::Translate(source, context))
                } else {
                    Ok(Expr::Localized(source, context, args))
                }
            }
            _ => {
                while self.peek() == Some('.') {
                    self.advance();
                    name.push('.');
                    name.push_str(&self.name()?.0);
                }
                if self.peek() == Some('(') {
                    return self.error("commands are only allowed in event handlers");
                }
                Ok(Expr::Reference(name))
            }
        }
    }

    fn node(&mut self, depth: usize) -> Result<Node> {
        if depth >= 128 {
            return self.error("component nesting exceeds 128 levels");
        }
        let (name, span) = self.name()?;
        let mut properties = Vec::new();
        let mut children = Vec::new();
        self.space(false);
        if matches!(name.as_str(), "let" | "if" | "for") {
            let (binding, location) = if name == "if" {
                ("condition".into(), self.span())
            } else {
                let binding = self.name()?;
                self.expect(if name == "let" { "=" } else { "in" })?;
                binding
            };
            let mut value_span = self.span();
            let value = self.expression()?;
            value_span.bytes.end = self.offset;
            properties.push(Property {
                name: binding,
                span: location,
                value,
                value_span,
            });
        }
        loop {
            self.space(false);
            if matches!(self.peek(), None | Some('{' | '}' | '\n' | ';')) {
                break;
            }
            let (mut name, mut span) = self.name()?;
            while self.peek() == Some('.') {
                self.advance();
                name.push('.');
                name.push_str(&self.name()?.0);
                span.bytes.end = self.offset;
            }
            self.expect("=")?;
            let mut value_span = self.span();
            let value = self.expression()?;
            value_span.bytes.end = self.offset;
            properties.push(Property {
                name,
                span,
                value,
                value_span,
            });
        }
        if matches!(name.as_str(), "if" | "for" | "else") && self.peek() != Some('{') {
            return self.error("expected block");
        }
        if name == "let" && (properties.len() != 1 || self.peek() == Some('{')) {
            return self.error("invalid let");
        }
        if self.peek() == Some('{') {
            self.advance();
            loop {
                self.space(true);
                if self.peek() == Some('}') {
                    self.advance();
                    break;
                }
                if self.peek().is_none() {
                    return self.error("expected closing brace");
                }
                if self.source[self.offset..].starts_with("animate ") {
                    self.expect("animate")?;
                    let (target, location) = self.name()?;
                    self.expect("{")?;
                    let mut duration = false;
                    loop {
                        self.space(true);
                        if self.peek() == Some('}') {
                            self.advance();
                            break;
                        }
                        let (key, _) = self.name()?;
                        self.expect("=")?;
                        let mut value_span = self.span();
                        let value = self.expression()?;
                        let property = match key.as_str() {
                            "duration" => {
                                self.expect("ms")?;
                                duration = true;
                                format!("animate.{target}")
                            }
                            "easing" => format!("animate.{target}.easing"),
                            _ => return self.error("expected duration or easing"),
                        };
                        value_span.bytes.end = self.offset;
                        properties.push(Property {
                            name: property,
                            span: location.clone(),
                            value,
                            value_span,
                        });
                        self.space(false);
                        if !matches!(self.peek(), Some('}' | '\n' | ';')) {
                            return self.error("expected newline, semicolon or closing brace");
                        }
                    }
                    if !duration {
                        return self.error("expected animation duration");
                    }
                } else if self.source[self.offset..].starts_with("on ") {
                    self.expect("on")?;
                    let (event, span) = self.name()?;
                    self.expect("=>")?;
                    let (command, value_span) = self.name()?;
                    self.expect("(")?;
                    let mut args = vec![];
                    if self.peek() != Some(')') {
                        loop {
                            args.push(self.expression()?);
                            self.space(false);
                            if self.peek() != Some(',') {
                                break;
                            }
                            self.expect(",")?;
                        }
                    }
                    self.expect(")")?;
                    properties.push(Property {
                        name: format!("on {event}"),
                        span,
                        value: if args.is_empty() {
                            Expr::Handler(command)
                        } else {
                            Expr::Invoke(command, args)
                        },
                        value_span,
                    });
                } else {
                    let child = self.node(depth + 1)?;
                    let conditional = child.name == "if";
                    children.push(child);
                    self.space(false);
                    if conditional && self.source[self.offset..].starts_with("else") {
                        children.push(self.node(depth + 1)?);
                    }
                }
                self.space(false);
                if !matches!(self.peek(), Some('}' | '\n' | ';')) {
                    return self.error("expected newline, semicolon or closing brace");
                }
            }
        }
        Ok(Node {
            name,
            span,
            properties,
            children,
        })
    }
}

/// Emit a Rust expression for include!(). Only escaped literals enter the output.
pub fn generate_rust(document: &Document) -> String {
    fn span(value: &Span) -> String {
        format!(
            "Span{{bytes:{:?},line:{},column:{}}}",
            value.bytes, value.line, value.column
        )
    }

    fn emit(expr: &Expr) -> String {
        let list = |values: &[Expr]| {
            values
                .iter()
                .map(|item| format!("Expr::{}", emit(item)))
                .collect::<Vec<_>>()
                .join(",")
        };
        let boxed = |value: &Expr| format!("Box::new(Expr::{})", emit(value));
        match expr {
            Expr::Text(value) => format!("Text({value:?}.into())"),
            Expr::Bool(value) => format!("Bool({value})"),
            Expr::Number(value) => format!("Number({value:?})"),
            Expr::Reference(value) => format!("Reference({value:?}.into())"),
            Expr::Translate(source, context) => format!(
                "Translate({source:?}.into(),{})",
                context
                    .as_ref()
                    .map_or("None".into(), |tag| format!("Some({tag:?}.into())"))
            ),
            Expr::Handler(value) => format!("Handler({value:?}.into())"),
            Expr::Id(id) => format!("Id({id})"),
            Expr::Fraction(weight) => format!("Fraction({weight:?})"),
            Expr::Tracks(values) => format!("Tracks(vec![{}])", list(values)),
            Expr::Invoke(name, values) => format!("Invoke({name:?}.into(),vec![{}])", list(values)),
            Expr::Compare(op, left, right) => {
                format!("Compare({op:?}.into(),{},{})", boxed(left), boxed(right))
            }
            Expr::Choose(test, yes, no) => {
                format!("Choose({},{},{})", boxed(test), boxed(yes), boxed(no))
            }
            Expr::Localized(source, context, args) => {
                let context = context
                    .as_ref()
                    .map_or("None".into(), |tag| format!("Some({tag:?}.into())"));
                let args = args
                    .iter()
                    .map(|(key, value)| format!("({key:?}.into(),Expr::{})", emit(value)))
                    .collect::<Vec<_>>()
                    .join(",");
                format!("Localized({source:?}.into(),{context},vec![{args}])")
            }
        }
    }

    fn node(output: &mut String, item: &Node) {
        write!(
            output,
            "Node{{name:{:?}.into(),span:{},properties:vec![",
            item.name,
            span(&item.span)
        )
        .unwrap();
        for property in &item.properties {
            let value = emit(&property.value);
            writeln!(
                output,
                "Property{{name:{:?}.into(),span:{},value:Expr::{value},value_span:{}}},",
                property.name,
                span(&property.span),
                span(&property.value_span)
            )
            .unwrap();
        }
        output.push_str("],children:vec![");
        for child in &item.children {
            node(output, child);
            output.push(',');
        }
        output.push_str("]}");
    }
    let mut output = format!(
        "{{use ::syna_declarative::syntax::{{Document,Node,Property,Span,Expr}};Document{{file:{:?}.into(),root:",
        document.file
    );
    node(&mut output, &document.root);
    output.push_str("}}");
    output
}

#[test]
fn literals_and_comments_are_not_commands() {
    let source = r#"// Header
    column {
        label text="on click => save() // \"quoted\""
        button text=tr("保存", "action") { on click => save() }
    }"#;
    let document = parse("quoted.syna", source).unwrap();
    let mut keys = vec![];
    document.root.visit_messages(&mut |text, tag, span| {
        keys.push((text.to_owned(), tag.unwrap().to_owned(), span.line));
    });
    assert_eq!(keys, vec![("保存".into(), "action".into(), 4)]);
    assert_eq!(document.root.children[0].properties.len(), 1);
}

#[test]
fn malformed_sources_report_locations() {
    for source in [
        "",
        "column {",
        "label text=\"broken",
        "label text=save()",
        "button {on click => save(,)}",
        "label text=tr(\"\")",
        "label text=user.",
    ] {
        let error = parse("invalid.syna", source).unwrap_err();
        assert_eq!(error.file, "invalid.syna");
        assert!(source.get(error.span.bytes).is_some());
    }
}
