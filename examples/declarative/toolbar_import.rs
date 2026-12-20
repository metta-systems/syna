fn slint_toolbar() -> syna_syntax::Document {
    let mut importer = syna_slint::Importer::default();
    for (field, kind) in [("title", "string"), ("dirty", "bool")] {
        importer.input(
            &format!("document-{field}"),
            kind,
            syna_syntax::Expr::Reference(format!("document.{field}")),
        );
    }
    importer
        .parse("ui/toolbar.slint", include_str!("ui/toolbar.slint"))
        .unwrap()
}
