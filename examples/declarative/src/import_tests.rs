use {
    super::*,
    syna::{edit::Edit, headless::MemoryClipboard},
};

#[test]
fn designer_reports_invalid_forms_and_bindings_at_the_source() {
    let source = include_str!("../ui/toolbar.ui");
    let importer = qtdesigner_importer();
    for (original, replacement, message) in [
        ("QLabel", "QSlider", "unsupported Qt class"),
        ("name=\"title\"", "name=\"notes\"", "duplicate object"),
        ("name=\"save\"", "name=\"renamed\"", "unresolved binding"),
        ("QPushButton", "QLabel", "incompatible binding"),
        ("<height>32", "<height>48", "fixed editor sizes"),
        (
            "<connections/>",
            "<connections><connection/></connections>",
            "unsupported form",
        ),
    ] {
        let changed = source.replacen(original, replacement, 1);
        let error = importer.parse("form.ui", &changed).unwrap_err();
        assert_eq!(error.file, "form.ui");
        assert!(error.message.contains(message), "{error}");
        assert!(changed[error.span.bytes.clone()].starts_with('<'));
        assert_eq!(
            changed[..error.span.bytes.start].lines().count() + usize::from(error.span.column == 1),
            error.span.line
        );
    }
    let malformed = source.replace("Save</string>", "Guardar 🌿</other>");
    let error = importer.parse("form.ui", &malformed).unwrap_err();
    assert!(malformed.is_char_boundary(error.span.bytes.start));
    assert!(error.span.line > 1);
    assert!(
        importer
            .parse(
                "form.ui",
                &format!(
                    "<!DOCTYPE ui [<!ENTITY x 'test'>]>{}",
                    &source[source.find("<ui ").unwrap()..]
                )
            )
            .is_err()
    );
}

#[test]
fn gtk_version_controls_accessibility_and_rejects_unsupported_packing() {
    let gtk3 = include_str!("../ui/toolbar-gtk3.ui");
    let gtk4 = include_str!("../ui/toolbar-gtk4.ui");
    let importer = gtk_importer();
    for source in [
        gtk3.replace("gtk+\" version=\"3.24", "gtk\" version=\"4.0"),
        gtk4.replace("gtk\" version=\"4.0", "gtk+\" version=\"3.24"),
        gtk4.replace("4.0", "3.24"),
        gtk3.replacen("</object></child>", "</object><packing/></child>", 1),
        gtk4.replace("GtkLabel", "GtkImage"),
    ] {
        let error = importer.parse("toolbar.ui", &source).unwrap_err();
        assert!(error.span.line > 1, "{error}");
    }
}

#[test]
fn qml_rejects_script_unresolved_signals_and_invalid_property_types() {
    let source = include_str!("../ui/toolbar.qml");
    for (original, replacement) in [
        ("root.saveDocument()", "{ console.log(1) }"),
        ("root.saveDocument()", "root.unknown()"),
        ("root.documentDirty", "root.documentTitle"),
        ("required property bool", "required property string"),
        ("id: notes", "id: subject"),
        ("import QtQuick.Layouts", ""),
        ("text: root.documentTitle", "text: root.documentTitle + 1"),
        ("spacing: 12", "spacing: NaN"),
    ] {
        let error = qml_importer()
            .parse("form.qml", &source.replace(original, replacement))
            .unwrap_err();
        assert_eq!(error.file, "form.qml");
        assert!(error.span.line > 1, "{error}");
    }
}

#[test]
fn imported_toolbars_keep_keyed_edits_across_reconciliation_and_rejection() {
    for (_, document) in imported_toolbars() {
        let (mut ui, parent, title, dirty) = setup();
        let mut screen = Arc::new(registry(title, dirty))
            .mount(&mut ui, parent, &document)
            .unwrap();
        let mut window = Window::default();
        refresh(&mut ui, &mut screen, &mut window);
        let mut clipboard = MemoryClipboard::default();
        let notes = screen.field(&["notes"]).unwrap();
        assert!(notes.focus(&mut ui));
        notes.command(
            &mut ui,
            Command::Custom(Edit::Insert("draft 🌿".into())),
            &mut clipboard,
        );
        notes.command(&mut ui, Command::SelectAll, &mut clipboard);
        let selected = notes.editor().selection();
        let entity = notes.root();
        let mut reordered = document.clone();
        reordered.root.children.swap(1, 2);
        screen.reconcile(&mut ui, &reordered).unwrap();
        let mut broken = document.clone();
        broken.root.children[0].children[1]
            .properties
            .iter_mut()
            .find(|property| property.name == "on click")
            .unwrap()
            .value = syna_syntax::Expr::Handler("unknown".into());
        assert!(screen.reconcile(&mut ui, &broken).is_err());
        refresh(&mut ui, &mut screen, &mut window);
        let field = screen.field(&["notes"]).unwrap();
        assert_eq!(field.root(), entity);
        assert_eq!(field.editor().text(), "draft 🌿");
        assert_eq!(field.editor().selection(), selected);
        assert!(field.focused(&ui));
        screen.reconcile(&mut ui, &document).unwrap();
        assert_eq!(screen.entity(&["notes"]), Some(entity));
    }
}

#[test]
fn xml_placeholder_mappings_reject_conflicting_structure_and_identity() {
    use {syna_syntax::Expr, syna_ui_gtkbuilder::Binding};

    let source = include_str!("../ui/toolbar-gtk4.ui");
    for extra in [
        Binding::Property("key".into(), Expr::Text("duplicate".into())),
        Binding::When(Expr::Bool(false)),
        Binding::Repeat {
            item: "row".into(),
            collection: Expr::Reference("rows".into()),
            key: Expr::Reference("row.id".into()),
        },
    ] {
        let mut importer = gtk_importer();
        importer.bind("title", Binding::When(Expr::Bool(true)));
        importer.bind("title", extra);
        let error = importer.parse("form.ui", source).unwrap_err();
        assert!(error.message.contains("title"), "{error}");
    }
}
