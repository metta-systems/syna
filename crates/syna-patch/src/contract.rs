// Shared by the attribute and the development compiler.
use {
    quote::ToTokens,
    syn::{FnArg, Item, ItemFn, ItemMod, Pat, ReturnType},
};

pub fn functions(module: &ItemMod) -> syn::Result<Vec<&ItemFn>> {
    let invalid = |item: &dyn ToTokens| {
        syn::Error::new_spanned(
            item.to_token_stream(),
            "use ordinary public functions taking up to two u32, usize or u64 arguments and returning one such value",
        )
    };
    let (_, items) = module.content.as_ref().ok_or_else(|| invalid(module))?;
    let scalar = |ty: &syn::Type| {
        matches!(
            ty.to_token_stream().to_string().as_str(),
            "u32" | "u64" | "usize"
        )
    };
    items
        .iter()
        .map(|item| {
            let Item::Fn(function) = item else {
                return Err(invalid(item));
            };
            let sig = &function.sig;
            let argument = |arg: &FnArg| {
                let FnArg::Typed(arg) = arg else { return false };
                let Pat::Ident(name) = &*arg.pat else {
                    return false;
                };
                arg.attrs.is_empty()
                    && scalar(&arg.ty)
                    && name.attrs.is_empty()
                    && name.by_ref.is_none()
                    && name.subpat.is_none()
            };
            if !matches!(function.vis, syn::Visibility::Public(_))
                || !function.attrs.is_empty()
                || sig.abi.is_some()
                || sig.variadic.is_some()
                || !matches!(sig.safety, syn::Safety::Default)
                || sig.asyncness.is_some()
                || sig.constness.is_some()
                || !sig.generics.params.is_empty()
                || sig.generics.where_clause.is_some()
                || sig.inputs.len() > 2
                || !matches!(&sig.output, ReturnType::Type(_, ty) if scalar(ty))
                || !sig.inputs.iter().all(argument)
            {
                return Err(invalid(item));
            }
            Ok(function)
        })
        .collect()
}

pub fn signature(module: &ItemMod, functions: &[&ItemFn]) -> String {
    let mut signature = module.ident.to_string();
    for function in functions {
        signature.push_str("::");
        signature.push_str(&function.sig.ident.to_string());
        signature.push('(');
        for argument in &function.sig.inputs {
            let FnArg::Typed(argument) = argument else {
                unreachable!()
            };
            signature.push_str(&argument.ty.to_token_stream().to_string());
            signature.push(',');
        }
        signature.push(')');
        let ReturnType::Type(_, ty) = &function.sig.output else {
            unreachable!()
        };
        signature.push_str(&ty.to_token_stream().to_string());
    }
    signature
}
