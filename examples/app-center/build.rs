use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    for (directory, extension, file) in
        [("icons", "png", "icons.rs"), ("yaru", "svg", "symbols.rs")]
    {
        println!("cargo:rerun-if-changed=assets/{directory}");
        let mut names: Vec<_> = fs::read_dir(format!("assets/{directory}"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.extension().is_some_and(|ext| ext == extension))
            .collect();
        names.sort();
        let mut code = String::from("match name {\n");
        for path in names {
            let name = path.file_stem().unwrap().to_str().unwrap();
            let asset = format!("/assets/{directory}/{name}.{extension}");
            writeln!(
            code,
            r#"{name:?} => Some(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), {asset:?})).as_slice()),"#
        ).unwrap();
        }
        if extension == "svg" {
            code.push_str("_ => None }.expect(\"unknown Yaru symbol\")");
        } else {
            code.push_str("_ => None }");
        }
        fs::write(
            PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(file),
            code,
        )
        .unwrap();
    }
}
