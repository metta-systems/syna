//! Strict CSS adapter. Compile once, then install the complete typed sheet.
pub mod vector;

use {
    cssparser::{ParseError, ParseErrorKind, Parser, Token},
    syna_style::{Color, Declarations, Selector, Sheet, Timing},
};

type ResultAt<T> = Result<T, ParseError<String>>;

pub fn css(file: &str, source: &str) -> Result<Sheet, String> {
    let mut parser = Parser::new(source);
    parse(&mut parser).map_err(|error| {
        let location = parser.current_source_location();
        let message = match error.kind {
            ParseErrorKind::Custom(message) => message,
            ParseErrorKind::Basic(kind) => format!("unsupported or incomplete CSS: {kind:?}"),
        };
        format!(
            "{file}:{}:{}: {message}",
            location.line + 1,
            location.column
        )
    })
}

/// Compile an in-memory SCSS document without permitting filesystem imports.
#[cfg(feature = "scss")]
pub fn scss(file: &str, source: &str) -> Result<Sheet, String> {
    let options = grass::Options::default()
        .fs(&grass::NullFs)
        .logger(&grass::NullLogger);
    let output = grass::from_string(source.to_owned(), &options)
        .map_err(|error| format!("{file}: {error}"))?;
    css(&format!("{file} (generated CSS)"), &output)
}

fn parse(parser: &mut Parser<'_>) -> ResultAt<Sheet> {
    let mut rules = Vec::new();
    while !parser.is_exhausted() {
        parser.skip_whitespace();
        let mut selector = Selector::default();
        if let Ok(name) = parser.try_parse(Parser::expect_ident_cloned) {
            selector.component = Some(name.as_ref().into());
        }
        loop {
            match parser.next_including_whitespace()?.clone() {
                Token::Delim('.') if selector.class.is_none() => {
                    let Token::Ident(class) = parser.next_including_whitespace()? else {
                        return Err(ParseError::custom("expected class name"));
                    };
                    selector.class = Some(class.as_ref().into());
                }
                Token::Colon => {
                    let Token::Ident(state) = parser.next_including_whitespace()? else {
                        return Err(ParseError::custom("expected state"));
                    };
                    match state.as_ref() {
                        "hover" => selector.state.hovered = true,
                        "active" => selector.state.active = true,
                        "focus" => selector.state.focused = true,
                        "disabled" => selector.state.disabled = true,
                        _ => {
                            return Err(ParseError::custom(
                                "expected :hover, :active, :focus or :disabled",
                            ));
                        }
                    }
                }
                Token::WhiteSpace(_) => {
                    parser.expect_curly_bracket_block()?;
                    break;
                }
                Token::CurlyBracketBlock => break,
                _ => {
                    return Err(ParseError::custom(
                        "expected a component, class or state selector",
                    ));
                }
            }
        }
        if selector.component.is_none() && selector.class.is_none() {
            return Err(ParseError::custom("specify a component or class"));
        }
        let start = parser.position();
        let values = parser.parse_nested_block(declarations)?;
        if !parser.slice_from(start).ends_with('}') {
            return Err(ParseError::custom("expected closing }"));
        }
        rules.push((selector, values));
    }
    Ok(Sheet::new(rules))
}

fn declarations(parser: &mut Parser<'_>) -> ResultAt<Declarations> {
    let mut values = Declarations::default();
    while !parser.is_exhausted() {
        let name = parser.expect_ident_cloned()?;
        parser.expect_colon()?;
        match name.as_ref() {
            "background-color" => values.background = Some(color(parser)?),
            "color" => values.color = Some(color(parser)?),
            "font-size" => values.font_size = Some(pixels(parser)?),
            "opacity" => values.opacity = Some(parser.expect_number()?),
            "transform" => {
                values.translate_y = Some(
                    if parser
                        .try_parse(|input| input.expect_ident_matching("none"))
                        .is_ok()
                    {
                        0.
                    } else {
                        parser.expect_function_matching("translateY")?;
                        parser.parse_nested_block(pixels)?
                    },
                );
            }
            "transition" => transitions(parser, &mut values)?,
            _ => return Err(ParseError::custom(format!("unsupported property {name}"))),
        }
        if !values.valid() {
            return Err(ParseError::custom(format!("invalid value for {name}")));
        }
        if !parser.is_exhausted() {
            parser.expect_semicolon()?;
        }
    }
    Ok(values)
}

fn pixels(parser: &mut Parser<'_>) -> ResultAt<f32> {
    match parser.next()? {
        Token::Dimension { value, unit, .. } if unit.as_ref() == "px" => Ok(*value),
        Token::Number { value: 0., .. } => Ok(0.),
        _ => Err(ParseError::custom("expected logical px")),
    }
}

fn color(parser: &mut Parser<'_>) -> ResultAt<Color> {
    use cssparser::color::{parse_hash_color, parse_named_color};
    match parser.next()?.clone() {
        Token::Hash(hex) | Token::IDHash(hex) => {
            let (red, green, blue, alpha) = parse_hash_color(hex.as_bytes())
                .map_err(|_| ParseError::custom("invalid hex color"))?;
            Ok(Color::Literal(u32::from_be_bytes([
                red,
                green,
                blue,
                (alpha * 255.).round() as u8,
            ])))
        }
        Token::Ident(name) if name == "transparent" => Ok(Color::Literal(0)),
        Token::Ident(name) => {
            let (red, green, blue) =
                parse_named_color(&name).map_err(|_| ParseError::custom("unknown color"))?;
            Ok(Color::Literal(u32::from_be_bytes([red, green, blue, 255])))
        }
        Token::Function(name) if name == "var" => parser.parse_nested_block(|input| {
            let token = input.expect_ident_cloned()?;
            token
                .strip_prefix("--")
                .and_then(Color::token)
                .ok_or_else(|| ParseError::custom(format!("unknown theme token {token}")))
        }),
        _ => Err(ParseError::custom("expected a color or var(--token)")),
    }
}

fn transitions(parser: &mut Parser<'_>, values: &mut Declarations) -> ResultAt<()> {
    values.overlay(Declarations::no_motion());
    if parser
        .try_parse(|input| input.expect_ident_matching("none"))
        .is_ok()
    {
        return Ok(());
    }
    loop {
        let name = parser.expect_ident_cloned()?;
        let millis = match parser.next()? {
            Token::Dimension {
                unit,
                int_value: Some(value),
                ..
            } if unit.as_ref() == "ms" && (0..=60000).contains(value) => *value as u64,
            _ => return Err(ParseError::custom("expected 0..60000ms")),
        };
        let mut timing = Timing::millis(millis);
        if let Ok(easing) = parser.try_parse(Parser::expect_ident_cloned) {
            timing.easing = syna_style::easing(&easing)
                .ok_or_else(|| ParseError::custom(format!("unsupported easing {easing}")))?;
        }
        match name.as_ref() {
            "background-color" => values.animate_background = Some(timing),
            "transform" => values.animate_offset = Some(timing),
            "opacity" => values.animate_opacity = Some(timing),
            _ => return Err(ParseError::custom(format!("unsupported transition {name}"))),
        }
        if parser.try_parse(Parser::expect_comma).is_err() {
            break;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use {
        super::*,
        syna_style::{Easing, State},
    };

    #[test]
    fn specificity_order_and_state_are_per_property() {
        let sheet = css(
            "toolbar.css",
            "button.primary:hover { color: #fed; } button {color: red; opacity: 0.7;} button {color: var(--text); transition: opacity 90ms linear, transform 80ms;}"
        ).unwrap();
        let values = sheet.resolve(
            "button",
            "primary compact",
            State {
                hovered: true,
                ..Default::default()
            },
        );
        assert_eq!(values.color, Some(Color::Literal(0xffeeddff)));
        assert_eq!(values.opacity, Some(0.7));
        assert_eq!(values.animate_opacity.unwrap().easing, Easing::Linear);
        assert_eq!(
            sheet.resolve("button", "", State::default()).color,
            Some(Color::Text)
        );
    }

    #[test]
    fn reject_invalid_candidates_with_locations() {
        for source in [
            "button label {}",
            "button:hover > label {}",
            "button { font-size: 4em }",
            "button { opacity: 3 }",
            "button { transition: width 4ms }",
            "button { color: red",
            "button:unknown {}",
        ] {
            let error = css("bad.css", source).unwrap_err();
            assert!(error.starts_with("bad.css:1:"), "{error}");
        }
    }

    #[cfg(feature = "scss")]
    #[test]
    fn sass_variables_and_nesting_lower_to_identical_rules() {
        let sheet = scss(
            "toolbar.scss",
            "$accent: #abc; button { &:hover { background-color: $accent; } }",
        )
        .unwrap();
        assert_eq!(
            sheet,
            css("toolbar.css", "button:hover { background-color: #abc }").unwrap()
        );
        assert!(scss("bad.scss", "button { color: $missing }").is_err());
    }
}
