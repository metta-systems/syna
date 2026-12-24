#![cfg(feature = "mcp")]

use {
    serde_json::{Value, json},
    std::{
        io::{BufRead, BufReader, Write},
        process::{Child, ChildStdout, Command, Stdio},
    },
};

struct Client {
    app: Child,
    output: BufReader<ChildStdout>,
    sequence: u32,
}

impl Client {
    fn send(&mut self, message: Value) {
        writeln!(self.app.stdin.as_mut().unwrap(), "{message}").unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.sequence += 1;
        self.send(json!({"jsonrpc":"2.0","id":self.sequence,"method":method,"params":params}));
        let mut line = String::new();
        loop {
            line.clear();
            assert_ne!(self.output.read_line(&mut line).unwrap(), 0);
            let response: Value = serde_json::from_str(&line).unwrap();
            if response["id"] == self.sequence {
                assert!(response.get("result").is_some(), "{response}");
                return response["result"].clone();
            }
        }
    }

    fn call(&mut self, name: &str, arguments: Value) -> Value {
        self.request("tools/call", json!({"name":name,"arguments":arguments}))
    }

    fn tree(&mut self) -> Vec<Value> {
        let mut nodes = Vec::new();
        let mut offset = 0;
        loop {
            let result = self.call("ui_tree", json!({"offset":offset}));
            let page: Value =
                serde_json::from_str(result["content"][0]["text"].as_str().unwrap()).unwrap();
            nodes.extend(page["nodes"].as_array().unwrap().iter().cloned());
            let Some(next) = page["next_offset"].as_u64() else {
                return nodes;
            };
            assert!(next > offset);
            offset = next;
        }
    }
}

#[test]
fn stdio_client_reads_pixels_and_controls_one_persistent_reader() {
    let mut app = Command::new(env!("CARGO_BIN_EXE_markdown-mcp"))
        .arg("--headless")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let output = BufReader::new(app.stdout.take().unwrap());
    let mut client = Client {
        app,
        output,
        sequence: 0,
    };
    let info=client.request("initialize",json!({"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"syna-test","version":"1"}}));
    assert!(info["capabilities"]["tools"].is_object());
    client.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    let list = client.request("tools/list", json!({}));
    assert!(
        list["tools"]
            .as_array()
            .unwrap()
            .iter()
            .any(|tool| tool["name"] == "ui_tree")
    );
    let first = client.call("ui_screenshot", json!({}));
    assert_eq!(first["content"][0]["mimeType"], "image/png");
    assert!(
        first["content"][0]["data"]
            .as_str()
            .unwrap()
            .starts_with("iVBOR")
    );
    let nodes = client.tree();
    let button = nodes
        .iter()
        .find(|node| node["label"] == "Exposure notes" && node["role"] == "Button")
        .unwrap();
    assert!(button["bounds"].is_array() && button["id"].is_string());
    let clicked = client.call("ui_action", json!({"id":button["id"],"action":"click"}));
    assert_ne!(clicked["isError"], true);
    assert!(client.call("ui_screenshot", json!({})) != first);
    for (name, args) in [
        ("ui_key", json!({"key":"Ctrl+f"})),
        ("ui_type", json!({"text":"Exposure notes"})),
    ] {
        assert_ne!(client.call(name, args)["isError"], true);
    }
    let find = client
        .tree()
        .into_iter()
        .find(|node| node["label"] == "Find in document")
        .unwrap();
    assert_eq!(find["value"], "Exposure notes");
    client.call("ui_key", json!({"key":"Escape"}));
    assert_eq!(
        client.call("ui_action", json!({"id":find["id"],"action":"focus"}))["isError"],
        true
    );
    assert_eq!(
        client.call("ui_tap", json!({"x":-1,"y":0}))["isError"],
        true
    );
    assert_ne!(client.call("ui_scroll", json!({"dy":30}))["isError"], true);
    drop(client.app.stdin.take());
    assert!(client.app.wait().unwrap().success());
}
