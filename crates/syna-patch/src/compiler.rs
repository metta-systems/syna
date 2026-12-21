use {
    super::{Entry, Generation, Module, contract},
    quote::quote,
    std::{fs, path::Path, process::Command, sync::Arc},
    syn::{Expr, FnArg, Item, Stmt},
};

// Only arithmetic on the supplied values can run in a retireable generation.
// Calls, macros, nested items and other code may retain callbacks or start threads.
fn scalar_expression(expression: &Expr) -> bool {
    match expression {
        Expr::Lit(value) => value.attrs.is_empty(),
        Expr::Path(value) => {
            value.attrs.is_empty() && value.qself.is_none() && value.path.get_ident().is_some()
        }
        Expr::Paren(value) => value.attrs.is_empty() && scalar_expression(&value.expr),
        Expr::Unary(value) => value.attrs.is_empty() && scalar_expression(&value.expr),
        Expr::Binary(value) => {
            value.attrs.is_empty()
                && scalar_expression(&value.left)
                && scalar_expression(&value.right)
        }
        Expr::Block(value) => value.attrs.is_empty() && scalar_block(&value.block),
        Expr::If(value) => {
            value.attrs.is_empty()
                && scalar_expression(&value.cond)
                && scalar_block(&value.then_branch)
                && value
                    .else_branch
                    .as_ref()
                    .is_some_and(|(_, other)| scalar_expression(other))
        }
        _ => false,
    }
}

fn scalar_block(block: &syn::Block) -> bool {
    matches!(
        block.stmts.as_slice(),
        [Stmt::Expr(expression, None)] if scalar_expression(expression)
    )
}

/// None means the source no longer has the compiled interface. Let Cargo decide
/// whether it builds as an ordinary application.
pub(crate) fn compile(
    module: Module,
    source: &str,
    cache: &Path,
) -> Result<Option<Arc<Generation>>, String> {
    let file = syn::parse_file(source).map_err(|error| error.to_string())?;
    let [Item::Mod(candidate)] = file.items.as_slice() else {
        return Ok(None);
    };
    let Ok(functions) = contract::functions(candidate) else {
        return Ok(None);
    };
    if module.signature != contract::signature(candidate, &functions) {
        return Ok(None);
    }
    if !file.attrs.is_empty()
        || !matches!(candidate.vis, syn::Visibility::Public(_))
        || !functions
            .iter()
            .all(|function| scalar_block(&function.block))
    {
        return Ok(None);
    }
    let attrs = &candidate.attrs;
    if quote!(#(#attrs)*).to_string()
        != quote!(#[cfg_attr(feature="dev", syna::patchable)]).to_string()
    {
        return Ok(None);
    }
    let name = &candidate.ident;
    let arms = functions.iter().enumerate().map(|(index, function)| {
        let ident = &function.sig.ident;
        let args = function
            .sig
            .inputs
            .iter()
            .zip([quote!(first), quote!(second)])
            .map(|(input, word)| {
                let FnArg::Typed(input) = input else {
                    unreachable!()
                };
                let ty = &input.ty;
                quote!(#word as #ty)
            });
        quote!(#index => #name::#ident(#(#args),*) as u64,)
    });
    let bridge = quote! {
        #[repr(C)]
        pub struct Reply {
            value: u64,
            ok: u32
        }

        #[unsafe(no_mangle)]
        pub extern "C" fn syna_entry_v1(index: u32, first: u64, second: u64) -> Reply {
            match std::panic::catch_unwind(|| match index as usize {
                #(#arms)*
                _ => unreachable!()
            }) {
                Ok(value) => Reply { value, ok: 1 },
                Err(_) => Reply { value: 0, ok: 0 },
            }
        }
    };
    let directory = tempfile::Builder::new()
        .prefix("syna-generation-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    let input = directory.path().join("behavior.rs");
    let output = directory
        .path()
        .join(format!("behavior{}", std::env::consts::DLL_SUFFIX));
    fs::write(
        &input,
        quote!(#[forbid(unsafe_code)] pub mod #name { #(#functions)* } #bridge).to_string(),
    )
    .map_err(|error| error.to_string())?;
    let result = Command::new("rustc")
        .args([
            "--crate-type=cdylib",
            "--edition=2024",
            "--crate-name=syna_behavior",
            "-C",
        ])
        .arg(format!("incremental={}", cache.display()))
        .arg(&input)
        .arg("-o")
        .arg(&output)
        .output()
        .map_err(|error| error.to_string())?;
    if !result.status.success() {
        return Err(String::from_utf8_lossy(&result.stderr).into_owned());
    }
    // Only the just-built library from this private directory is loaded. The
    // generated bridge has the same repr(C) return and scalar arguments as Entry.
    let library = unsafe { libloading::Library::new(output) }.map_err(|error| error.to_string())?;
    let entry = unsafe {
        *library
            .get::<Entry>(b"syna_entry_v1\0")
            .map_err(|error| error.to_string())?
    };
    Ok(Some(Arc::new(Generation {
        module,
        entry,
        _library: library,
        _directory: directory,
    })))
}
