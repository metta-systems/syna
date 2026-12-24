use anyhow::{Result, ensure};
use cmd_lib::run_cmd;
use std::{
    fs,
    path::{Path, PathBuf},
};
use tiny_http::{Header, Response, Server};

pub fn build(profile: &str, dom: bool) -> Result<()> {
    ensure!(
        !profile.is_empty()
            && profile
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_')),
        "Invalid profile"
    );
    let dir = if profile == "dev" { "debug" } else { profile };
    let target = super::metadata()?.target_directory;
    let bindgen = Path::new("target/web-tools/bin")
        .join(format!("wasm-bindgen{}", std::env::consts::EXE_SUFFIX));
    for (package, name) in [
        ("host-demo", "counter"),
        ("a2ui-search", "a2ui-search"),
        ("a2ui-search-syna", "a2ui-search-syna"),
        ("markdown-window-ecs", "markdown-window-ecs"),
    ] {
        if dom && name != "a2ui-search" {
            continue;
        }
        let example = format!("web-{name}");
        run_cmd!(cargo build --profile $profile --target wasm32-unknown-unknown -p $package --example $example --no-default-features)?;
        let wasm = target
            .join("wasm32-unknown-unknown")
            .join(dir)
            .join("examples")
            .join(format!("{}.wasm", example.replace('-', "_")));
        run_cmd!($bindgen --target web --out-dir target/web $wasm)?;
    }
    let source = if dom {
        run_cmd!(cargo run --quiet -p a2ui-search --example dom-fixture)?;
        "examples/a2ui-search/web"
    } else {
        fs::copy("examples/markdown-common/sample.md", "target/web/sample.md")?;
        "examples/host/web"
    };
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let path = entry.path();
        let include = if dom {
            entry.file_name().to_string_lossy().starts_with("dom.")
        } else {
            matches!(
                path.extension().and_then(|e| e.to_str()),
                Some("html" | "js")
            )
        };
        if include {
            fs::copy(path, Path::new("target/web").join(entry.file_name()))?;
        }
    }
    Ok(())
}

fn resolve(root: &Path, url: &str) -> Option<PathBuf> {
    let path = url.split('?').next()?.strip_prefix('/')?;
    if path.contains(['\\', ':']) || path.starts_with('/') || path.split('/').any(|p| p == "..") {
        return None;
    }
    let file = root
        .join(if path.is_empty() { "index.html" } else { path })
        .canonicalize()
        .ok()?;
    (file.starts_with(root) && file.is_file()).then_some(file)
}

pub fn serve(port: u16) -> Result<()> {
    let root = fs::canonicalize("target/web")?;
    let server = Server::http(("127.0.0.1", port)).map_err(anyhow::Error::from_boxed)?;
    println!("Serving http://{}/", server.server_addr());
    for req in server.incoming_requests() {
        let Some(path) = resolve(&root, req.url()) else {
            let _ = req.respond(Response::empty(404));
            continue;
        };
        let mime = match path.extension().and_then(|ext| ext.to_str()) {
            Some("wasm") => "application/wasm",
            Some("js") => "text/javascript",
            Some("html") => "text/html; charset=utf-8",
            Some("css") => "text/css",
            Some("json") => "application/json",
            Some("png") => "image/png",
            Some("md") => "text/markdown; charset=utf-8",
            _ => "application/octet-stream",
        };
        match fs::File::open(path) {
            Ok(file) => {
                let _ = req.respond(
                    Response::from_file(file)
                        .with_header(Header::from_bytes("Content-Type", mime).unwrap()),
                );
            }
            Err(_) => {
                let _ = req.respond(Response::empty(404));
            }
        }
    }
    Ok(())
}

#[test]
fn rejects_paths_outside_root_and_strips_query() {
    let root = fs::canonicalize(env!("CARGO_MANIFEST_DIR")).unwrap();
    assert!(resolve(&root, "/../Cargo.toml").is_none());
    assert_eq!(
        resolve(&root, "/Cargo.toml?check"),
        Some(root.join("Cargo.toml"))
    );
}
