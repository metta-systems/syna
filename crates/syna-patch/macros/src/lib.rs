#[path = "../../src/contract.rs"]
mod contract;

use {
    proc_macro::TokenStream,
    quote::quote,
    syn::{FnArg, ItemMod, Pat, parse_macro_input},
};

#[proc_macro_attribute]
pub fn patchable(_: TokenStream, input: TokenStream) -> TokenStream {
    let module = parse_macro_input!(input as ItemMod);
    let functions = match contract::functions(&module) {
        Ok(functions) => functions,
        Err(error) => {
            let mut original = module;
            let Some((_, items)) = &mut original.content else {
                return error.to_compile_error().into();
            };
            items.push(syn::parse_quote!(
                pub const PATCH: ::syna::patch::Module = ::syna::patch::Module { signature: "" };
            ));
            return quote!(#original).into();
        }
    };
    let signature = contract::signature(&module, &functions);
    let name = &module.ident;
    let visibility = &module.vis;
    let wrappers = functions.iter().enumerate().map(|(index, function)| {
        let sig = &function.sig;
        let body = &function.block;
        let mut words = vec![quote!(0u64); 2];
        for (word, input) in words.iter_mut().zip(&sig.inputs) {
            let FnArg::Typed(input) = input else {
                unreachable!()
            };
            let Pat::Ident(arg) = &*input.pat else {
                unreachable!()
            };
            let ident = &arg.ident;
            *word = quote!(#ident as u64);
        }
        quote! {
            pub #sig {
                if let Some(value) = ::syna::patch::invoke(PATCH, #index as u32, [#(#words),*]) {
                    return value as _;
                }
                #body
            }
        }
    });
    quote! {
        #visibility mod #name {
            pub const PATCH: ::syna::patch::Module = ::syna::patch::Module {
                signature: #signature
            };

            #(#wrappers)*
        }
    }
    .into()
}
