//! Cargo builds run outside the UI thread. The supervisor owns the handoff directory.
use {
    serde_json::Value,
    std::{
        fs, io,
        path::{Path, PathBuf},
        process::Command,
    },
};

pub fn build(package: &str) -> Result<PathBuf, String> {
    let output = Command::new("cargo")
        .args([
            "build",
            "--locked",
            "-p",
            package,
            "--bin",
            package,
            "--no-default-features",
            "--features",
            "dev",
            "--message-format=json-render-diagnostics",
        ])
        .output()
        .map_err(|error| error.to_string())?;
    let diagnostics = String::from_utf8_lossy(&output.stderr);
    eprint!("{diagnostics}");
    if !output.status.success() {
        return Err(diagnostics.into_owned());
    }
    output
        .stdout
        .split(|byte| *byte == b'\n')
        .filter_map(|line| serde_json::from_slice::<Value>(line).ok())
        .find_map(|message| {
            if message["target"]["name"] == package {
                message["executable"].as_str().map(PathBuf::from)
            } else {
                None
            }
        })
        .ok_or_else(|| format!("no executable for {package}"))
}

/// Use the binary's dep-info so editing an unrelated example can't restart this window.
pub(crate) fn sources(executable: &Path, module: &Path) -> io::Result<Vec<PathBuf>> {
    let root = std::env::current_dir()?.canonicalize()?;
    let data = fs::read_to_string(executable.with_extension("d"))?;
    let mut files = std::collections::BTreeSet::new();
    let line = data
        .lines()
        .next()
        .and_then(|line| line.split_once(": "))
        .ok_or_else(|| io::Error::other("missing Cargo dep-info"))?
        .1;
    for word in line.replace("\\ ", "\0").split_ascii_whitespace() {
        let path = PathBuf::from(word.replace('\0', " "));
        if !path.ends_with("Cargo.toml") && path.extension().is_none_or(|ext| ext != "rs") {
            continue;
        }
        let Ok(path) = path.canonicalize() else {
            continue;
        };
        if !path.starts_with(&root) || path.starts_with(root.join("target")) {
            continue;
        }
        for ancestor in path.ancestors().skip(1) {
            let manifest = ancestor.join("Cargo.toml");
            if manifest.is_file() {
                files.insert(manifest);
            }
            if ancestor == root {
                break;
            }
        }
        files.insert(path);
    }
    files.remove(module);
    Ok(core::iter::once(module.to_owned()).chain(files).collect())
}

pub fn run(package: &str, args: &[String]) -> Result<(), String> {
    let mut executable = build(package)?;
    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(fs::Permissions::from_mode(0o700));
    }
    let directory = builder
        .prefix("syna-dev-")
        .tempdir()
        .map_err(|error| error.to_string())?;
    let state = directory.path().join("state.json");
    let next = directory.path().join("restart");
    if let Some(path) = std::env::var_os("SYNA_RESTORE") {
        fs::copy(path, &state).map_err(|error| error.to_string())?;
    }
    let result = (|| loop {
        // Windows locks an executing file. Run a private copy while Cargo links its replacement.
        let instance = tempfile::tempdir_in(directory.path()).map_err(|error| error.to_string())?;
        let running = instance.path().join(executable.file_name().unwrap());
        fs::copy(&executable, &running).map_err(|error| error.to_string())?;
        let status = Command::new(&running)
            .args(args)
            .env("SYNA_DEV", "1")
            .env("SYNA_DEV_BINARY", &executable)
            .env("SYNA_DEV_PACKAGE", package)
            .env("SYNA_DEV_DIR", directory.path())
            .status()
            .map_err(|error| error.to_string())?;
        if !status.success() {
            return Err(format!("{package} exited with {status}"));
        }
        if !next.exists() {
            return Ok(());
        }
        executable = serde_json::from_slice(&fs::read(&next).map_err(|error| error.to_string())?)
            .map_err(|error| error.to_string())?;
        fs::remove_file(&next).map_err(|error| error.to_string())?;
    })();
    if state.exists() {
        let saved = directory.keep().join("state.json");
        eprintln!(
            "Unrestored checkpoint saved at {}. Set SYNA_RESTORE to this file to retry.",
            saved.display()
        );
    }
    result
}
