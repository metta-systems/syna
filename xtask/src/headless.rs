use anyhow::{Result, ensure};
use cmd_lib::{run_cmd, run_fun};

fn check_graph(mode: &str, graph: &str, compiled: bool) -> Result<()> {
    for line in graph.lines() {
        let mut fields = line.split_whitespace();
        let Some(name) = fields.next() else { continue };
        ensure!(
            !matches!(
                name,
                "syna-host-winit" | "winit" | "wgpu" | "accesskit" | "arboard"
            ),
            "Desktop dependency in {mode} replay: {line}"
        );
        if compiled {
            let parser = name.starts_with("syna-ui-")
                || matches!(name, "dioxus-rsx" | "rstml" | "roxmltree")
                || (name == "syna-syntax"
                    && fields
                        .skip(1)
                        .flat_map(|f| f.split(','))
                        .any(|f| matches!(f, "parser" | "xml" | "tokens")));
            ensure!(!parser, "Runtime parser in {mode} replay: {line}");
        }
    }
    Ok(())
}

pub fn host() -> Result<()> {
    let flags = [
        "--locked",
        "-p",
        "host-demo",
        "--no-default-features",
        "--features",
        "headless",
    ];
    let graph = run_fun!(cargo tree $[flags] --edges normal --prefix none)?;
    check_graph("host", &graph, false)?;
    run_cmd!(cargo run $[flags])?;
    Ok(())
}

pub fn compare() -> Result<()> {
    let mut outputs = Vec::new();
    for adapter in [
        "ecs",
        "dioxus",
        "leptos",
        "flutter",
        "syna",
        "slint",
        "qtdesigner",
        "gtkbuilder",
        "gtk3",
        "qml",
    ] {
        let modes: &[&str] = match adapter {
            "ecs" | "dioxus" | "leptos" | "flutter" => &[""],
            _ => &["runtime", "generated"],
        };
        for &delivery in modes {
            let mode = match (adapter, delivery) {
                ("syna", _) => delivery.to_owned(),
                (_, "") => adapter.to_owned(),
                _ => format!("{adapter}-{delivery}"),
            };
            let package = format!(
                "markdown-window-{}",
                if adapter == "gtk3" {
                    "gtkbuilder"
                } else {
                    adapter
                }
            );
            let features = match (adapter, delivery) {
                (_, "") => "headless".to_owned(),
                ("gtk3", _) => format!("headless,gtk3,{delivery}"),
                _ => format!("headless,{delivery}"),
            };
            let flags = [
                "--locked",
                "-p",
                &package,
                "--no-default-features",
                "--features",
                &features,
            ];
            let graph = run_fun!(cargo tree $[flags] --edges "normal,no-proc-macro" --prefix none --format "{p} {f}")?;
            check_graph(
                &mode,
                &graph,
                delivery == "generated" || matches!(adapter, "dioxus" | "leptos"),
            )?;
            let output = format!("target/markdown-comparison/{mode}");
            let keyboard = format!("{output}/keyboard");
            run_cmd!(cargo run --release $[flags] -- --compare $output)?;
            run_cmd!(cargo run --release $[flags] -- --headless examples/markdown-common/keyboard.kdl $keyboard)?;
            outputs.push(output);
        }
    }
    run_cmd!(cargo run --release --locked -p markdown-common --example compare -- --keyboard $[outputs])?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_desktop_crates_in_every_mode() {
        assert!(check_graph("host", "portable v1\nwgpu v1", false).is_err());
        assert!(check_graph("host", "wgpu-types v1", false).is_ok());
    }

    #[test]
    fn allows_parsers_only_in_runtime_modes() {
        let graph = "syna-syntax v1 default,xml";
        assert!(check_graph("runtime", graph, false).is_ok());
        assert!(check_graph("generated", graph, true).is_err());
    }
}
