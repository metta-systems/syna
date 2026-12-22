//! Shared compile-time lowering for Rust UI dialects.
use {
    crate::{Document, Expr, Node, Property, Span, generate_rust},
    proc_macro2::{Span as Location, TokenStream},
    quote::{ToTokens, quote},
    syn::{Error, Expr as Rust, Lit, Result, Token, punctuated::Punctuated, spanned::Spanned},
};

fn span(location: Location) -> Span {
    let start = location.start();
    Span {
        line: start.line,
        column: start.column + 1,
        bytes: location.byte_range(),
    }
}

pub fn node(
    name: &str,
    location: Location,
    properties: Vec<Property>,
    children: Vec<Node>,
) -> Node {
    let mut tag = String::new();
    for letter in name.chars() {
        if letter.is_uppercase() && !tag.is_empty() {
            tag.push('-');
        }
        tag.push(letter.to_ascii_lowercase());
    }
    Node {
        name: tag,
        span: span(location),
        properties,
        children,
    }
}

/// Collect per-instance Rust expressions while keeping the syntax tree pure data.
#[derive(Default)]
pub struct Captures(Vec<TokenStream>);

impl Captures {
    pub fn expand(self, mut roots: Vec<Node>) -> Result<TokenStream> {
        if roots.len() != 1 {
            return Err(Error::new(
                Location::call_site(),
                "expected one root component",
            ));
        }
        let document = Document {
            file: Location::call_site().file(),
            root: roots.remove(0),
        };
        let tokens: TokenStream = generate_rust(&document).parse().map_err(|error| {
            Error::new(
                Location::call_site(),
                format!("could not emit document: {error}"),
            )
        })?;
        if self.0.is_empty() {
            return Ok(tokens);
        }
        let captures = self.0;
        Ok(quote!(::syna_declarative::BoundDocument::new(#tokens) #(#captures)*))
    }
}

/// Only event attributes carry commands. A row variable can have any name.
pub fn binding(name: &str, location: Location, value: &Rust) -> Result<Property> {
    Ok(Property {
        name: name.into(),
        span: span(location),
        value: expression(value)?,
        value_span: span(value.span()),
    })
}

impl Captures {
    pub fn property(&mut self, name: &str, location: Location, value: &Rust) -> Result<Property> {
        let event = name
            .strip_prefix("on:")
            .or_else(|| name.strip_prefix("on").filter(|event| !event.is_empty()));
        let value = match value {
            Rust::Block(block) if let [syn::Stmt::Expr(inner, None)] = &block.block.stmts[..] => {
                inner
            }
            Rust::Paren(inner) => &inner.expr,
            other => other,
        };
        let (name, expression) = if let Rust::Closure(closure) = value {
            let slot = format!("#native{}", self.0.len());
            if let Some(event) = event {
                self.0.push(quote!(.callback(#slot, #closure)));
                (format!("on {event}"), Expr::Handler(slot))
            } else {
                let argument = match closure.inputs.len() {
                    0 => quote!(_),
                    1 => closure.inputs[0].to_token_stream(),
                    _ => {
                        return Err(Error::new(
                            value.span(),
                            "expected at most one read context",
                        ));
                    }
                };
                let body = &closure.body;
                if closure.asyncness.is_some()
                    || !matches!(closure.output, syn::ReturnType::Default)
                {
                    return Err(Error::new(
                        value.span(),
                        "expected a synchronous binding with inferred return type",
                    ));
                }
                self.0.push(
                    quote!(.computed(#slot, move |#argument| ::core::result::Result::Ok(#body))),
                );
                (property_name(name), Expr::Reference(slot))
            }
        } else if let Some(event) = event {
            let (command, args) = match value {
                Rust::Call(call) => (
                    identifier(&call.func)?,
                    call.args
                        .iter()
                        .map(expression)
                        .collect::<Result<Vec<_>>>()?,
                ),
                other => (identifier(other)?, vec![]),
            };
            (
                format!("on {event}"),
                if args.is_empty() {
                    Expr::Handler(command)
                } else {
                    Expr::Invoke(command, args)
                },
            )
        } else {
            let name = property_name(name);
            return binding(&name, location, value);
        };
        Ok(Property {
            name,
            span: span(location),
            value: expression,
            value_span: span(value.span()),
        })
    }
}

fn property_name(name: &str) -> String {
    ["absolute", "grid", "animate"]
        .iter()
        .find_map(|prefix| {
            name.strip_prefix(prefix)?
                .strip_prefix('_')
                .map(|suffix| format!("{prefix}.{}", suffix.replace("__", ".")))
        })
        .unwrap_or_else(|| name.into())
}

fn identifier(value: &Rust) -> Result<String> {
    if let Rust::Path(path) = value
        && let Some(name) = path.path.get_ident()
    {
        return Ok(name.to_string());
    }
    Err(Error::new(value.span(), "expected an identifier"))
}

fn string(value: &Rust) -> Result<String> {
    if let Rust::Lit(literal) = value
        && let Lit::Str(text) = &literal.lit
    {
        return Ok(text.value());
    }
    Err(Error::new(value.span(), "expected a string literal"))
}

fn translation(tokens: TokenStream) -> Result<Expr> {
    let arguments =
        syn::parse::Parser::parse2(Punctuated::<Rust, Token![,]>::parse_terminated, tokens)?;
    let mut arguments = arguments.iter().peekable();
    let source = string(
        arguments
            .next()
            .ok_or_else(|| Error::new(Location::call_site(), "expected translation source"))?,
    )?;
    let context = if matches!(arguments.peek(), Some(Rust::Lit(_))) {
        Some(string(arguments.next().unwrap())?)
    } else {
        None
    };
    let mut fields = vec![];
    for argument in arguments {
        let Rust::Assign(field) = argument else {
            return Err(Error::new(argument.span(), "expected name = value"));
        };
        fields.push((identifier(&field.left)?, expression(&field.right)?));
    }
    Ok(if fields.is_empty() {
        Expr::Translate(source, context)
    } else {
        Expr::Localized(source, context, fields)
    })
}

fn block_expression(block: &syn::Block) -> Result<Expr> {
    match &block.stmts[..] {
        [syn::Stmt::Expr(inner, None)] => expression(inner),
        _ => Err(Error::new(block.span(), "expected one expression")),
    }
}

fn expression(value: &Rust) -> Result<Expr> {
    match value {
        Rust::Lit(literal) => match &literal.lit {
            Lit::Str(text) => Ok(Expr::Text(text.value())),
            Lit::Bool(flag) => Ok(Expr::Bool(flag.value)),
            Lit::Int(number) => Ok(Expr::Number(number.base10_parse()?)),
            Lit::Float(number) => Ok(Expr::Number(number.base10_parse()?)),
            _ => Err(Error::new(value.span(), "unsupported literal")),
        },
        Rust::Path(_) => Ok(Expr::Reference(identifier(value)?)),
        Rust::Field(field) => {
            let Expr::Reference(base) = expression(&field.base)? else {
                return Err(Error::new(value.span(), "expected a named port"));
            };
            Ok(Expr::Reference(format!(
                "{base}.{}",
                field.member.to_token_stream()
            )))
        }
        Rust::Macro(call) if call.mac.path.is_ident("tr") => translation(call.mac.tokens.clone()),
        Rust::Paren(inner) => expression(&inner.expr),
        Rust::Block(block) => block_expression(&block.block),
        Rust::Binary(binary)
            if matches!(
                binary.op,
                syn::BinOp::Gt(_)
                    | syn::BinOp::Ge(_)
                    | syn::BinOp::Lt(_)
                    | syn::BinOp::Le(_)
                    | syn::BinOp::Eq(_)
                    | syn::BinOp::Ne(_)
            ) =>
        {
            Ok(Expr::Compare(
                binary.op.to_token_stream().to_string(),
                Box::new(expression(&binary.left)?),
                Box::new(expression(&binary.right)?),
            ))
        }
        Rust::Array(list) => Ok(Expr::Tracks(
            list.elems.iter().map(expression).collect::<Result<_>>()?,
        )),
        Rust::Call(call) if identifier(&call.func)? == "fr" && call.args.len() == 1 => {
            let Expr::Number(weight) = expression(&call.args[0])? else {
                return Err(Error::new(value.span(), "expected a numeric track weight"));
            };
            Ok(Expr::Fraction(weight))
        }
        Rust::If(branch) => {
            let Some((_, fallback)) = &branch.else_branch else {
                return Err(Error::new(value.span(), "property condition requires else"));
            };
            Ok(Expr::Choose(
                Box::new(expression(&branch.cond)?),
                Box::new(block_expression(&branch.then_branch)?),
                Box::new(expression(fallback)?),
            ))
        }
        _ => Err(Error::new(
            value.span(),
            "expected a Syna binding, literal or supported expression",
        )),
    }
}
