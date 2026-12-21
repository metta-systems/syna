use {
    std::collections::BTreeSet,
    syn::{
        Error, Expr, Ident, LitInt, LitStr, Result, Token,
        parse::{Parse, ParseStream},
    },
};

pub struct Message {
    pub source: LitStr,
    pub context: Option<LitStr>,
    pub pattern: String,
    pub arguments: Vec<(Ident, Expr)>,
}

impl Parse for Message {
    fn parse(input: ParseStream) -> Result<Self> {
        let raw = input.peek(Ident);
        if raw {
            let mode: Ident = input.parse()?;
            if mode != "fluent" {
                return Err(Error::new(mode.span(), "expected fluent"));
            }
        }
        let source: LitStr = input.parse()?;
        let mut arguments = Vec::new();
        let mut names = BTreeSet::new();
        while input.peek(Token![,]) {
            input.parse::<Token![,]>()?;
            if input.is_empty() || input.peek(Token![;]) {
                break;
            }
            let name: Ident = input.parse()?;
            if !names.insert(name.to_string()) {
                return Err(Error::new(name.span(), "duplicate argument"));
            }
            let value = if input.peek(Token![=]) {
                input.parse::<Token![=]>()?;
                input.parse()?
            } else {
                syn::parse_quote!(#name)
            };
            arguments.push((name, value));
        }
        let mut context = None;
        let mut variants = Vec::new();
        let mut options = BTreeSet::new();
        if !input.is_empty() {
            input.parse::<Token![;]>()?;
            while !input.is_empty() {
                let key = if input.peek(LitInt) {
                    input.parse::<LitInt>()?.base10_parse::<u64>()?.to_string()
                } else {
                    input.parse::<Ident>()?.to_string()
                };
                input.parse::<Token![=]>()?;
                let value: LitStr = input.parse()?;
                if !options.insert(key.clone()) {
                    return Err(Error::new(value.span(), "duplicate option"));
                }
                if key == "context" {
                    if value.value().trim().is_empty() {
                        return Err(Error::new(value.span(), "empty context"));
                    }
                    context = Some(value);
                } else if !raw
                    && (key.parse::<u64>().is_ok()
                        || matches!(key.as_str(), "zero" | "one" | "two" | "few" | "many"))
                {
                    variants.push((key, value));
                } else {
                    return Err(Error::new(
                        value.span(),
                        "expected context or a count variant",
                    ));
                }
                if !input.is_empty() {
                    input.parse::<Token![,]>()?;
                }
            }
        }
        let mut capture = |name: Ident| {
            if names.insert(name.to_string()) {
                arguments.push((name.clone(), syn::parse_quote!(#name)));
            }
        };
        let mut pattern = if raw {
            source.value().trim().to_owned()
        } else {
            shorthand(&source, &mut capture)?
        };
        if !variants.is_empty() {
            capture(Ident::new("count", source.span()));
            // Numeric matches must precede categories, even when written last.
            variants.sort_by_key(|(key, _)| key.parse::<u64>().is_err());
            let mut select = String::from("{ $count ->\n");
            for (key, value) in variants {
                select.push_str(&format!(
                    "    [{key}] {}\n",
                    shorthand(&value, &mut capture)?
                ));
            }
            pattern = format!("{select}   *[other] {pattern}\n    }}");
        }
        let resource = format!("source = {pattern}");
        let parsed = fluent_syntax::parser::parse(resource.as_str()).map_err(|(_, errors)| {
            Error::new(source.span(), format!("invalid Fluent pattern: {errors:?}"))
        })?;
        if parsed.body.len() != 1 {
            return Err(Error::new(source.span(), "expected one Fluent message"));
        }
        Ok(Self {
            source,
            context,
            pattern,
            arguments,
        })
    }
}

fn shorthand(source: &LitStr, mut capture: impl FnMut(Ident)) -> Result<String> {
    let text = source.value();
    let mut result = String::new();
    let mut chars = text.chars().peekable();
    while let Some(character) = chars.next() {
        match character {
            '{' | '}' if chars.next_if_eq(&character).is_some() => {
                result.push_str(&format!("{{ \"{character}\" }}"))
            }
            '}' => return Err(Error::new(source.span(), "unmatched closing brace")),
            '{' => {
                let mut name = String::new();
                loop {
                    match chars.next() {
                        Some('}') => break,
                        Some(character) => name.push(character),
                        None => return Err(Error::new(source.span(), "unclosed placeholder")),
                    }
                }
                let mut ident = syn::parse_str::<Ident>(&name)
                    .map_err(|_| Error::new(source.span(), "expected {variable}"))?;
                ident.set_span(source.span());
                capture(ident);
                result.push_str(&format!("{{ ${name} }}"));
            }
            '\n' => result.push_str(r#"{ "\u000A" }"#),
            _ => result.push(character),
        }
    }
    Ok(result)
}
