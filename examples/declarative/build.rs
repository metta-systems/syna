#[cfg(feature = "generated")]
include!("toolbar_import.rs");

fn main() {
    #[cfg(feature = "generated")]
    {
        let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        for (name, document) in imported_toolbars() {
            println!("cargo:rerun-if-changed={}", document.file);
            std::fs::write(
                output.join(format!("{name}.rs")),
                syna_syntax::generate_rust(&document),
            )
            .unwrap();
        }
        for name in [
            "toolbar",
            "avatar",
            "composition",
            "responsive",
            "services",
            "states",
        ] {
            let path = format!("ui/{name}.syna");
            println!("cargo:rerun-if-changed={path}");
            let source = std::fs::read_to_string(&path).unwrap();
            let document =
                syna_syntax::parse(&path, &source).unwrap_or_else(|error| panic!("{error}"));
            std::fs::write(
                output.join(format!("{name}_exports.rs")),
                syna_syntax::generate_accessors(&document),
            )
            .unwrap();
            std::fs::write(
                output.join(format!("{name}.rs")),
                syna_syntax::generate_rust(&document),
            )
            .unwrap();
        }
    }
}
