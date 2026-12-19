fn main() {
    #[cfg(feature = "generated")]
    {
        println!("cargo:rerun-if-changed=ui/toolbar.syna");
        let source = std::fs::read_to_string("ui/toolbar.syna").unwrap();
        let document = syna_syntax::parse("ui/toolbar.syna", &source)
            .unwrap_or_else(|error| panic!("{error}"));
        let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(
            output.join("toolbar.rs"),
            syna_syntax::generate_rust(&document),
        )
        .unwrap();
    }
}
