use {
    proc_macro::TokenStream,
    quote::quote,
    syn::{FnArg, ItemFn, Pat, ReturnType, parse_macro_input},
};

#[proc_macro_attribute]
pub fn provider(options: TokenStream, input: TokenStream) -> TokenStream {
    let lifetime = if options.is_empty() {
        quote! {}
    } else {
        let option = parse_macro_input!(options as syn::Ident);
        if option != "keep_alive" {
            return syn::Error::new_spanned(option, "expected keep_alive")
                .into_compile_error()
                .into();
        }
        quote! {.keep_alive()}
    };
    let function = parse_macro_input!(input as ItemFn);
    let name = &function.sig.ident;
    let visibility = &function.vis;
    let attributes = &function.attrs;
    let ReturnType::Type(_, output) = &function.sig.output else {
        return syn::Error::new_spanned(function, "expected provider return type")
            .into_compile_error()
            .into();
    };
    let mut inputs = function.sig.inputs.iter();
    let Some(FnArg::Typed(reference)) = inputs.next() else {
        return syn::Error::new_spanned(function, "expected &ProviderRef parameter")
            .into_compile_error()
            .into();
    };
    let parameters = inputs.collect::<Vec<_>>();
    let mut names = Vec::new();
    for parameter in &parameters {
        if let FnArg::Typed(argument) = parameter
            && let Pat::Ident(pattern) = &*argument.pat
        {
            names.push(&pattern.ident);
        } else {
            return syn::Error::new_spanned(parameter, "expected named provider argument")
                .into_compile_error()
                .into();
        }
    }
    let body = &function.block;
    quote! {
        #(#attributes)*
        #visibility fn #name(#(#parameters),*) -> ::syna_providers::Provider<#output> {
            struct Declaration;
            ::syna_providers::Provider::new::<Declaration, _>(
                (#(#names,)*),
                |#reference, (#(#names,)*)| #body
            ) #lifetime
        }
    }
    .into()
}
