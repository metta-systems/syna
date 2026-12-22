fn slint_toolbar() -> syna_syntax::Document {
    let mut importer = syna_ui_slint::Importer::default();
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

fn qtdesigner_importer() -> syna_ui_qtdesigner::Importer {
    use syna_ui_qtdesigner::{Binding, Importer};

    let mut importer = Importer::default();
    importer.bind("title", Binding::Text("document.title".into()));
    importer.bind("save", Binding::Enabled("document.dirty".into()));
    importer.bind("save", Binding::Clicked("save".into()));
    importer
}

fn gtk_importer() -> syna_ui_gtkbuilder::Importer {
    use syna_ui_gtkbuilder::{Binding, Importer};

    let mut importer = Importer::default();
    importer.bind("title", Binding::Text("document.title".into()));
    importer.bind("save", Binding::Enabled("document.dirty".into()));
    importer.bind("save", Binding::Clicked("save".into()));
    importer
}

fn qml_importer() -> syna_ui_qml::Importer {
    use syna_ui_qml::{Importer, Kind};

    let mut importer = Importer::default();
    importer.input("documentTitle", Kind::String, "document.title");
    importer.input("documentDirty", Kind::Bool, "document.dirty");
    importer.signal("saveDocument", "save");
    importer
}

fn imported_toolbars() -> [(&'static str, syna_syntax::Document); 5] {
    [
        ("slint", slint_toolbar()),
        (
            "qtdesigner",
            qtdesigner_importer()
                .parse("ui/toolbar.ui", include_str!("ui/toolbar.ui"))
                .unwrap(),
        ),
        (
            "gtk3",
            gtk_importer()
                .parse("ui/toolbar-gtk3.ui", include_str!("ui/toolbar-gtk3.ui"))
                .unwrap(),
        ),
        (
            "gtk4",
            gtk_importer()
                .parse("ui/toolbar-gtk4.ui", include_str!("ui/toolbar-gtk4.ui"))
                .unwrap(),
        ),
        (
            "qml",
            qml_importer()
                .parse("ui/toolbar.qml", include_str!("ui/toolbar.qml"))
                .unwrap(),
        ),
    ]
}
