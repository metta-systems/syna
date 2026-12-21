//! Compile source messages while keeping the expansion independent of crate aliases.
mod syntax;

use {
    proc_macro::TokenStream,
    quote::quote,
    syn::{Path, Token, parse::ParseStream, parse_macro_input},
};

#[proc_macro]
pub fn expand_message(input: TokenStream) -> TokenStream {
    let parse = |input: ParseStream| {
        let constructor: Path = input.parse()?;
        input.parse::<Token![,]>()?;
        let message: syntax::Message = input.parse()?;
        Ok((constructor, message))
    };
    let (constructor, message) = parse_macro_input!(input with parse);
    let syntax::Message {
        source,
        context,
        pattern,
        arguments,
    } = message;
    let context = match context {
        Some(tag) => quote!(::core::option::Option::Some(#tag)),
        None => quote!(::core::option::Option::None),
    };
    let bindings = arguments.iter().map(|(name, value)| {
        let key = name.to_string();
        quote!(.argument(#key, ::core::clone::Clone::clone(&(#value))))
    });
    quote!(#constructor(#source, #context, #pattern) #(#bindings)*).into()
}
