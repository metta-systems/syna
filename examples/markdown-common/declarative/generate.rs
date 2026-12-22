fn main() {
    #[cfg(feature = "generated")]
    {
        println!("cargo:rerun-if-changed={}", frontend::PATH);
        let source = std::fs::read_to_string(frontend::PATH).unwrap();
        let document =
            frontend::parse(frontend::PATH, &source).unwrap_or_else(|error| panic!("{error}"));
        let output = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
        std::fs::write(
            output.join("exports.rs"),
            syna_syntax::generate_accessors(&document),
        )
        .unwrap();
        std::fs::write(
            output.join("reader.rs"),
            syna_syntax::generate_rust(&document),
        )
        .unwrap();
    }
}
