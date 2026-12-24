mod crates;
mod headless;
mod web;
use anyhow::{Context, Result, bail, ensure};
use cmd_lib::{run_cmd, run_fun};
use serde::Deserialize;
use std::{env, path::PathBuf, process::Command, time::Duration};
use wait_timeout::ChildExt;

#[derive(Deserialize)]
struct Workspace {
    workspace_root: PathBuf,
    target_directory: PathBuf,
    packages: Vec<Package>,
}
#[derive(Deserialize)]
struct Package {
    name: String,
    manifest_path: PathBuf,
    targets: Vec<Target>,
    dependencies: Vec<Dependency>,
}
#[derive(Deserialize)]
struct Target {
    name: String,
    kind: Vec<String>,
    #[serde(default, rename = "required-features")]
    required_features: Vec<String>,
}
#[derive(Deserialize)]
struct Dependency {
    name: String,
    kind: Option<String>,
    optional: bool,
}

fn metadata() -> Result<Workspace> {
    let json = run_fun!(cargo metadata --locked --no-deps --format-version 1)?;
    Ok(serde_json::from_str(&json)?)
}

fn main() -> Result<()> {
    env::set_current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))?;
    let args = env::args().skip(1).collect::<Vec<_>>();
    let args = args.iter().map(String::as_str).collect::<Vec<_>>();
    match args.as_slice() {
        ["host-headless"] => headless::host(),
        ["markdown-compare"] => headless::compare(),
        [task @ ("check-deps" | "crates")] => {
            crates::check(metadata()?.packages, *task == "crates")
        }
        [task @ ("windows-smoke" | "linux-smoke"), rest @ ..] if rest.len() <= 1 => {
            let seconds = rest.first().copied().unwrap_or("60").parse()?;
            ensure!(seconds > 0, "Timeout must be positive");
            run_cmd!(cargo build --workspace)?;
            smoke(
                metadata()?,
                *task == "linux-smoke",
                Duration::from_secs(seconds),
            )
        }
        ["serve", rest @ ..] if rest.len() <= 1 => {
            web::serve(rest.first().copied().unwrap_or("8080").parse()?)
        }
        ["web-tools"] => Ok(
            run_cmd!(cargo install wasm-bindgen-cli --locked --version 0.2.130 --bin wasm-bindgen --root target/web-tools)?,
        ),
        ["web-build"] => web::build("dev", false),
        ["web-build", profile] => web::build(profile, false),
        ["web-dom-build"] => web::build("release", true),
        _ => bail!(
            "Usage: cargo xtask host-headless | markdown-compare | check-deps | crates | windows-smoke [seconds] | linux-smoke [seconds] | web-tools | web-build [profile] | web-dom-build | serve [port]"
        ),
    }
}

fn smoke(workspace: Workspace, vulkan: bool, timeout: Duration) -> Result<()> {
    let examples = workspace.workspace_root.join("examples");
    let mut failures = Vec::new();
    let mut count = 0;
    for package in workspace.packages {
        if !package.manifest_path.starts_with(&examples) {
            continue;
        }
        for target in package.targets {
            if !target.kind.iter().any(|k| k == "bin") || !target.required_features.is_empty() {
                continue;
            }
            let demo = target.name;
            println!("Running {demo}");
            count += 1;
            // Direct child ownership lets us terminate and reap a timed-out demo.
            let mut cmd = Command::new(
                workspace
                    .target_directory
                    .join("debug")
                    .join(format!("{demo}{}", env::consts::EXE_SUFFIX)),
            );
            if vulkan {
                cmd.env("WGPU_BACKEND", "vulkan");
            }
            if !matches!(demo.as_str(), "counter" | "declarative") {
                cmd.arg("--smoke");
            }
            let mut child = cmd.spawn().with_context(|| format!("Starting {demo}"))?;
            match child.wait_timeout(timeout)? {
                Some(status) if status.success() => (),
                Some(status) => failures.push(format!("{demo} ({status})")),
                None => {
                    child.kill()?;
                    child.wait()?;
                    failures.push(format!("{demo} (timeout)"));
                }
            }
        }
    }
    ensure!(count > 0, "No example programs found");
    ensure!(failures.is_empty(), "Failed demos: {}", failures.join(", "));
    println!("Passed all {count} demos");
    Ok(())
}
