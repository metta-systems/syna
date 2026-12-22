#[test]
fn rejects_missing_reader_exports_before_install() {
    let source = crate::frontend::SOURCE.replace(r#""document""#, r#""removed""#);
    if let Ok(document) = crate::frontend::parse(crate::frontend::PATH, &source) {
        assert!(validate(&document).is_err());
    }
}
