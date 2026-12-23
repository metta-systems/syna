#[cfg(feature = "runtime")]
use syna_declarative::syntax;
use {
    super::*,
    syna::{a11y::Window, edit::Lines, extract::Extractor, l10n::Catalog},
    syna_text_field::TextField,
};

#[cfg(feature = "runtime")]
fn parse(source: &str) -> Document {
    syntax::parse("ui/toolbar.syna", source).unwrap()
}

#[cfg(all(feature = "generated", feature = "runtime"))]
#[test]
fn rust_and_runtime_have_identical_descriptions() {
    assert_eq!(generated(), parse(include_str!("../ui/toolbar.syna")));
}

type Snapshot = (Vec<Rect>, Window, Vec<u8>, Vec<Command<()>>);

fn toolbar(document: Option<&Document>) -> Vec<Snapshot> {
    let (mut ui, parent, title, dirty) = setup();
    let registry = registry(title, dirty);
    let mut fields = Vec::new();
    let mut screen = None;
    let (button, entities) = if let Some(source) = document {
        let mounted = std::sync::Arc::new(registry)
            .mount(&mut ui, parent, source)
            .unwrap();
        let button = mounted.entity(&["toolbar", "save"]).unwrap();
        let entities = vec![
            mounted.entity(&[]).unwrap(),
            mounted.entity(&["toolbar"]).unwrap(),
            mounted.entity(&["toolbar", "title"]).unwrap(),
            button,
            mounted.entity(&["subject"]).unwrap(),
            mounted.entity(&["notes"]).unwrap(),
        ];
        screen = Some(mounted);
        (button, entities)
    } else {
        let column = parent.child(
            &mut ui,
            Flex {
                gap: 6.,
                ..Default::default()
            },
        );
        let row = column.row(&mut ui, 12.);
        let label = row.label(&mut ui, "");
        ui.world
            .bind(label.0, Label::TEXT, move |context| context.read(title))
            .unwrap();
        let button = row
            .localized_button(&mut ui, tr!("Save"; context="document action"))
            .0;
        ui.world
            .bind(button, ButtonStyle::ENABLED, move |context| {
                context.read(dirty)
            })
            .unwrap();
        let mut entities = vec![column.0, row.0, label.0, button];
        for (name, lines, height) in [
            (tr!("Subject"), Lines::Single, 32.),
            (tr!("Notes"), Lines::Multiple, 96.),
        ] {
            let size = Size {
                width: 320.,
                height,
            };
            let field = TextField::mount(&mut ui, column, name, "", lines, size).unwrap();
            ui.world
                .set(
                    field.root(),
                    Attached::<FlexItem>::VALUE,
                    FlexItem {
                        min: size,
                        max: size,
                        ..Default::default()
                    },
                )
                .unwrap();
            entities.push(field.root());
            fields.push((field, size));
        }
        (button, entities)
    };
    let catalog = Catalog::new(
        "es",
        include_str!("../locales/es.ftl"),
        include!("../locales/keys.rs"),
    )
    .unwrap();
    ui.world
        .set(parent.0, Localization::CATALOG, Some(Arc::new(catalog)))
        .unwrap();
    let mut extractor = Extractor::default();
    let mut frames = vec![];
    let mut commands = vec![];
    for (index, enabled) in [false, true, true, false].into_iter().enumerate() {
        let now = Duration::from_millis(index as u64 * 25);
        ui.world.set_signal(dirty, enabled).unwrap();
        if index == 1 {
            ui.world.set_signal(title, "Draft".into()).unwrap();
        }
        let mut frame = Frame::new(now, true);
        if let Some(screen) = &mut screen {
            screen.update(&mut ui, &mut frame).unwrap();
        }
        for (field, size) in &mut fields {
            field.update(&mut ui, *size);
        }
        let stats = ui.update_frame(bounds(), frame).unwrap();
        extractor.extract(&ui.world, &ui.layout, &stats).unwrap();
        let mut window = Window::default();
        let providers = match &screen {
            Some(screen) => screen.providers(&ui),
            None => fields
                .iter()
                .filter_map(|(field, _)| field.accessibility(&ui))
                .collect(),
        };
        ui.accessibility(&mut window, "Toolbar", providers);
        assert_eq!(ui.semantics(button).unwrap().enabled, enabled);
        assert_eq!(ui.semantics(button).unwrap().name, "Guardar");
        if index == 1 {
            assert!(commands.is_empty());
        }
        if index != 1 {
            let id = window.id(button, syna::a11y::ROOT).unwrap();
            let activated = window
                .request(&ui.world, id, syna::a11y::Action::Click, None)
                .and_then(|request| ui.accessible_action(&request));
            if let Some(action) = activated {
                if let Some(screen) = &screen {
                    commands.push(*screen.command(&ui, action).unwrap());
                } else if action == Action::Activate(Button(button)) {
                    commands.push(Command::Save);
                }
            }
        }
        assert_eq!(commands.len(), usize::from(index >= 2));
        let geometry = entities
            .iter()
            .map(|entity| ui.layout.geometry(*entity).unwrap().0)
            .collect();
        let image = syna::render::cpu_frame(extractor.scene(), 320, 240);
        frames.push((
            geometry,
            window,
            image.data_as_u8_slice().to_vec(),
            commands.clone(),
        ));
    }
    frames
}

#[test]
fn parity_with_imperative_toolbar() {
    #[cfg(feature = "generated")]
    let document = generated();
    #[cfg(not(feature = "generated"))]
    let document = parse(include_str!("../ui/toolbar.syna"));
    compare_toolbar(document);
}

include!("../toolbar_import.rs");

#[test]
fn imported_toolbars_match_imperative_toolbar() {
    for (name, document) in imported_toolbars() {
        eprintln!("checking {name}");
        #[cfg(feature = "generated")]
        {
            let generated: Document = match name {
                "slint" => include!(concat!(env!("OUT_DIR"), "/slint.rs")),
                "qtdesigner" => include!(concat!(env!("OUT_DIR"), "/qtdesigner.rs")),
                "gtk3" => include!(concat!(env!("OUT_DIR"), "/gtk3.rs")),
                "gtk4" => include!(concat!(env!("OUT_DIR"), "/gtk4.rs")),
                "qml" => include!(concat!(env!("OUT_DIR"), "/qml.rs")),
                _ => unreachable!(),
            };
            assert_eq!(generated, document);
        }
        compare_toolbar(document);
    }
}

fn compare_toolbar(document: Document) {
    let reference = toolbar(None);
    for (index, ((layout, tree, pixels, commands), (expected, nodes, image, actions))) in
        toolbar(Some(&document))
            .into_iter()
            .zip(reference)
            .enumerate()
    {
        assert_eq!(layout, expected);
        assert_eq!(tree.nodes, nodes.nodes);
        assert_eq!(tree.focus(), nodes.focus());
        assert_eq!(commands, actions);
        assert!(pixels == image, "pixel mismatch on frame {index}");
    }
}

fn refresh(ui: &mut Ui, screen: &mut syna_declarative::Screen<Command<()>>, window: &mut Window) {
    let mut frame = Frame::new(Duration::ZERO, true);
    screen.update(ui, &mut frame).unwrap();
    ui.update_frame(bounds(), frame).unwrap();
    ui.accessibility(window, "Toolbar", screen.providers(ui));
}

fn check_avatar(document: &Document) {
    let (mut ui, parent, title, dirty) = setup();
    let registry = registry(title, dirty);
    let mut screen = std::sync::Arc::new(registry)
        .mount(&mut ui, parent, document)
        .unwrap();
    let mut window = Window::default();
    let avatar = screen.entity(&["user"]).unwrap();
    let label = ui.world.children(avatar).next().unwrap();
    for (name, initial) in [("Mira", "M"), ("👩‍💻 Ada", "👩‍💻")] {
        ui.world.set_signal(title, name.into()).unwrap();
        refresh(&mut ui, &mut screen, &mut window);
        assert_eq!(ui.semantics(label).unwrap().name, initial);
        assert_eq!(ui.layout.geometry(avatar).unwrap().0.x, 160.);
    }
    screen.unmount(&mut ui);
    assert!(!ui.world.contains(label));
}

#[cfg(feature = "runtime")]
#[test]
fn runtime_avatar_in_grid() {
    check_avatar(&syntax::parse("ui/avatar.syna", include_str!("../ui/avatar.syna")).unwrap());
}

#[cfg(feature = "generated")]
#[test]
fn generated_avatar_in_grid() {
    let document: Document = include!(concat!(env!("OUT_DIR"), "/avatar.rs"));
    #[cfg(feature = "runtime")]
    assert_eq!(
        document,
        syntax::parse("ui/avatar.syna", include_str!("../ui/avatar.syna")).unwrap()
    );
    check_avatar(&document);
}

#[cfg(feature = "runtime")]
mod runtime {
    use {
        super::*,
        syna::{edit::Edit, headless::MemoryClipboard},
    };

    #[test]
    fn keyed_fields_keep_draft_focus_and_undo_across_insert_move_and_remove() {
        let (mut ui, parent, title, dirty) = setup();
        let registry = registry(title, dirty);
        let mut screen = std::sync::Arc::new(registry)
            .mount(&mut ui, parent, &parse(include_str!("../ui/toolbar.syna")))
            .unwrap();
        let mut window = Window::default();
        let mut clipboard = MemoryClipboard::default();
        refresh(&mut ui, &mut screen, &mut window);
        let button = screen.entity(&["toolbar", "save"]).unwrap();
        let subject = screen.entity(&["subject"]).unwrap();
        let notes = screen.field(&["notes"]).unwrap();
        assert!(notes.focus(&mut ui));
        notes.command(
            &mut ui,
            Command::Custom(Edit::Insert("draft 🌿".into())),
            &mut clipboard,
        );
        notes.command(&mut ui, Command::SelectAll, &mut clipboard);
        let selected = notes.editor().selection();
        let root = notes.root();
        refresh(&mut ui, &mut screen, &mut window);
        let focus = window.focus();
        let before = ui.layout.geometry(root).unwrap().0;
        for source in [
            r#"column {
        text-field key="notes" name="Notes" multiline=true
        text-field key="extra" name="Extra"
        text-field key="subject" name="Subject"
    }"#,
            r#"column {
        text-field key="subject" name="Subject"
        text-field key="notes" name="Revised" multiline=true
    }"#,
        ] {
            screen.reconcile(&mut ui, &parse(source)).unwrap();
            refresh(&mut ui, &mut screen, &mut window);
            assert_eq!(screen.entity(&["subject"]), Some(subject));
            let field = screen.field(&["notes"]).unwrap();
            assert_eq!(field.root(), root);
            assert_eq!(field.editor().text(), "draft 🌿");
            assert_eq!(field.editor().selection(), selected);
            assert!(field.focused(&ui));
            assert_eq!(window.focus(), focus);
            assert_ne!(before.y, ui.layout.geometry(root).unwrap().0.y);
            assert!(
                screen
                    .command(&ui, Action::Activate(Button(button)))
                    .is_none()
            );
        }
        assert_eq!(window.nodes[&focus].label.as_deref(), Some("Revised"));
        let field = screen.field(&["notes"]).unwrap();
        field.command(&mut ui, Command::Undo, &mut clipboard);
        assert_eq!(field.editor().text(), "");
        screen
            .reconcile(
                &mut ui,
                &parse(r#"column {label key="notes" text="new type"}"#),
            )
            .unwrap();
        refresh(&mut ui, &mut screen, &mut window);
        assert!(!ui.world.contains(root));
        assert_ne!(window.focus(), focus);
        assert_eq!(
            ui.world
                .binding_nodes()
                .filter(|(node, _, _)| matches!(node, syna::reactive::Node::External(_)))
                .count(),
            0
        );
        screen.unmount(&mut ui);
        assert_eq!(ui.world.children(parent.0).count(), 0);
    }

    #[test]
    fn rejected_changes_keep_the_committed_tree() {
        let (mut ui, parent, title, dirty) = setup();
        let registry = registry(title, dirty);
        let mut screen = std::sync::Arc::new(registry)
            .mount(&mut ui, parent, &parse(include_str!("../ui/toolbar.syna")))
            .unwrap();
        let mut window = Window::default();
        refresh(&mut ui, &mut screen, &mut window);
        let root = screen.entity(&[]).unwrap();
        let nodes = window.nodes.clone();
        let existing = ui.world.children(root).collect::<Vec<_>>();
        for (source, token) in [
            ("column {\n label text=\"é\" bogus=true\n}", "bogus"),
            (
                "button text=\"Save\" enabled=document.title",
                "document.title",
            ),
            ("button text=\"Save\" {on click => delete()}", "delete"),
            ("label text=unknown.title", "unknown.title"),
            (
                "column {label key=\"x\" text=\"a\"; label key=\"x\" text=\"b\"}",
                "\"x\"",
            ),
            ("column {label text=\"one\"; label text=\"two\"}", "label"),
            ("text-field name=\"Title\"", "text-field"),
            ("avatar key=\"user\" name=true", "true"),
            ("grid rows=1 columns=2 {label grid.row=1 text=\"a\"}", "1"),
        ] {
            let error = screen.reconcile(&mut ui, &parse(source)).unwrap_err();
            assert_eq!(&source[error.span.bytes.clone()], token);
            if token == "bogus" {
                assert_eq!((error.span.line, error.span.column), (2, 17));
            }
            assert_eq!(screen.entity(&[]), Some(root));
            assert_eq!(ui.world.children(root).collect::<Vec<_>>(), existing);
            refresh(&mut ui, &mut screen, &mut window);
            assert_eq!(window.nodes, nodes);
        }
        assert!(syntax::parse("test.syna", "button text=\"Save\" enabled=save()").is_err());
    }

    #[test]
    fn sibling_keys_are_local_and_removed_bindings_stop_updating() {
        let (mut ui, parent, title, dirty) = setup();
        let registry = registry(title, dirty);
        let mut screen = std::sync::Arc::new(registry)
            .mount(
                &mut ui,
                parent,
                &parse(
                    r#"column {
            row key="a" { label key="name" text=document.title }
            row key="b" { label key="name" text="fixed" }
        }"#,
                ),
            )
            .unwrap();
        let mut window = Window::default();
        refresh(&mut ui, &mut screen, &mut window);
        let first = screen.entity(&["a", "name"]).unwrap();
        let second = screen.entity(&["b", "name"]).unwrap();
        assert_ne!(first, second);
        let edited = parse(
            r#"column {
            row key="b" { label key="name" text=document.title }
            row key="a" { label key="name" text="literal" }
        }"#,
        );
        screen.reconcile(&mut ui, &edited).unwrap();
        ui.world.set_signal(title, "changed".into()).unwrap();
        refresh(&mut ui, &mut screen, &mut window);
        assert_eq!(screen.entity(&["a", "name"]), Some(first));
        assert_eq!(screen.entity(&["b", "name"]), Some(second));
        assert_eq!(ui.semantics(first).unwrap().name, "literal");
        assert_eq!(ui.semantics(second).unwrap().name, "changed");
        assert!(ui.layout.geometry(second).unwrap().0.y < ui.layout.geometry(first).unwrap().0.y);
        let error = screen
            .reconcile(&mut ui, &parse("label txet=true"))
            .unwrap_err();
        assert_eq!(error.span.bytes, 6..10);
    }

    #[test]
    fn motion_reuses_scene_tracks_and_honors_reduced_motion() {
        let (mut ui, parent, title, dirty) = setup();
        let mut registry = registry(title, dirty);
        let alpha = ui.world.signal(1f32);
        registry.input("alpha", Binding::Number(alpha));
        let source = parse(r#"label text="Title" opacity=alpha animate.opacity=250"#);
        let mut screen = std::sync::Arc::new(registry)
            .mount(&mut ui, parent, &source)
            .unwrap();
        let mut extractor = Extractor::default();
        for (millis, value, reduced, active) in [
            (0, 1., false, false),
            (20, 0.25, false, true),
            (35, 0.25, true, false),
        ] {
            let now = Duration::from_millis(millis);
            ui.world.set_signal(alpha, value).unwrap();
            let mut frame = Frame::new(now, reduced);
            screen.update(&mut ui, &mut frame).unwrap();
            let stats = ui.update_frame(bounds(), frame).unwrap();
            extractor
                .extract_at(&ui.world, &ui.layout, &stats, now, reduced)
                .unwrap();
            assert_eq!(extractor.scene().motions().next().is_some(), active);
        }
    }
}

mod composition {
    #[cfg(feature = "generated")]
    use crate::composition::Panel;
    #[cfg(feature = "runtime")]
    use syna_declarative::{Type, template::Model};
    use {
        super::*,
        crate::composition::{heading, install},
        syna_declarative::syntax::Expr,
    };

    #[cfg(feature = "generated")]
    mod generated {
        use super::{Avatar, Panel};

        include!(concat!(env!("OUT_DIR"), "/composition_exports.rs"));
    }

    fn check(document: &Document) {
        let (mut ui, parent, title, dirty) = setup();
        let mut registry = registry(title, dirty);
        let mut model = install(&mut registry, 800.);
        let mut screen = std::sync::Arc::new(registry)
            .mount_with(&mut ui, parent, document, &model)
            .unwrap();
        let mut window = Window::default();
        refresh(&mut ui, &mut screen, &mut window);
        let avatar = screen.export::<Avatar>("user").unwrap().entity;
        let save = screen.export::<Button>("save").unwrap().entity;
        #[cfg(feature = "generated")]
        {
            assert!(generated::ScreenExports::body_column(&screen).is_ok());
            assert!(generated::ScreenExports::controls_absolute(&screen).is_ok());
            assert!(generated::ScreenExports::count_label(&screen).is_ok());
            assert_eq!(
                generated::ScreenExports::user_avatar(&screen)
                    .unwrap()
                    .entity,
                avatar
            );
            assert_eq!(
                generated::ScreenExports::save_button(&screen)
                    .unwrap()
                    .entity,
                save
            );
            assert_eq!(
                generated::ScreenExports::profile_panel(&screen)
                    .unwrap()
                    .entity,
                screen.export::<Panel>("profile").unwrap().entity
            );
        }
        let count = screen.export::<LabelHandle>("count").unwrap().entity;
        assert!(ui.semantics(count).unwrap().name.contains("words"));
        let target = screen
            .export::<Button>(&u64::MAX.to_string())
            .unwrap()
            .entity;
        assert_eq!(
            screen.event(&ui, target, "click").unwrap().1,
            &[Expr::Id(u64::MAX)]
        );
        assert_eq!(
            ui.world
                .resolve(save, Attached::<AbsolutePlacement>::VALUE)
                .unwrap()
                .value
                .left,
            Some(14.)
        );
        let rows = model.collections.get_mut("outline.rows").unwrap();
        rows.reverse();
        screen.reconcile_with(&mut ui, document, &model).unwrap();
        assert_eq!(
            screen
                .export::<Button>(&u64::MAX.to_string())
                .unwrap()
                .entity,
            target
        );
        model
            .collections
            .get_mut("outline.rows")
            .unwrap()
            .push(heading(2));
        assert!(screen.reconcile_with(&mut ui, document, &model).is_err());
        assert_eq!(
            screen.event(&ui, target, "click").unwrap().1,
            &[Expr::Id(u64::MAX)]
        );
        model.collections.get_mut("outline.rows").unwrap().clear();
        model
            .values
            .insert("viewport.width".into(), Expr::Number(520.));
        screen.reconcile_with(&mut ui, document, &model).unwrap();
        refresh(&mut ui, &mut screen, &mut window);
        assert!(screen.event(&ui, target, "click").is_none());
        assert_eq!(
            ui.world
                .resolve(save, Attached::<AbsolutePlacement>::VALUE)
                .unwrap()
                .value
                .left,
            Some(100.)
        );
        assert_eq!(screen.export::<Avatar>("user").unwrap().entity, avatar);
        screen.unmount(&mut ui);
        assert!(!ui.world.contains(avatar));
    }

    #[cfg(feature = "generated")]
    #[test]
    fn generated_registered_layout_and_template() {
        let document: Document = include!(concat!(env!("OUT_DIR"), "/composition.rs"));
        #[cfg(feature = "runtime")]
        assert_eq!(
            document,
            syntax::parse(
                "ui/composition.syna",
                include_str!("../ui/composition.syna")
            )
            .unwrap()
        );
        check(&document);
    }

    #[cfg(feature = "runtime")]
    #[test]
    fn runtime_registered_layout_and_template() {
        check(
            &syntax::parse(
                "ui/composition.syna",
                include_str!("../ui/composition.syna"),
            )
            .unwrap(),
        );
    }

    #[cfg(feature = "runtime")]
    #[test]
    fn rejects_missing_slots_inactive_properties_and_invalid_empty_loops() {
        let (mut ui, parent, title, dirty) = setup();
        let mut registry = registry(title, dirty);
        registry.layout::<crate::composition::Panel>();
        registry.collection("items", &[("id", Type::Id)]);
        let mut model = Model::default();
        model.collections.insert("items".into(), Vec::new());
        let registry = std::sync::Arc::new(registry);
        for source in [
            "panel",
            r#"column {if false {label key="x" text="one"; label key="x" text="two"}}"#,
            "panel {label slot=\"portrait\" text=\"wrong\"}",
            "column {if false {label text=missing}}",
            "column {if false {button text=\"x\" grid.column=0}}",
            "column {for item in items key=item.id {label text=item.missing}}",
            r#"grid columns=2 rows=2 {label grid.row=1 grid.row_span=2 text="x"}"#,
            r#"grid columns=2 rows=1 {label grid.column_span=0 text="x"}"#,
            "grid columns=[1fr] rows=1 {label grid.column=1 text=\"x\"}",
        ] {
            assert!(
                registry
                    .mount_with(&mut ui, parent, &parse(source), &model)
                    .is_err(),
                "{source}"
            );
            assert_eq!(ui.world.children(parent.0).count(), 0);
        }
    }
}

#[cfg(feature = "runtime")]
#[test]
fn rejects_bad_replacements_without_disturbing_editor_or_commands() {
    use {
        syna::{edit::Edit, headless::MemoryClipboard},
        syna_declarative::template::Model,
    };
    for development in [false, true] {
        let (mut ui, parent, title, dirty) = setup();
        ui.world.set_signal(dirty, true).unwrap();
        let diagnostics = ui.column();
        let registry = registry(title, dirty);
        let mut screen = if development {
            std::sync::Arc::new(registry).development(parent, diagnostics)
        } else {
            std::sync::Arc::new(registry).screen(parent)
        };
        let model = Model::default();
        let mut window = Window::default();
        let error = screen
            .load(&mut ui, "edit.syna", "column {", &model)
            .unwrap_err();
        assert_eq!(error.file, "edit.syna");
        assert!(screen.entity(&[]).is_none());
        assert_eq!(screen.diagnostic_entity().is_some(), development);
        refresh(&mut ui, &mut screen, &mut window);
        if development {
            let notice = screen.diagnostic_entity().unwrap();
            assert!(screen.event(&ui, notice, "click").is_none());
            assert!(window.nodes.values().any(|node| {
                node.value
                    .as_deref()
                    .is_some_and(|text| text.contains("edit.syna:1:"))
                    && node.actions.is_empty()
            }));
        }
        let source = include_str!("../ui/toolbar.syna");
        screen.load(&mut ui, "edit.syna", source, &model).unwrap();
        assert!(screen.diagnostic_entity().is_none());
        refresh(&mut ui, &mut screen, &mut window);
        let save = screen.export::<Button>("save").unwrap().entity;
        let field = screen.field(&["notes"]).unwrap();
        assert!(field.focus(&mut ui));
        let draft = "draft 🌿\n".repeat(18);
        let mut clipboard = MemoryClipboard::default();
        field.command(
            &mut ui,
            Command::Custom(Edit::Insert(draft.clone())),
            &mut clipboard,
        );
        field.command(&mut ui, Command::SelectAll, &mut clipboard);
        refresh(&mut ui, &mut screen, &mut window);
        screen.field(&["notes"]).unwrap().scroll(48.);
        refresh(&mut ui, &mut screen, &mut window);
        let field = screen.field(&["notes"]).unwrap();
        let before = (
            field.root(),
            field.editor().selection(),
            field.scroll_offset(),
        );
        assert!(before.2[1] > 0.);
        for invalid in [
            "column {label text=missing}",
            "column {",
            "button text=\"x\" {on click => unknown()}",
        ] {
            let error = screen
                .load(&mut ui, "edit.syna", invalid, &model)
                .unwrap_err();
            assert!(!error.repair.suggestion.is_empty());
            assert_eq!(screen.diagnostic_entity().is_some(), development);
            assert_eq!(
                ui.world.children(diagnostics.0).count(),
                usize::from(development)
            );
            refresh(&mut ui, &mut screen, &mut window);
            let field = screen.field(&["notes"]).unwrap();
            assert_eq!(
                (
                    field.root(),
                    field.editor().selection(),
                    field.scroll_offset()
                ),
                before
            );
            assert_eq!(field.editor().text(), draft);
            assert!(field.focused(&ui));
            assert_eq!(
                screen.command(&ui, Action::Activate(Button(save))),
                Some(&Command::Save)
            );
        }
        screen.load(&mut ui, "edit.syna", source, &model).unwrap();
        assert!(screen.diagnostic_entity().is_none());
        assert_eq!(ui.world.children(diagnostics.0).count(), 0);
        screen.unmount(&mut ui);
        assert_eq!(ui.world.children(parent.0).count(), 0);
    }
}

#[cfg(feature = "runtime")]
#[test]
fn exports_survive_moves_and_disambiguate_repeated_local_names() {
    use syna_declarative::LookupError;
    let (mut ui, parent, title, dirty) = setup();
    let registry = registry(title, dirty);
    let mut screen = std::sync::Arc::new(registry)
        .mount(&mut ui, parent, &parse(include_str!("../ui/toolbar.syna")))
        .unwrap();
    screen
        .reconcile(
            &mut ui,
            &parse(
                r#"column {
        row key="a" {label key="name" text="Alice"}
        row key="b" {label key="name" text="Bob"}
        column {button key="save" text="Save"};label key="save" text="Label"
    }"#,
            ),
        )
        .unwrap();
    let save = screen.export::<Button>("save").unwrap().entity;
    #[cfg(feature = "generated")]
    assert_eq!(screen.save_button().unwrap().entity, save);
    assert_ne!(screen.export::<LabelHandle>("save").unwrap().entity, save);
    assert!(matches!(
        screen.typed_export::<Button>("save", "label"),
        Err(LookupError::WrongType)
    ));
    assert!(matches!(
        screen.export::<LabelHandle>("name"),
        Err(LookupError::Ambiguous)
    ));
    for key in ["a", "b"] {
        let row = screen.entity(&[key]).unwrap();
        assert_eq!(
            screen
                .export_under::<LabelHandle>(row, "name")
                .unwrap()
                .entity,
            screen.entity(&[key, "name"]).unwrap()
        );
    }
}

#[cfg(feature = "runtime")]
#[test]
fn responsive_placement_recovers_after_zero_width() {
    let (mut ui, parent, title, dirty) = setup();
    let mut registry = registry(title, dirty);
    let width = ui.world.signal(0.);
    registry.input("viewport.width", Binding::Number(width));
    let document = parse(
        r#"absolute {
        let compact = viewport.width < 560
        button key="theme" text="Theme" absolute.left=(compact ? 100 : 14)
    }"#,
    );
    let mut screen = std::sync::Arc::new(registry)
        .mount(&mut ui, parent, &document)
        .unwrap();
    let theme = screen.entity(&["theme"]).unwrap();
    for (size, expected) in [
        (0., 100.),
        (800., 14.),
        (560., 14.),
        (520., 100.),
        (560., 14.),
    ] {
        ui.world.set_signal(width, size).unwrap();
        screen
            .update(&mut ui, &mut Frame::new(Duration::ZERO, true))
            .unwrap();
        let placement = ui
            .world
            .resolve(theme, Attached::<AbsolutePlacement>::VALUE)
            .unwrap()
            .value;
        assert_eq!(placement.left, Some(expected), "width {size}");
    }
}

mod responsive;
mod services;

#[cfg(feature = "runtime")]
#[test]
fn one_scope_styles_existing_and_late_buttons_and_preserves_a_bad_edit() {
    use syna::style::{Easing, State, Style};
    let (mut ui, parent, title, dirty) = setup();
    let registry = Arc::new(registry(title, dirty));
    let source = r##"column {
        style target="button" background="#102030" font-size=18 {
            animate background { duration = 180ms; easing = "linear" }
        }
        style class="quiet" transition="none" color="#ff0000"
        button key="save" text="Save"
        if document.dirty {button key="late" class="quiet" text="Discard"}
    }"##;
    let mut screen = registry.mount(&mut ui, parent, &parse(source)).unwrap();
    let update = |ui: &mut Ui, screen: &mut syna_declarative::Screen<Command<()>>| {
        screen
            .update_frame(ui, bounds(), Frame::new(Duration::ZERO, true))
            .unwrap()
    };
    update(&mut ui, &mut screen);
    let save = screen.export::<Button>("save").unwrap().entity;
    let style = Style::resolve(&ui.world, save, "button", State::default());
    let timing = style.animate_background.unwrap();
    assert_eq!(timing.duration, Duration::from_millis(180));
    assert_eq!(timing.easing, Easing::Linear);
    ui.world.set_signal(dirty, true).unwrap();
    update(&mut ui, &mut screen);
    let late = screen.export::<Button>("late").unwrap().entity;
    let label = Button(late).label(&ui).unwrap().0;
    assert_eq!(ui.world.resolve(label, TextStyle::SIZE).unwrap().value, 18.);
    assert_eq!(
        ui.world.resolve(label, TextStyle::COLOR).unwrap().value,
        0xff0000ff
    );
    assert_eq!(
        Style::resolve(&ui.world, late, "button", State::default())
            .animate_background
            .unwrap()
            .duration,
        Duration::ZERO
    );
    let face = ui.world.children(late).next().unwrap();
    assert_eq!(
        ui.world
            .resolve(face, PaintStyle::BACKGROUND)
            .unwrap()
            .value
            .color,
        0x102030ff
    );
    assert!(
        screen
            .reconcile(&mut ui, &parse(&source.replace("180ms", "90000ms")))
            .is_err()
    );
    assert_eq!(screen.export::<Button>("save").unwrap().entity, save);
    assert_eq!(
        Style::resolve(&ui.world, save, "button", State::default()),
        style
    );
    screen
        .reconcile(
            &mut ui,
            &parse(r#"column { button key="save" text="Save" }"#),
        )
        .unwrap();
    update(&mut ui, &mut screen);
    assert_eq!(
        Style::resolve(&ui.world, save, "button", State::default()),
        Default::default()
    );
    assert!(!ui.world.contains(late));
}

mod styling;

#[path = "import_tests.rs"]
mod import_tests;

#[test]
fn rust_macros_match_imperative_toolbar() {
    compare_toolbar(syna::rsx! {
        Column { gap: 6,
            Style { target: "button", animate_background: 180, animate_background__easing: "linear" }
            Row { key: "toolbar", gap: 12,
                Label { key: "title", text: document.title }
                Button { key: "save", text: tr!("Save", "document action"), enabled: document.dirty, onclick: save }
            }
            TextField { key: "subject", name: tr!("Subject"), width: 320, height: 32 }
            TextField { key: "notes", name: tr!("Notes"), multiline: true, width: 320, height: 96 }
        }
    });
    compare_toolbar(syna::view! {
        <Column gap=6>
            <Style target="button" animate_background=180 animate_background__easing="linear" />
            <Row key="toolbar" gap=12>
                <Label key="title" text=document.title />
                <Button key="save" text=tr!("Save", "document action") enabled=document.dirty on:click=save />
            </Row>
            <TextField key="subject" name=tr!("Subject") width=320 height=32 />
            <TextField key="notes" name=tr!("Notes") multiline=true width=320 height=96 />
        </Column>
    });
}

#[test]
fn rust_macro_diagnostics_point_to_the_rust_source_and_preserve_the_screen() {
    let (mut ui, parent, title, dirty) = setup();
    let registry = std::sync::Arc::new(registry(title, dirty));
    let initial = syna::rsx! { Label { key: "title", text: document.title } };
    let mut screen = registry.mount(&mut ui, parent, &initial).unwrap();
    let title = screen.entity(&[]).unwrap();
    for document in [
        syna::rsx! { Button { text: "Save", onclick: unknown } },
        syna::view! { <Button text="Save" on:click=unknown /> },
    ] {
        let diagnostic = screen.reconcile(&mut ui, &document).unwrap_err();
        assert!(diagnostic.file.ends_with("tests.rs"), "{diagnostic}");
        let line = include_str!("tests.rs")
            .lines()
            .nth(diagnostic.span.line - 1)
            .unwrap();
        assert!(
            line[diagnostic.span.column - 1..].starts_with("unknown"),
            "{diagnostic}"
        );
        assert_eq!(screen.entity(&[]), Some(title));
    }
    screen.unmount(&mut ui);
}

mod native;

#[cfg(feature = "runtime")]
#[test]
fn tooltip_tracks_catalog_and_clears_on_keyed_reload() {
    let (mut ui, parent, title, dirty) = setup();
    let registry = Arc::new(registry(title, dirty));
    let source =
        parse(r#"button key="action" text="Action" tooltip=tr("Save", "document action")"#);
    let mut screen = registry.mount(&mut ui, parent, &source).unwrap();
    let owner = screen.entity(&[]).unwrap();
    let mut window = Window::default();
    let help = |ui: &Ui| {
        ui.world
            .resolve(owner, Tooltip::TEXT)
            .map(|property| property.value)
    };
    refresh(&mut ui, &mut screen, &mut window);
    assert_eq!(help(&ui).as_deref(), Some("Save"));
    let catalog = Catalog::new(
        "es",
        include_str!("../locales/es.ftl"),
        include!("../locales/keys.rs"),
    )
    .unwrap();
    ui.world
        .set(parent.0, Localization::CATALOG, Some(Arc::new(catalog)))
        .unwrap();
    refresh(&mut ui, &mut screen, &mut window);
    assert_eq!(help(&ui).as_deref(), Some("Guardar"));
    screen
        .reconcile(
            &mut ui,
            &parse(r#"button key="action" text="Action" tooltip=document.title"#),
        )
        .unwrap();
    refresh(&mut ui, &mut screen, &mut window);
    assert_eq!(help(&ui).as_deref(), Some("Field notes"));
    ui.world.set_signal(title, "Revised".into()).unwrap();
    screen.flush(&mut ui).unwrap();
    refresh(&mut ui, &mut screen, &mut window);
    assert_eq!(help(&ui).as_deref(), Some("Revised"));
    screen
        .reconcile(&mut ui, &parse(r#"button key="action" text="Action""#))
        .unwrap();
    refresh(&mut ui, &mut screen, &mut window);
    assert_eq!(screen.entity(&[]), Some(owner));
    assert_eq!(help(&ui), None);
}
