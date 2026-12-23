//! Dioxus-style composition for the Syna declarative registry.
use {
    dioxus_rsx::{
        AttributeValue, BodyNode, CallBody, FormattedSegmentType, HotLiteral, Segment, TemplateBody,
    },
    proc_macro::TokenStream,
    quote::ToTokens,
    syn::{Error, Result, spanned::Spanned},
    syna_syntax::{
        Expr, Node,
        macros::{Captures, binding as row_binding, node},
    },
};

/// Compile a single Syna component tree into a declarative document.
/// Inline closures produce a screen-owned `BoundDocument`. Pass it by value
/// to `mount` or `reconcile`. Read signals with `context.read(signal)?`
/// inside computed properties. Event handlers receive a `NativeEvent`.
#[proc_macro]
pub fn rsx(input: TokenStream) -> TokenStream {
    let mut captures = Captures::default();
    syn2::parse::<CallBody>(input)
        .map_err(parser_error)
        .and_then(|call| children(&mut captures, &call.body))
        .and_then(|roots| captures.expand(roots))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

// Keep syn 2 at the dioxus-rsx boundary. Shared lowering takes syn 3.
fn parser_error(error: syn2::Error) -> Error {
    Error::new(error.span(), error)
}

fn children(captures: &mut Captures, body: &TemplateBody) -> Result<Vec<Node>> {
    // Dioxus rejects static keys on the first child of a template. Syna
    // uses those as stable export names. Validate repeated keys below.
    let key_diagnostic = match body.implicit_key() {
        Some(AttributeValue::AttrLiteral(value)) => value.is_static(),
        Some(_) => true,
        None => false,
    };
    if let Some(error) = body
        .diagnostics
        .diagnostics
        .get(usize::from(key_diagnostic))
    {
        return Err(parser_error(error.clone().into()));
    }
    let mut result = Vec::new();
    for child in &body.roots {
        match child {
            BodyNode::Component(component) => {
                let name = component.name.get_ident().ok_or_else(|| {
                    Error::new(
                        component.name.span(),
                        "expected a registered component name",
                    )
                })?;
                if !component.spreads.is_empty() || component.generics.is_some() {
                    return Err(Error::new(
                        name.span(),
                        "component spreads and generics are unsupported",
                    ));
                }
                if let Some(error) = component.diagnostics.diagnostics.first() {
                    return Err(parser_error(error.clone().into()));
                }
                let mut properties = vec![];
                for field in &component.fields {
                    let tokens = match &field.value {
                        AttributeValue::AttrLiteral(HotLiteral::Fmted(text)) => {
                            let input = &text.formatted_input;
                            if let Some(literal) = input.to_static() {
                                syn::LitStr::new(&literal, input.span()).to_token_stream()
                            } else if let [Segment::Formatted(format)] = input.segments.as_slice()
                                && format.format_args.is_empty()
                            {
                                match &format.segment {
                                    FormattedSegmentType::Expr(value) => value.to_token_stream(),
                                    FormattedSegmentType::Ident(name) => name.to_token_stream(),
                                }
                            } else {
                                return Err(Error::new(
                                    input.span(),
                                    "use a single binding or tr! for interpolated text",
                                ));
                            }
                        }
                        AttributeValue::AttrExpr(value) => value.expr.clone(),
                        other => other.to_token_stream(),
                    };
                    properties.push(captures.property(
                        &field.name.to_string(),
                        field.name.span(),
                        &syn::parse2(tokens)?,
                    )?);
                }
                result.push(node(
                    &name.to_string(),
                    name.span(),
                    properties,
                    children(captures, &component.children)?,
                ));
            }
            BodyNode::IfChain(branch) => {
                if branch.else_if_branch.is_some() {
                    return Err(Error::new(branch.if_token.span, "nest if inside else"));
                }
                let condition = captures.property(
                    "condition",
                    branch.cond.span(),
                    &syn::parse2(branch.cond.to_token_stream())?,
                )?;
                result.push(node(
                    "if",
                    branch.if_token.span,
                    vec![condition],
                    children(captures, &branch.then_branch)?,
                ));
                if let Some(other) = &branch.else_branch {
                    result.push(node(
                        "else",
                        branch.if_token.span,
                        vec![],
                        children(captures, other)?,
                    ));
                }
            }
            BodyNode::ForLoop(repeat) => {
                let syn2::Pat::Ident(binding) = &repeat.pat else {
                    return Err(Error::new(repeat.pat.span(), "expected a row name"));
                };
                let rows = row_binding(
                    &binding.ident.to_string(),
                    binding.ident.span(),
                    &syn::parse2(repeat.expr.to_token_stream())?,
                )?;
                let mut body = children(captures, &repeat.body)?;
                let [row] = body.as_mut_slice() else {
                    return Err(Error::new(
                        repeat.for_token.span,
                        "expected one keyed row component",
                    ));
                };
                let position = row
                    .properties
                    .iter()
                    .position(|field| field.name == "key")
                    .ok_or_else(|| {
                        Error::new(repeat.for_token.span, "a repeated component needs a key")
                    })?;
                let key = row.properties.remove(position);
                if !matches!(key.value, Expr::Reference(_)) {
                    return Err(Error::new(
                        repeat.for_token.span,
                        "expected a row field as the key",
                    ));
                }
                result.push(node("for", repeat.for_token.span, vec![rows, key], body));
            }
            other => {
                return Err(Error::new(
                    other.span(),
                    "use a registered PascalCase Syna component",
                ));
            }
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_missing_keys_duplicate_fields_and_unsupported_interpolation() {
        for (source, reason) in [
            ("for row in rows { Label { text: row.name } }", "key"),
            ("Label { text: 1, text: 2 }", "duplicate"),
            (r#"Label { text: "Hello {name}" }"#, "interpolated"),
        ] {
            let call = syn2::parse_str::<CallBody>(source).unwrap();
            let error = children(&mut Captures::default(), &call.body).unwrap_err();
            assert!(error.to_string().to_lowercase().contains(reason), "{error}");
        }
    }
}
