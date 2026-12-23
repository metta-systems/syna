use std::{env, fmt::Write, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=assets/icons");
    let mut names: Vec<_> = fs::read_dir("assets/icons")
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "png"))
        .collect();
    names.sort();
    let mut code = String::from("match name {\n");
    for path in names {
        let name = path.file_stem().unwrap().to_str().unwrap();
        let asset = format!("/assets/icons/{name}.png");
        writeln!(
            code,
            r#"{name:?} => Some(include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), {asset:?})).as_slice()),"#
        ).unwrap();
    }
    code.push_str("_ => None }");
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("icons.rs"),
        code,
    )
    .unwrap();
}
