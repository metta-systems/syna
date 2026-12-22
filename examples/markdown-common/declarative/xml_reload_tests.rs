#[test]
fn xml_edit_retains_draft_and_recovers_after_failed_import() {
    let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
    reader.resize(Size {
        width: 800.,
        height: 420.,
    });
    reader.frame();
    let mut dev = development(&reader);
    reader.toggle();
    reader.frame();
    reader.edit(Command::Custom(Edit::Insert("draft".into())));
    reader.frame();
    let entity = reader.view.root();
    let draft = reader.view.source().to_string();
    let selection = reader.view.selection();
    let mut apply = |revision, text: String, expected| {
        let mut snapshot = Snapshot::read(revision, dev.paths());
        snapshot.files[0].1 = Ok(text.into());
        dev.apply_snapshot(&mut reader, snapshot);
        reader.frame();
        let event: HotPatched = reader
            .ui
            .world
            .resolve(reader.root.0, Patches::LATEST)
            .unwrap()
            .value;
        assert_eq!(event.outcome, expected, "{event:?}");
        assert_eq!(reader.view.root(), entity);
        assert_eq!(reader.view.source().to_string(), draft);
        assert_eq!(reader.view.selection(), selection);
        reader
            .ui
            .world
            .resolve(reader.view.caption(reader.theme_button.0), Label::TEXT)
            .unwrap()
            .value
    };
    let source = crate::frontend::SOURCE;
    assert_eq!(
        apply(1, source.replace("Theme", "Palette"), Outcome::Applied),
        "Palette"
    );
    assert_eq!(
        apply(
            2,
            source.replace(r#""theme""#, r#""unknown""#),
            Outcome::Rejected
        ),
        "Palette"
    );
    assert_eq!(apply(3, source.into(), Outcome::Applied), "Theme");
}
