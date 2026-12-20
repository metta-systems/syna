#[test]
fn rejects_missing_reader_exports_before_install() {
    let source = crate::frontend::SOURCE.replace("document :=", "removed :=");
    let document = crate::frontend::parse("changed.slint", &source).unwrap();
    assert!(validate(&document).is_err());
}
