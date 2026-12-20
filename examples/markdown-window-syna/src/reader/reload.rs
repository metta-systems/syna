use super::*;
use syna::host::{
    Development,
    reload::{Outcome, Policy},
};
use syna_declarative::{
    syntax::{self, Diagnostic, Document, Span},
    template::Model,
};

pub(super) fn development(reader: &Reader) -> Development<Reader> {
    let mut dev = Development::new(reader.root.0, |reader: &mut Reader| &mut reader.ui);
    dev.layout(
        std::env::var_os("SYNA_READER")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| {
                std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/reader.syna")
            }),
        |path, text| {
            let document = syntax::parse(&path.display().to_string(), text)
                .map_err(|error| error.to_string())?;
            markup::validate(&document).map_err(|error| error.to_string())?;
            Ok(document)
        },
        Reader::apply_layout,
    );
    dev.diagnostics(|reader, message| {
        if let Some(message) = message {
            reader.view.screen.report_reload(
                &mut reader.ui,
                &Diagnostic::new(
                    "reload",
                    Span {
                        bytes: 0..0,
                        line: 1,
                        column: 1,
                    },
                    message,
                ),
            );
        }
    });
    resources::register(&mut dev, reader);
    dev
}
impl Reader {
    fn apply_layout(
        &mut self,
        document: &Document,
        accept: bool,
    ) -> Result<(Outcome, String), String> {
        let screen = &mut self.view.screen;
        if let Some(find) = &self.find {
            self.ui.world.insert(find.field, Policy::Protect).unwrap();
        }
        let report = screen
            .reload(&mut self.ui, document, &Model::default(), accept)
            .map_err(|error| error.to_string())?;
        if !report.protected.is_empty() && !accept {
            return Ok((
                Outcome::Protected,
                format!(
                    "Reset {:?}? Press F6 to apply or correct the file.",
                    report.protected
                ),
            ));
        }
        if let Some(find) = &self.find
            && !self.ui.world.contains(find.field)
        {
            self.find = screen
                .export::<syna_text_field::TextField>("find")
                .ok()
                .map(|handle| find::Find {
                    field: handle.entity,
                    pending_focus: true,
                });
        }
        Ok((
            Outcome::Applied,
            format!(
                "{} retained, moved {:?}, reset {:?}",
                report.retained,
                report.moved,
                [report.recreated, report.protected].concat()
            ),
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use syna::{
        host::reload::{HotPatched, Patches, Snapshot},
        style::Style,
    };
    const SOURCE: &str = include_str!("../reader.syna");
    fn reader() -> Reader {
        let mut reader = Reader::with_gender(crate::SAMPLE.into(), "female");
        reader.resize(Size {
            width: 800.,
            height: 420.,
        });
        reader.frame();
        reader
    }
    fn batch(dev: &Development<Reader>, revision: u64, markup: &str, style: &str) -> Snapshot {
        let mut snapshot = Snapshot::read(revision, dev.paths());
        snapshot.files[0].1 = Ok(markup.into());
        snapshot.files[1].1 = Ok(style.into());
        snapshot
    }
    fn latest(reader: &Reader) -> HotPatched {
        reader
            .ui
            .world
            .resolve(reader.root.0, Patches::LATEST)
            .unwrap()
            .value
    }
    #[test]
    fn reparent_during_edit_preserves_draft_and_rejects_mixed_failures() {
        let mut reader = reader();
        let mut dev = development(&reader);
        reader.toggle();
        reader.frame();
        reader.edit(Command::Custom(Edit::Insert("draft".into())));
        reader.frame();
        reader.view.scroll(160.);
        reader.frame();
        let entity = reader.view.root();
        let selection = reader.view.selection();
        let offset = reader.view.offset();
        let draft = reader.view.source().to_string();
        let original_parent = reader.ui.world.parent(entity);
        let source=SOURCE.replace("markdown-view key=\"document\" grid.column=1 source=initial.source","stack key=\"slot\" grid.column=1 {markdown-view key=\"document\" source=initial.source}");
        let change = batch(&dev, 1, &source, "toolbar-button {color: red}");
        let start = std::time::Instant::now();
        dev.apply_snapshot(&mut reader, change);
        eprintln!("UI apply {:?}", start.elapsed());
        reader.frame();
        assert_eq!(
            latest(&reader).outcome,
            Outcome::Applied,
            "{:?}",
            latest(&reader)
        );
        assert_ne!(original_parent, reader.ui.world.parent(entity));
        assert_eq!(reader.view.root(), entity);
        assert_eq!(reader.view.selection(), selection);
        assert_eq!(reader.view.source().to_string(), draft);
        assert_eq!(reader.view.offset(), offset);
        assert!(reader.editor_focused());
        let installed = reader
            .ui
            .world
            .resolve(reader.root.0, Style::SHEET)
            .unwrap()
            .value;
        let catalog = reader.catalogs[0].clone().unwrap();
        for (index, (markup, css)) in [
            (SOURCE, "toolbar-button { nonsense: 42 }"),
            // The output defaults to false at compile time but is true in the live editor.
            (
                &SOURCE.replace("size=15", "size=15 opacity=(document.editing ? 2 : 1)"),
                "",
            ),
            ("broken {", ""),
            (&SOURCE.replace("key=\"document\"", "key=\"lost\""), ""),
            (&SOURCE.replace("size=15", "size=true"), ""),
        ]
        .into_iter()
        .enumerate()
        {
            dev.apply_snapshot(&mut reader, batch(&dev, index as u64 + 2, markup, css));
            reader.frame();
            assert_eq!(latest(&reader).outcome, Outcome::Rejected);
            assert!(reader.view.screen.diagnostic_entity().is_some());
            assert_eq!(
                reader
                    .ui
                    .world
                    .resolve(reader.root.0, Style::SHEET)
                    .unwrap()
                    .value,
                installed
            );
            assert!(Arc::ptr_eq(&catalog, reader.catalogs[0].as_ref().unwrap()));
            assert_eq!(reader.view.source().to_string(), draft);
        }
        dev.apply_snapshot(&mut reader, batch(&dev, 8, SOURCE, ""));
        reader.frame();
        assert!(reader.view.screen.diagnostic_entity().is_none());
        assert_eq!(reader.view.root(), entity);
        reader.edit(Command::Undo);
        assert_eq!(reader.view.source().to_string(), crate::SAMPLE);
    }
    #[test]
    fn protect_find_until_accepted() {
        let mut reader = reader();
        let mut dev = development(&reader);
        reader.key(
            &syna::host::Key::Character("f".into()),
            None,
            syna::host::Modifiers {
                control: true,
                ..Default::default()
            },
            false,
        );
        reader.frame();
        let old = reader.find.as_ref().unwrap().field;
        let replacement = SOURCE.replace("key=\"find\"", "key=\"find\" multiline=true");
        dev.apply_snapshot(&mut reader, batch(&dev, 1, &replacement, ""));
        assert_eq!(latest(&reader).outcome, Outcome::Protected);
        assert!(reader.ui.world.contains(old));
        dev.accept(&mut reader);
        reader.frame();
        assert_eq!(latest(&reader).outcome, Outcome::Applied);
        assert!(!reader.ui.world.contains(old));
        assert!(reader.find_focused());
    }
    #[test]
    fn catalog_failure_recovery_and_stale_delivery() {
        let mut reader = reader();
        let mut dev = development(&reader);
        let initial = reader.catalogs[0].clone().unwrap();
        let mut snapshot = Snapshot::read(1, dev.paths());
        snapshot.files[2].1 = Ok("bad Fluent = {".into());
        snapshot.revision = 1;
        dev.apply_snapshot(&mut reader, snapshot.clone());
        assert_eq!(latest(&reader).outcome, Outcome::Rejected);
        assert!(Arc::ptr_eq(&initial, reader.catalogs[0].as_ref().unwrap()));
        let id = markdown_common::KEYS
            .iter()
            .find(|(source, _, _)| *source == "Theme")
            .unwrap()
            .2;
        snapshot.files[2].1 = Ok(format!("{id} = Live palette").into());
        snapshot.revision = 3;
        dev.apply_snapshot(&mut reader, snapshot.clone());
        reader.frame();
        let caption = reader.view.caption(reader.theme_button.0);
        let text = reader.ui.world.resolve(caption, Label::TEXT).unwrap().value;
        assert!(text.contains("Live palette"), "{text}");
        dev.apply_snapshot(&mut reader, batch(&dev, 2, "broken {", ""));
        assert_eq!(latest(&reader).revision, 3);
        assert!(reader.view.screen.diagnostic_entity().is_none());
    }

    #[cfg(feature = "inspect")]
    #[test]
    fn remove_cycles_release_bindings_routes_and_motion() {
        let mut reader = reader();
        let mut dev = development(&reader);
        let extra=SOURCE.replace(r#"absolute key="controls" {"#,r#"absolute key="controls" {
            toolbar-button key="extra" size=14 text=tr("Theme") opacity=0.5 animate.opacity=150 absolute.width=90 absolute.height=32 {
                on click => toggle()
            }"#);
        let mut baseline = None;
        for index in 0..10 {
            dev.apply_snapshot(&mut reader, batch(&dev, index * 2 + 1, &extra, ""));
            reader.frame();
            let button = reader.view.control("extra").0;
            assert!(
                reader
                    .view
                    .screen
                    .event(&reader.ui, button, "click")
                    .is_some()
            );
            dev.apply_snapshot(&mut reader, batch(&dev, index * 2 + 2, SOURCE, ""));
            reader.frame();
            assert!(!reader.ui.world.contains(button));
            assert!(
                reader
                    .view
                    .screen
                    .event(&reader.ui, button, "click")
                    .is_none()
            );
            assert_eq!(reader.extractor.scene().motions().count(), 0);
            let counts = (
                reader.ui.world.binding_nodes().count(),
                reader.ui.world.traversal().preorder().len(),
            );
            assert_eq!(*baseline.get_or_insert(counts), counts);
        }
    }
    #[test]
    fn restored_screen_matches_fresh_pixels() {
        let fresh = reader();
        let mut changed = reader();
        let mut dev = development(&changed);
        dev.apply_snapshot(
            &mut changed,
            batch(
                &dev,
                1,
                &SOURCE.replace("wide ? 224", "wide ? 192"),
                "toolbar-button {color: red}",
            ),
        );
        changed.frame();
        assert_eq!(changed.side, 192.);
        dev.apply_snapshot(&mut changed, batch(&dev, 2, SOURCE, ""));
        changed.frame();
        let image = |reader: &Reader| {
            syna::render::cpu_frame_scaled(reader.extractor.scene(), 800, 420, 1.)
        };
        assert!(image(&changed).data_as_u8_slice() == image(&fresh).data_as_u8_slice());
    }
}
