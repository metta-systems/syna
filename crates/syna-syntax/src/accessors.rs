use {
    super::*,
    core::fmt::Write,
    std::collections::{BTreeMap, BTreeSet},
};

/// Generate an extension trait for the static keyed components in one document.
/// Include each document's accessors in its own module. External component types
/// use the PascalCase counterpart of the markup name in the including scope.
pub fn generate_accessors(document: &Document) -> String {
    fn collect<'a>(node: &'a Node, groups: &mut BTreeMap<String, BTreeSet<(&'a str, &'a str)>>) {
        if let Some(Expr::Text(key)) = node
            .properties
            .iter()
            .find(|property| property.name == "key")
            .map(|property| &property.value)
        {
            let mut method = format!("{key}_{}", node.name)
                .chars()
                .map(|letter| {
                    if letter.is_ascii_alphanumeric() {
                        letter.to_ascii_lowercase()
                    } else {
                        '_'
                    }
                })
                .collect::<String>();
            if method.starts_with(|letter: char| letter.is_ascii_digit()) {
                method.insert_str(0, "key_");
            }
            groups.entry(method).or_default().insert((key, &node.name));
        }
        for child in &node.children {
            collect(child, groups);
        }
    }
    let mut groups = BTreeMap::new();
    collect(&document.root, &mut groups);
    let mut declarations = String::new();
    let mut implementations = String::new();
    let mut used = groups.keys().cloned().collect::<BTreeSet<_>>();
    for (base, items) in groups {
        for (index, (key, name)) in items.into_iter().enumerate() {
            let mut method = base.clone();
            if index > 0 {
                let mut suffix = index + 1;
                while !used.insert(format!("{base}_{suffix}")) {
                    suffix += 1
                }
                method = format!("{base}_{suffix}");
            }
            let ty = match name {
                "label" => "::syna_declarative::exports::LabelHandle".into(),
                "row" | "column" => "::syna_declarative::exports::Flex".into(),
                "button" | "text-field" | "grid" | "stack" | "absolute" | "wrap" | "fitted-box" => {
                    format!("::syna_declarative::exports::{}", pascal(name))
                }
                _ => pascal(name),
            };
            let signature = format!(
                "fn {method}(&self)->::core::result::Result<::syna_declarative::Handle<{ty}>,::syna_declarative::LookupError>"
            );
            writeln!(declarations, "{signature};").unwrap();
            writeln!(
                implementations,
                "{signature}{{self.typed_export::<{ty}>({key:?},{name:?})}}"
            )
            .unwrap();
        }
    }
    format!(
        "pub trait ScreenExports{{{declarations}}} impl<C> ScreenExports for ::syna_declarative::Screen<C>{{{implementations}}}"
    )
}

fn pascal(name: &str) -> String {
    let mut result = String::new();
    for word in name.split(|letter: char| !letter.is_ascii_alphanumeric()) {
        let mut letters = word.chars();
        if let Some(first) = letters.next() {
            result.push(first.to_ascii_uppercase());
            result.extend(letters);
        }
    }
    result
}

#[test]
fn keyed_accessors_are_typed_and_unique_after_normalization() {
    let source = r#"column {
        button key="save" text="Save"
        markdown-view key="document"
        row key="left" { label key="name" text="A" }
        row key="right" { label key="name" text="B" }
        text-field key="find-box" name="A"
        text-field key="find_box" name="B"
    }"#;
    let generated = generate_accessors(&parse("exports.syna", source).unwrap());
    for name in [
        "save_button",
        "document_markdown_view",
        "name_label",
        "find_box_text_field",
        "find_box_text_field_2",
    ] {
        // One declaration and one implementation per distinct accessor.
        assert_eq!(generated.matches(&format!("fn {name}(")).count(), 2);
    }
    assert!(generated.contains("Handle<MarkdownView>"));
}
