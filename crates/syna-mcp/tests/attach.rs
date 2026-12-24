#![cfg(unix)]
use {
    serde_json::{Value, json},
    std::{
        io::{BufRead, BufReader, Write},
        os::unix::fs::PermissionsExt,
        process::{self, Command, Stdio},
    },
    syna_mcp::{Endpoint, Server},
};

#[test]
fn attachment_is_private_and_reconnects_without_restarting_the_server() {
    let directory = std::env::temp_dir().join(format!("syna-mcp-{}", process::id()));
    let server = Server::start(Endpoint::Listen(directory.clone()), |request| {
        if let Some(request) = request {
            request.reject("test window");
        }
    })
    .unwrap();
    assert_eq!(
        directory.metadata().unwrap().permissions().mode() & 0o777,
        0o700
    );
    assert!(Server::start(Endpoint::Listen(directory.clone()), |_| {}).is_err());
    for _ in 0..2 {
        let mut child = Command::new(env!("CARGO_BIN_EXE_syna-mcp"))
            .arg("--attach")
            .arg(&directory)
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
    assert!(!directory.exists());
}
