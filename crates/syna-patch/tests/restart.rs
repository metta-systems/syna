use std::{fs, process::Command};

#[test]
#[ignore = "builds a disposable Cargo application twice"]
fn launcher_rebuilds_after_recovery_and_restores_latest_state() {
    let workspace = tempfile::tempdir().unwrap();
    let root = workspace.path();
    fs::create_dir(root.join("src")).unwrap();
    fs::write(
        root.join("Cargo.toml"),
        format!(
            r#"
[workspace]
[package]
name="patch-fixture"
edition="2024"
version="0.1.0"
[features]
dev=[]
[dependencies]
syna-patch={{path={:?}}}
syna-world={{path={:?}}}
"#,
            env!("CARGO_MANIFEST_DIR"),
            concat!(env!("CARGO_MANIFEST_DIR"), "/../syna-world")
        ),
    )
    .unwrap();
    fs::write(root.join("src/main.rs"), include_str!("fixture/app.rs")).unwrap();
    fs::write(
        root.join("src/policy.rs"),
        include_str!("../../../examples/markdown-common/src/behavior.rs"),
    )
    .unwrap();
    fs::write(root.join("src/version.rs"), "pub const VERSION:u32=1;").unwrap();
    let run = |command: &mut Command| {
        let status = command
            .current_dir(root)
            .env("CARGO_NET_OFFLINE", "true")
            .env("CARGO_TARGET_DIR", root.join("target"))
            .env_remove("SYNA_RESTORE")
            .status()
            .unwrap();
        assert!(status.success());
    };
    run(Command::new("cargo").arg("generate-lockfile"));
    run(Command::new(env!("CARGO_BIN_EXE_syna-patch")).args(["patch-fixture", "--", "--inspect"]));
    assert_eq!(
        fs::read_to_string(root.join("restored")).unwrap(),
        "latest draft"
    );
}
