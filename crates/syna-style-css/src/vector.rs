//! Scoped stylesheet for retained vector drawings. No global document state.
use {
    super::{ResultAt, color, pixels},
    cssparser::{ParseError, Parser, Token},
    syna_style::Color,
};

#[derive(Clone, Debug)]
enum Paint {
    Literal(u32),
    Variable(String),
    None,
}

#[derive(Clone, Debug)]
enum Declaration {
    Variable(String, u32),
    Fill(Paint),
    Stroke(Paint),
    Radius(f32),
    FontSize(f32),
}

#[derive(Clone, Debug, Default)]
pub struct Sheet {
    rules: Vec<(String, Vec<Declaration>)>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    pub fill: Option<u32>,
    pub stroke: Option<u32>,
    pub radius: Option<f32>,
    pub font_size: Option<f32>,
}

fn literal(parser: &mut Parser<'_>) -> ResultAt<u32> {
    match color(parser)? {
        Color::Literal(value) => Ok(value),
        _ => Err(ParseError::custom("expected a literal color")),
    }
}

fn paint(parser: &mut Parser<'_>) -> ResultAt<Paint> {
    if parser
        .try_parse(|input| input.expect_ident_matching("none"))
        .is_ok()
    {
        return Ok(Paint::None);
    }
    if parser
        .try_parse(|input| input.expect_function_matching("var"))
        .is_ok()
    {
        return parser.parse_nested_block(|input| {
            let name = input.expect_ident_cloned()?;
            if !name.starts_with("--") {
                return Err(ParseError::custom("expected custom property"));
            }
            Ok(Paint::Variable(name.to_string()))
        });
    }
    literal(parser).map(Paint::Literal)
}

fn declarations(parser: &mut Parser<'_>) -> ResultAt<Vec<Declaration>> {
    let mut result = Vec::new();
    while !parser.is_exhausted() {
        let name = parser.expect_ident_cloned()?;
        parser.expect_colon()?;
        result.push(match name.as_ref() {
            "fill" | "color" => Declaration::Fill(paint(parser)?),
            "stroke" => Declaration::Stroke(paint(parser)?),
            "rx" | "--pele-radius" | "font-size" => {
                let value = pixels(parser)?;
                if !value.is_finite()
                    || !(0. ..=512.).contains(&value)
                    || (value == 0. && name == "font-size")
                {
                    return Err(ParseError::custom("invalid vector length"));
                }
                if name == "font-size" {
                    Declaration::FontSize(value)
                } else {
                    Declaration::Radius(value)
                }
            }
            key if key.starts_with("--") => Declaration::Variable(key.into(), literal(parser)?),
            _ => {
                return Err(ParseError::custom(format!(
                    "unsupported vector property {name}"
                )));
            }
        });
        if !parser.is_exhausted() {
            parser.expect_semicolon()?
        }
    }
    Ok(result)
}

fn parse(parser: &mut Parser<'_>) -> ResultAt<Sheet> {
    let mut rules = Vec::new();
    while !parser.is_exhausted() {
        parser.expect_delim('.')?;
        let Token::Ident(class) = parser.next_including_whitespace()?.clone() else {
            return Err(ParseError::custom("expected vector class"));
        };
        parser.expect_curly_bracket_block()?;
        let start = parser.position();
        let values = parser.parse_nested_block(declarations)?;
        if !parser.slice_from(start).ends_with('}') {
            return Err(ParseError::custom("expected closing }"));
        }
        rules.push((class.to_string(), values));
    }
    Ok(Sheet { rules })
}

impl Sheet {
    pub fn from_css(source: &str) -> Result<Self, String> {
        let mut input = Parser::new(source);
        parse(&mut input).map_err(|error| {
            let location = input.current_source_location();
            format!("{}:{} {:?}", location.line + 1, location.column, error.kind)
        })
    }

    fn matching<'a>(&'a self, names: &'a str) -> impl Iterator<Item = &'a Declaration> {
        self.rules
            .iter()
            .filter(move |(class, _)| names.split_whitespace().any(|name| name == class))
            .flat_map(|(_, values)| values)
    }

    /// Root custom properties inherit into each element. Element rules win
    /// over inherited values even if the root selector occurs later.
    pub fn resolve(
        &self,
        root: &str,
        classes: &str,
        fill: Option<(&str, u32)>,
        stroke: Option<(&str, u32)>,
    ) -> Style {
        let mut variables = std::collections::BTreeMap::new();
        let mut style = Style::default();
        for declaration in self.matching(root).chain(self.matching(classes)) {
            match declaration {
                Declaration::Variable(name, value) => {
                    variables.insert(name.as_str(), *value);
                }
                Declaration::FontSize(size) => style.font_size = Some(*size),
                Declaration::Radius(radius) => style.radius = Some(*radius),
                _ => {}
            }
        }
        let lookup = |(name, default)| variables.get(name).copied().unwrap_or(default);
        style.fill = fill.map(lookup);
        style.stroke = stroke.map(lookup);
        let resolve = |paint: &Paint, default| match paint {
            Paint::None => None,
            Paint::Literal(value) => Some(*value),
            Paint::Variable(key) => variables.get(key.as_str()).copied().or(default),
        };
        for declaration in self.matching(classes) {
            match declaration {
                Declaration::Fill(paint) => style.fill = resolve(paint, style.fill),
                Declaration::Stroke(paint) => style.stroke = resolve(paint, style.stroke),
                _ => {}
            }
        }
        style
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolves_vector_properties_with_element_precedence() {
        let sheet=Sheet::from_css(".part { --ink:#000; fill:var(--ink); stroke:none; font-size: 15px; } .diagram { --ink: blue; --pele-radius: 6px; font-size:18px; }").unwrap();
        let style = sheet.resolve("diagram", "part highlight", None, Some(("--ink", 0)));
        assert_eq!(style.fill, Some(0x000000ff));
        assert_eq!(style.stroke, None);
        assert_eq!(style.font_size, Some(15.));
        assert_eq!(style.radius, Some(6.));
        let other = sheet.resolve("diagram", "label", Some(("--ink", 0)), None);
        assert_eq!(other.fill, Some(0x0000ffff));
        for invalid in [
            ".a { fill: url(x) }",
            ".a {font-size:0}",
            ".a { stroke: red",
            ".a { rx: -1px }",
        ] {
            assert!(Sheet::from_css(invalid).is_err(), "{invalid}");
        }
    }
}
