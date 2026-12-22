#[path = "../../common/a2ui_search.rs"]
mod search;

fn main() -> Result<(), String> {
    search::run()
}

fn initial() -> String {
    let document = syna_syntax::parse("ui/search.syna", include_str!("../ui/search.syna"))
        .expect("valid search markup");
    let data = serde_json::json!({
        "query": "audio",
        "results": [],
        "status": "Try audio, image or text.",
        "detail": ""
    });
    syna_a2ui::markup::create_surface("search", &document, data)
        .expect("valid A2UI description")
        .to_string()
}

#[test]
fn same_initial_surface_as_json_example() {
    let actual: serde_json::Value = serde_json::from_str(&initial()).unwrap();
    let expected: serde_json::Value =
        serde_json::from_str(include_str!("../../a2ui-search/ui/search.json")).unwrap();
    assert_eq!(actual, expected);
}

#[test]
fn rejects_ambiguous_keys_and_out_of_scope_bindings() {
    for source in [
        r#"Column key="root" { Text key="root" text="Duplicate" }"#,
        r#"Text key="root" text=app.name"#,
        r#"List key="root" { for app in model.results key=app.name { Text key="name" text=app.name } }"#,
    ] {
        let document = syna_syntax::parse("test.syna", source).unwrap();
        let error = syna_a2ui::markup::create_surface("search", &document, serde_json::json!({}))
            .unwrap_err();
        assert_eq!(error.file, "test.syna");
    }
}
