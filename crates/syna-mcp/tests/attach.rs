#![cfg(any(unix, windows))]
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use {
    serde_json::{Value, json},
    std::{
        io::{BufRead, BufReader, Write},
        process::{self, Command, Stdio},
    },
    syna_mcp::{Endpoint, Server},
};

#[test]
fn attachment_is_private_and_reconnects_without_restarting_the_server() {
    #[cfg(unix)]
    let address = std::env::temp_dir().join(format!("syna-mcp-{}", process::id()));
    #[cfg(windows)]
    let address = std::path::PathBuf::from(format!("test-{}", process::id()));
    let server = Server::start(Endpoint::Listen(address.clone()), |request| {
        if let Some(request) = request {
            request.reject("test window");
        }
    })
    .unwrap();
    #[cfg(unix)]
    assert_eq!(
        address.metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(Server::start(Endpoint::Listen(address.clone()), |_| {}).is_err());
    for _ in 0..2 {
        let mut child = Command::new(env!("CARGO_BIN_EXE_syna-mcp"))
            .arg("--attach")
            .arg(&address)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut input = child.stdin.take().unwrap();
        let initialize = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{
            "protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"bridge-test","version":"1"}
        }});
        writeln!(input, "{initialize}").unwrap();
        let response: Value = serde_json::from_str(&output.next().unwrap().unwrap()).unwrap();
        assert!(response["result"]["capabilities"]["tools"].is_object());
        let initialized = json!({"jsonrpc":"2.0","method":"notifications/initialized"});
        let call = json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"ui_tree","arguments":{}}});
        writeln!(input, "{initialized}\n{call}").unwrap();
        let response: Value = serde_json::from_str(&output.next().unwrap().unwrap()).unwrap();
        assert_eq!(response["result"]["content"][0]["text"], "test window");
        drop(input);
        assert!(child.wait().unwrap().success());
    }
    drop(server);
    #[cfg(unix)]
    assert!(!address.exists());
    #[cfg(windows)]
    {
        for _ in 0..100 {
            if Server::start(Endpoint::Listen(address.clone()), |_| {}).is_ok() {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        panic!("pipe name still reserved after shutdown");
    }
}

#[cfg(windows)]
#[test]
fn rejects_paths_and_invalid_pipe_names() {
    for name in [
        "",
        r"\\host\pipe\remote",
        "a/b",
        "a:b",
        "..",
        &"x".repeat(65),
    ] {
        assert!(Server::start(Endpoint::Listen(name.into()), |_| {}).is_err());
    }
}
