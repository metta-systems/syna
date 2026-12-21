#[cfg(feature = "runtime")]
#[test]
fn changed_reader_preserves_editor_and_rejects_bad_replacements() {
    let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
    reader.resize(Size {
        width: 800.,
        height: 440.,
    });
    reader.frame();
    let root = reader.view.root();
    let original = reader
        .ui
        .layout
        .allocated_slot(reader.theme_button.0)
        .unwrap();
    let variant = include_str!("reader.syna")
        .replace("wide ? 224", "wide ? 180")
        .replace("absolute.left=14 ", "absolute.left=24 ")
        .replace("absolute key=\"controls\" {", r#"absolute key="controls" {
            toolbar-button key="extra" size=14 text="Extra" absolute.left=2 absolute.top=2 absolute.width=90 absolute.height=32 {
                on click => toggle()
            }"#);
    let document = syna_declarative::syntax::parse("variant.syna", &variant).unwrap();
    install(&mut reader.view.screen, &mut reader.ui, &document).unwrap();
    reader.frame();
    assert_eq!(reader.side, 180.);
    assert_ne!(
        original,
        reader
            .ui
            .layout
            .allocated_slot(reader.theme_button.0)
            .unwrap()
    );
    let extra = reader.view.control("extra");
    reader.click([10., 10.]);
    reader.frame();
    assert!(reader.view.editing());
    for invalid in [
        variant.replace("key=\"theme\"", "key=\"missing\""),
        variant.replace("size=14", "size=true"),
    ] {
        let document = syna_declarative::syntax::parse("bad.syna", &invalid).unwrap();
        assert!(install(&mut reader.view.screen, &mut reader.ui, &document).is_err());
        assert_eq!(
            reader.view.screen.diagnostic_entity().is_some(),
            cfg!(debug_assertions)
        );
        reader.frame();
        let mut window = syna::a11y::Window::default();
        syna::host::Application::semantics(&reader, &mut window);
        assert_eq!(
            window.nodes.values().any(|node| node
                .value
                .as_deref()
                .is_some_and(|text| text.contains("bad.syna:"))
                && node.actions.is_empty()),
            cfg!(debug_assertions)
        );
        assert_eq!(reader.view.root(), root);
        assert!(reader.view.editing());
    }
    install(&mut reader.view.screen, &mut reader.ui, &bundled()).unwrap();
    assert!(reader.view.screen.diagnostic_entity().is_none());
    assert!(!reader.ui.world.contains(extra.0));
    assert!(
        reader
            .view
            .screen
            .event(&reader.ui, extra.0, "click")
            .is_none()
    );
}
