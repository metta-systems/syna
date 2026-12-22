#[test]
fn rejects_missing_reader_exports_before_install() {
    let source = crate::frontend::SOURCE.replace("id: document", "id: removed");
    if let Ok(document) = crate::frontend::parse(crate::frontend::PATH, &source) {
        assert!(validate(&document).is_err());
    }
}

#[test]
fn rejects_unsupported_modules_and_mistyped_reader_expressions() {
    use crate::frontend::{PATH, SOURCE, parse};

    for (original, invalid) in [
        ("import \"controls\"", "import \"unknown\""),
        ("model: root.headings", "model: root.viewportWidth"),
        ("required property var modelData", ""),
        ("root.navigate(modelData.id)", "root.navigate(modelData.title)"),
        ("root.navigate(modelData.id)", "root.navigate()"),
        ("root.viewportWidth >= 740", "root.editing >= 740"),
        ("root.compact ? 14 : 154", "root.compact ? 14 : false"),
        ("active: root.findOpen", "active: root.wordCount"),
        ("root.switchTheme()", "root.switchTheme(1)"),
    ] {
        let changed = SOURCE.replacen(original, invalid, 1);
        let error = parse(PATH, &changed).expect_err(original);
        assert_eq!(error.file, PATH);
        assert!(error.span.line > 1, "{error}");
    }
}
