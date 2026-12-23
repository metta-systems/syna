use {
    super::*,
    crate::{drawing::*, metrics::width},
};

#[derive(Clone, Debug, PartialEq)]
pub struct Railroad {
    pub notation: String,
    pub rules: Vec<(String, Rail)>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rail {
    Terminal(String),
    Nonterminal(String),
    Special(String),
    Sequence(Vec<Rail>),
    Choice(Vec<Rail>),
    Optional(Box<Rail>),
    Repeat {
        element: Box<Rail>,
        min: usize,
        max: Option<usize>,
    },
}

impl Rail {
    fn combine(mut parts: Vec<Self>, choice: bool) -> Self {
        if parts.len() == 1 {
            parts.pop().unwrap()
        } else if choice {
            Self::Choice(parts)
        } else {
            Self::Sequence(parts)
        }
    }

    fn repeat(self, min: usize, max: Option<usize>) -> Self {
        if min == 0 && max == Some(1) {
            Self::Optional(Box::new(self))
        } else {
            Self::Repeat {
                element: Box::new(self),
                min,
                max,
            }
        }
    }
}

struct Grammar<'a> {
    notation: &'a str,
    rest: &'a str,
    line: usize,
}

impl<'a> Grammar<'a> {
    fn error(&self, message: &'static str) -> Error {
        Error {
            line: self.line,
            kind: ErrorKind::Syntax,
            message,
        }
    }

    fn skip(&mut self) {
        loop {
            let before = self.rest;
            self.rest = self.rest.trim_start();
            if self.rest.starts_with("%%")
                || self.notation == "peg" && self.rest.starts_with('#')
                || self.notation == "abnf"
                    && self.rest.starts_with(';')
                    && !self.rest[1..].starts_with('\n')
                    && self.rest.len() > 1
            {
                self.rest = self.rest.split_once('\n').map_or("", |(_, tail)| tail);
            } else if self.notation == "ebnf"
                && (self.rest.starts_with("(*") || self.rest.starts_with("/*"))
            {
                let close = if self.rest.starts_with("(*") {
                    "*)"
                } else {
                    "*/"
                };
                if let Some((_, tail)) = self.rest[2..].split_once(close) {
                    self.rest = tail;
                } else {
                    break;
                }
            }
            if self.rest == before {
                break;
            }
            self.line += before[..before.len() - self.rest.len()]
                .matches('\n')
                .count();
        }
    }

    fn eat(&mut self, token: &str) -> bool {
        self.skip();
        if let Some(rest) = self.rest.strip_prefix(token) {
            self.rest = rest;
            true
        } else {
            false
        }
    }

    fn expect(&mut self, token: &str) -> Result<(), Error> {
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.error("missing grammar delimiter"))
        }
    }

    fn take(&mut self, allowed: impl Fn(char) -> bool) -> &'a str {
        let end = self
            .rest
            .find(|character| !allowed(character))
            .unwrap_or(self.rest.len());
        let (token, rest) = self.rest.split_at(end);
        self.rest = rest;
        token
    }

    fn name(&mut self) -> Result<String, Error> {
        self.skip();
        let name =
            self.take(|character| character.is_alphanumeric() || matches!(character, '_' | '-'));
        if name.is_empty() {
            return Err(self.error("expected grammar identifier"));
        }
        Ok(name.into())
    }

    fn literal(&mut self) -> Result<String, Error> {
        self.skip();
        let mut chars = self.rest.chars();
        let quote = chars
            .next()
            .filter(|value| matches!(value, '"' | '\''))
            .ok_or_else(|| self.error("expected string"))?;
        let mut value = String::new();
        while let Some(character) = chars.next() {
            if character == quote {
                self.rest = chars.as_str();
                return Ok(value);
            }
            if character == '\\' && self.notation != "abnf" {
                value.push(match chars.next() {
                    Some('n') => '\n',
                    Some('t') => '\t',
                    Some('r') => '\r',
                    Some(other) => other,
                    None => break,
                });
            } else {
                value.push(character);
            }
        }
        Err(self.error("unterminated grammar literal"))
    }

    fn constructor(&mut self, depth: usize) -> Result<Rail, Error> {
        self.limit(depth)?;
        let name = self.name()?;
        self.expect("(")?;
        let expression = match name.as_str() {
            "terminal" => Rail::Terminal(self.literal()?),
            "nonterminal" => Rail::Nonterminal(self.literal()?),
            "special" => Rail::Special(self.literal()?),
            "choice" | "sequence" => {
                let mut children = vec![self.constructor(depth + 1)?];
                while self.eat(",") {
                    children.push(self.constructor(depth + 1)?);
                }
                Rail::combine(children, name == "choice")
            }
            "optional" | "zeroOrMore" | "oneOrMore" => self.constructor(depth + 1)?.repeat(
                usize::from(name == "oneOrMore"),
                (name == "optional").then_some(1),
            ),
            _ => return Err(self.error("invalid railroad constructor")),
        };
        self.expect(")")?;
        Ok(expression)
    }

    fn limit(&self, depth: usize) -> Result<(), Error> {
        if depth > 48 {
            Err(Error {
                kind: ErrorKind::Limit,
                ..self.error("grammar nesting limit")
            })
        } else {
            Ok(())
        }
    }

    fn special(&self) -> Option<&'a str> {
        let body = self.rest.strip_prefix('?')?.split_once('?')?.0;
        (!body.contains(';') && !body.trim().is_empty()).then_some(body)
    }

    fn atom(&mut self, depth: usize) -> Result<Rail, Error> {
        self.skip();
        if self.rest.starts_with(['"', '\'']) {
            return Ok(Rail::Terminal(self.literal()?));
        }
        if self.notation == "peg" && self.eat(".") {
            return Ok(Rail::Special(".".into()));
        }
        if self.notation == "abnf" && self.rest.starts_with('%') {
            let value = self.take(|character| {
                character.is_ascii_alphanumeric() || matches!(character, '%' | '-' | '.')
            });
            if value.len() < 3 {
                return Err(self.error("invalid ABNF numeric terminal"));
            }
            return Ok(Rail::Terminal(value.into()));
        }
        if self.notation == "ebnf"
            && let Some(value) = self.special()
        {
            self.rest = &self.rest[value.len() + 2..];
            return Ok(Rail::Special(value.trim().into()));
        }
        for (open, close) in [("(", ")"), ("[", "]"), ("{", "}")] {
            if (open == "(" || self.notation == "ebnf" || open == "[" && self.notation == "abnf")
                && self.eat(open)
            {
                let inner = self.expression(depth + 1)?;
                self.expect(close)?;
                return Ok(match open {
                    "[" => inner.repeat(0, Some(1)),
                    "{" => inner.repeat(0, None),
                    _ => inner,
                });
            }
        }
        Ok(Rail::Nonterminal(self.name()?))
    }

    fn term(&mut self, depth: usize) -> Result<Rail, Error> {
        if self.notation == "abnf" {
            let count = self.take(|character| character.is_ascii_digit());
            let minimum = if count.is_empty() {
                0
            } else {
                count
                    .parse()
                    .map_err(|_| self.error("invalid repetition count"))?
            };
            if self.eat("*") {
                let maximum = self.take(|character| character.is_ascii_digit());
                let maximum = if maximum.is_empty() {
                    None
                } else {
                    Some(
                        maximum
                            .parse()
                            .map_err(|_| self.error("invalid repetition bound"))?,
                    )
                };
                return Ok(self.atom(depth)?.repeat(minimum, maximum));
            }
            let atom = self.atom(depth)?;
            return Ok(if count.is_empty() {
                atom
            } else {
                atom.repeat(minimum, Some(minimum))
            });
        }
        let predicate = if self.notation == "peg" && self.eat("!") {
            "!"
        } else if self.notation == "peg" && self.eat("&") {
            "&"
        } else {
            ""
        };
        let mut atom = self.atom(depth)?;
        let mut suffixes = 0;
        loop {
            self.skip();
            if self.notation == "ebnf" && self.special().is_some() {
                break;
            }
            if self.eat("*") {
                atom = atom.repeat(0, None);
            } else if self.eat("+") {
                atom = atom.repeat(1, None);
            } else if self.eat("?") {
                atom = atom.repeat(0, Some(1));
            } else if self.notation == "ebnf" && self.eat("-") {
                atom = Rail::Sequence(vec![atom, Rail::Terminal("-".into()), self.atom(depth)?]);
            } else {
                break;
            }
            suffixes += 1;
            self.limit(depth + suffixes)?;
            if self.notation == "peg" {
                break;
            }
        }
        if !predicate.is_empty() {
            let text = match atom {
                Rail::Terminal(value) => format!("\"{value}\""),
                Rail::Nonterminal(name) | Rail::Special(name) => name,
                _ => "(...)".into(),
            };
            atom = Rail::Special(format!("{predicate}{text}"));
        }
        Ok(atom)
    }

    fn expression(&mut self, depth: usize) -> Result<Rail, Error> {
        self.limit(depth)?;
        let separator = if self.notation == "ebnf" { "|" } else { "/" };
        let mut alternatives = Vec::new();
        loop {
            self.skip();
            let mut sequence = vec![self.term(depth)?];
            loop {
                self.skip();
                if self.rest.is_empty()
                    || self.rest.starts_with([';', ')', ']', '}'])
                    || self.rest.starts_with(separator)
                {
                    break;
                }
                if self.notation == "ebnf" {
                    self.eat(",");
                }
                sequence.push(self.term(depth)?);
            }
            alternatives.push(Rail::combine(sequence, false));
            if !self.eat(separator) {
                break;
            }
        }
        Ok(Rail::combine(alternatives, true))
    }
}

pub(super) fn parse(lines: Vec<Statement>, header: &str) -> Result<Diagram, Error> {
    let notation = match header.to_ascii_lowercase().as_str() {
        "railroad-ebnf-beta" => "ebnf",
        "railroad-abnf-beta" => "abnf",
        "railroad-peg-beta" => "peg",
        _ => "railroad",
    };
    let mut source = String::new();
    let mut number = 1;
    for line in lines {
        while number < line.number {
            source.push('\n');
            number += 1;
        }
        source.push_str(&line.text);
    }
    let mut grammar = Grammar {
        notation,
        rest: &source,
        line: 1,
    };
    let mut rules = Vec::new();
    grammar.skip();
    while !grammar.rest.is_empty() {
        let name = grammar.name()?;
        if notation == "peg" {
            grammar.expect("<-")?;
        } else if notation != "ebnf" || !grammar.eat("::=") {
            grammar.expect("=")?;
        }
        let rail = if notation == "railroad" {
            grammar.constructor(0)?
        } else {
            grammar.expression(0)?
        };
        // Combined postfix chains and groups can be deeper than either
        // parser limit alone. Bound the tree before recursive layout.
        let mut pending = vec![(&rail, 0)];
        while let Some((part, depth)) = pending.pop() {
            grammar.limit(depth)?;
            match part {
                Rail::Sequence(parts) | Rail::Choice(parts) => {
                    pending.extend(parts.iter().map(|child| (child, depth + 1)))
                }
                Rail::Optional(child) | Rail::Repeat { element: child, .. } => {
                    pending.push((child, depth + 1))
                }
                _ => {}
            }
        }
        grammar.expect(";")?;
        rules.push((name, rail));
        grammar.skip();
    }
    if rules.is_empty() {
        return Err(grammar.error("expected railroad rule"));
    }
    Ok(Diagram::Railroad(Railroad {
        notation: notation.into(),
        rules,
    }))
}

// Each rail enters and exits on the first row. Alternatives and return
// tracks reserve space below that baseline before any paths are emitted.
struct Track<'a> {
    rail: &'a Rail,
    children: Vec<Self>,
    width: f64,
    height: f64,
}

impl<'a> Track<'a> {
    fn measure(rail: &'a Rail) -> Self {
        let mut children = Vec::new();
        let (width, height) = match rail {
            Rail::Terminal(value) | Rail::Nonterminal(value) | Rail::Special(value) => {
                ((width(value, 14.) + 28.).max(40.), 44.)
            }
            Rail::Sequence(parts) | Rail::Choice(parts) => {
                children.extend(parts.iter().map(Self::measure));
                if matches!(rail, Rail::Sequence(_)) {
                    (
                        children.iter().map(|child| child.width + 24.).sum::<f64>() - 24.,
                        children.iter().map(|child| child.height).fold(0., f64::max),
                    )
                } else {
                    (
                        children.iter().map(|child| child.width).fold(0., f64::max) + 52.,
                        children.iter().map(|child| child.height).sum(),
                    )
                }
            }
            Rail::Optional(element) | Rail::Repeat { element, .. } => {
                let child = Self::measure(element);
                let extra = if matches!(rail, Rail::Repeat { min: 0, .. }) {
                    62.
                } else {
                    32.
                };
                let size = (child.width + 60., child.height + extra);
                children.push(child);
                size
            }
        };
        Self {
            rail,
            children,
            width,
            height,
        }
    }

    fn draw(&self, drawing: &mut Drawing, left: f64, baseline: f64) {
        let right = left + self.width;
        let center = (left + right) / 2.;
        let horizontal = |drawing: &mut Drawing, start, end, y| {
            drawing.line("pele-track", [[start, y], [end, y]], LINE)
        };
        match self.rail {
            Rail::Terminal(value) | Rail::Nonterminal(value) | Rail::Special(value) => {
                let (class, radius, fill) = match self.rail {
                    Rail::Terminal(_) => ("pele-terminal", 15., SURFACE),
                    Rail::Special(_) => ("pele-special", 6., translucent(series(1), 56)),
                    _ => ("pele-nonterminal", 2., BG),
                };
                drawing
                    .rect(class, [left, baseline - 15., self.width, 30.], radius, fill)
                    .stroke = Some(LINE);
                drawing.text("pele-label", center, baseline + 5., value, 14., FG);
            }
            Rail::Sequence(_) => {
                let mut start = left;
                for (index, child) in self.children.iter().enumerate() {
                    if index > 0 {
                        horizontal(drawing, start - 24., start, baseline);
                    }
                    child.draw(drawing, start, baseline);
                    start += child.width + 24.;
                }
            }
            Rail::Choice(_) => {
                let mut row = baseline;
                for child in &self.children {
                    let start = center - child.width / 2.;
                    drawing.line(
                        "pele-track",
                        [
                            [left, baseline],
                            [left + 12., baseline],
                            [left + 12., row],
                            [start, row],
                        ],
                        LINE,
                    );
                    drawing.line(
                        "pele-track",
                        [
                            [right, baseline],
                            [right - 12., baseline],
                            [right - 12., row],
                            [start + child.width, row],
                        ],
                        LINE,
                    );
                    child.draw(drawing, start, row);
                    row += child.height;
                }
            }
            Rail::Optional(_) | Rail::Repeat { .. } => {
                let child = &self.children[0];
                horizontal(drawing, left, left + 30., baseline);
                horizontal(drawing, right - 30., right, baseline);
                child.draw(drawing, left + 30., baseline);
                let mut row = baseline + child.height - 4.;
                if let Rail::Repeat { min, max, .. } = self.rail {
                    drawing.line(
                        "pele-return",
                        [
                            [right - 20., baseline],
                            [right - 20., row],
                            [left + 20., row],
                            [left + 20., baseline],
                        ],
                        LINE,
                    );
                    arrow(drawing, [center + 7., row], [center - 7., row], LINE);
                    if *min > 1 || max.is_some() {
                        let bound = max.map_or_else(|| "∞".into(), |count| count.to_string());
                        drawing.text(
                            "pele-count",
                            center,
                            row + 14.,
                            format!("{min}..{bound}"),
                            12.,
                            MUTED,
                        );
                    }
                    row += 30.;
                }
                if matches!(self.rail, Rail::Optional(_) | Rail::Repeat { min: 0, .. }) {
                    drawing.line(
                        "pele-bypass",
                        [
                            [left + 9., baseline],
                            [left + 9., row],
                            [right - 9., row],
                            [right - 9., baseline],
                        ],
                        LINE,
                    );
                    arrow(drawing, [center - 7., row], [center + 7., row], LINE);
                }
            }
        }
    }
}

impl Railroad {
    pub(super) fn draw(&self) -> Drawing {
        let mut drawing = Drawing::new("railroad");
        let mut top = 22.;
        let mut extent = 0_f64;
        for (name, rule) in &self.rules {
            let track = Track::measure(rule);
            let name_width = width(name, 15.);
            drawing.text("pele-rule", 20. + name_width / 2., top, name, 15., FG);
            let baseline = top + 32.;
            let end = track.width + 66.;
            drawing.line(
                "pele-start",
                [[20., baseline - 10.], [20., baseline + 10.]],
                LINE,
            );
            drawing.line(
                "pele-end",
                [[end, baseline - 10.], [end, baseline + 10.]],
                LINE,
            );
            arrow(&mut drawing, [20., baseline], [43., baseline], LINE);
            track.draw(&mut drawing, 43., baseline);
            arrow(&mut drawing, [end - 23., baseline], [end, baseline], LINE);
            extent = extent.max(end + 20.).max(name_width + 40.);
            top = baseline + track.height + 14.;
        }
        drawing.bounds(extent, top);
        drawing
    }
}
