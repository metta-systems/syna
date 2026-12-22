//! Leptos-style composition for the Syna declarative registry.
use {
    proc_macro::TokenStream,
    quote::ToTokens,
    rstml::node::{Node as Tag, NodeAttribute},
    syn::{Error, Expr, Pat, Result, spanned::Spanned},
    syna_syntax::{
        Node,
        macros::{Captures, node},
    },
};

/// Compile a component tree with Show and keyed For into a Syna document.
/// Inline closures produce a screen-owned `BoundDocument`. Pass it by value
/// to `mount` or `reconcile`. Read signals with `context.read(signal)?`
/// inside computed properties. Event handlers receive a `NativeEvent`.
#[proc_macro]
pub fn view(input: TokenStream) -> TokenStream {
    let mut captures = Captures::default();
    let tags = match rstml::parse2(input.into()) {
        Ok(tags) => tags,
        Err(error) => return error.into_compile_error().into(),
    };
    children(&mut captures, &tags)
        .and_then(|roots| captures.expand(roots))
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

fn children(captures: &mut Captures, tags: &[Tag]) -> Result<Vec<Node>> {
    let mut result = vec![];
    for tag in tags {
        let Tag::Element(element) = tag else {
            return Err(Error::new(tag.span(), "expected a Syna component"));
        };
        let location = element.name().span();
        let name = element.name().to_string();
        let mut properties = vec![];
        let mut binding = None;
        let mut key = None;
        for attribute in element.attributes() {
            let NodeAttribute::Attribute(field) = attribute else {
                return Err(Error::new(attribute.span(), "expected a named property"));
            };
            let field_name = field.key.to_string();
            let span = field.key.span();
            if name == "For"
                && let Some(variable) = field_name.strip_prefix("let:")
            {
                if binding.replace(variable.to_owned()).is_some() || field.value().is_some() {
                    return Err(Error::new(span, "expected one let:row"));
                }
                continue;
            }
            let value = field
                .value()
                .ok_or_else(|| Error::new(span, "expected a property value"))?;
            // rstml uses syn 3 while dioxus-rsx and shared lowering use syn 2.
            let value = &syn::parse2::<Expr>(value.to_token_stream())?;
            match (name.as_str(), field_name.as_str()) {
                ("For", "key") => {
                    let Expr::Closure(closure) = value else {
                        return Err(Error::new(span, "expected key=|row| row.id"));
                    };
                    let Some(Pat::Ident(parameter)) = closure.inputs.first() else {
                        return Err(Error::new(span, "expected a row identifier"));
                    };
                    if closure.inputs.len() != 1 || key.is_some() {
                        return Err(Error::new(span, "expected one key with one parameter"));
                    }
                    key = Some((
                        parameter.ident.to_string(),
                        captures.property("key", span, &closure.body)?,
                    ));
                }
                ("Show", "when") => properties.push(captures.property("condition", span, value)?),
                _ => properties.push(captures.property(&field_name, span, value)?),
            }
        }
        let body = children(captures, &element.children)?;
        match name.as_str() {
            "Show" => {
                if properties.len() != 1 || properties[0].name != "condition" {
                    return Err(Error::new(location, "expected Show when=condition"));
                }
                result.push(node("if", location, properties, body));
            }
            "For" => {
                let Some((variable, key)) = key else {
                    return Err(Error::new(location, "expected a keyed For"));
                };
                if binding.as_deref() != Some(&variable)
                    || properties.len() != 1
                    || properties[0].name != "each"
                {
                    return Err(Error::new(
                        location,
                        "expected For each=items key=|row| row.id let:row",
                    ));
                }
                properties[0].name = variable;
                properties.push(key);
                result.push(node("for", location, properties, body));
            }
            _ => result.push(node(&name, location, properties, body)),
        }
    }
    Ok(result)
}

#[cfg(test)]
mod tests {
    use {super::*, quote::quote};

    #[test]
    fn rejects_ambiguous_control_flow() {
        for tags in [
            quote!(<For each=rows let:row />),
            quote!(<For each=rows key=|item| item.id let:row />),
            quote!(<Show />),
        ] {
            assert!(children(&mut Captures::default(), &rstml::parse2(tags).unwrap()).is_err());
        }
    }
}
