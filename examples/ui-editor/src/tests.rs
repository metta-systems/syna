use {
    super::*,
    core::time::Duration,
    syna::headless::{Event as Input, HeadlessApp, Hosted},
};

const SIZE: Size = Size {
    width: 1280.,
    height: 820.,
};

fn draw(hosted: &mut Hosted<Editor>) {
    hosted.frame(SIZE, Duration::ZERO);
}

fn input(hosted: &mut Hosted<Editor>, event: Input) {
    hosted.input(event, Duration::ZERO).unwrap();
    draw(hosted);
}

fn tap(hosted: &mut Hosted<Editor>, path: &[&str]) {
    let app = &hosted.window.app;
    let entity = app.screen.entity(path).unwrap();
    let rect = app.ui.layout.geometry(entity).unwrap().0;
    input(hosted, Input::Tap([rect.x + 10., rect.y + 10.]));
}

fn replace(hosted: &mut Hosted<Editor>, path: &[&str], text: &str) {
    tap(hosted, path);
    input(hosted, Input::Key("Meta+a"));
    input(hosted, Input::Text(text));
}

#[test]
fn all_starters_and_existing_toolbars_render() {
    let mut failures = Vec::new();
    for format in Format::ALL {
        let path = PathBuf::from(format!("document.{}", format.extension()));
        let starter = format.starter();
        assert_eq!(Format::detect(&path, &starter).unwrap(), format);
        let fixture = match format {
            Format::Gtk3 => "toolbar-gtk3.ui".into(),
            Format::Gtk4 => "toolbar-gtk4.ui".into(),
            _ => format!("toolbar.{}", format.extension()),
        };
        let (detected, source) =
            files::read(&PathBuf::from("../declarative/ui").join(fixture)).unwrap();
        assert_eq!(detected, format);
        for source in [starter, source] {
            let mut hosted = Hosted::new(Editor::new(format, source, None, true));
            draw(&mut hosted);
            let app = &hosted.window.app;
            if app.preview.samples.len() < 2 {
                failures.push(app.status.clone());
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}

#[test]
fn test_data_stays_out_of_source_and_saved_files() {
    let initial = Format::Syna.starter();
    let mut hosted = Hosted::new(Editor::new(Format::Syna, initial.clone(), None, true));
    draw(&mut hosted);
    tap(
        &mut hosted,
        &["body", "left", "samples", "sample1-0", "check"],
    );
    replace(
        &mut hosted,
        &["body", "left", "samples", "sample1-0", "count"],
        "127",
    );
    replace(
        &mut hosted,
        &["body", "left", "samples", "sample1-1", "count"],
        "6",
    );
    let app = &hosted.window.app;
    assert_eq!(app.source, initial);
    let screen = app.preview.screen.as_ref().unwrap();
    let title = screen.entity(&["title"]).unwrap();
    assert_eq!(
        app.ui.world.resolve(title, Label::TEXT).unwrap().value,
        preview::lorem(127)
    );
    assert_eq!(
        app.ui.world.children(screen.entity(&[]).unwrap()).count(),
        8
    );
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.syna");
    hosted.queue_file(Ok(Some(path.display().to_string())));
    input(&mut hosted, Input::Key("Meta+Shift+s"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), initial);
    replace(&mut hosted, SOURCE, "column {");
    let app = &hosted.window.app;
    assert!(app.status.contains("paused"), "{}", app.status);
    assert!(app.ui.world.contains(title));
    replace(&mut hosted, SOURCE, r#"label text="Revised""#);
    input(&mut hosted, Input::Key("Meta+s"));
    assert_eq!(
        std::fs::read_to_string(&path).unwrap(),
        r#"label text="Revised""#
    );
    assert!(!hosted.window.app.ui.world.contains(title));
    std::fs::write(&path, "external changes").unwrap();
    replace(&mut hosted, SOURCE, r#"label text="More edits""#);
    input(&mut hosted, Input::Key("Meta+s"));
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "external changes");
    assert!(hosted.window.app.status.contains("changed on disk"));
    hosted.queue_file(Ok(None));
    input(&mut hosted, Input::Key("Meta+Shift+s"));
    assert_ne!(hosted.window.app.saved, hosted.window.app.source);
}

#[test]
fn menu_starts_new_document_only_after_discard() {
    let mut hosted = Hosted::new(Editor::new(
        Format::Syna,
        Format::Syna.starter(),
        None,
        true,
    ));
    draw(&mut hosted);
    tap(&mut hosted, &["toolbar", "blink"]);
    assert!(hosted.window.app.ui.blink_caret);
    replace(&mut hosted, SOURCE, r#"label text="Draft""#);
    tap(&mut hosted, &["toolbar", "format"]);
    tap(&mut hosted, &["menu", "GTK 4"]);
    assert!(hosted.window.app.pending.is_some());
    tap(&mut hosted, &["toolbar", "discard"]);
    assert_eq!(hosted.window.app.format, Format::Gtk4);
    assert!(hosted.window.app.preview.screen.is_some());
}

#[test]
fn open_selects_the_xml_dialect_and_field_samples_are_transient() {
    let mut hosted = Hosted::new(Editor::new(
        Format::Syna,
        Format::Syna.starter(),
        None,
        true,
    ));
    draw(&mut hosted);
    for (name, format) in [
        ("toolbar.ui", Format::Designer),
        ("toolbar-gtk3.ui", Format::Gtk3),
        ("toolbar-gtk4.ui", Format::Gtk4),
    ] {
        let path = PathBuf::from("../declarative/ui").join(name);
        hosted.queue_file(Ok(Some(path.display().to_string())));
        input(&mut hosted, Input::Key("Ctrl+o"));
        let app = &hosted.window.app;
        assert_eq!(app.format, format);
        let index = app
            .preview
            .samples
            .iter()
            .position(|item| item.name == "notes")
            .unwrap();
        let row = app.row_path(index);
        tap(&mut hosted, &["body", "left", "samples", &row, "check"]);
        let app = &mut hosted.window.app;
        let field = app
            .preview
            .screen
            .as_mut()
            .unwrap()
            .field(&["notes"])
            .unwrap();
        assert_eq!(field.editor().text(), preview::lorem(80));
        assert_eq!(app.source, std::fs::read_to_string(path).unwrap());
    }
}

#[test]
fn repeated_templates_use_the_requested_count_and_text() {
    let qml = r#"import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
ColumnLayout {
    id: root
    required property var books
    Repeater {
        model: root.books
        delegate: Label { required property var modelData; text: modelData.name }
    }
}"#;
    let slint = r#"import { Book } from "model.slint";
export component Library inherits Window {
    in property <[Book]> books;
    VerticalLayout {
        for book in root.books : Text { text: book.name; }
    }
}"#;
    for (format, source) in [(Format::Qml, qml), (Format::Slint, slint)] {
        let mut hosted = Hosted::new(Editor::new(format, source.into(), None, true));
        draw(&mut hosted);
        let app = &hosted.window.app;
        assert_eq!(app.preview.samples.len(), 2, "{}", app.status);
        tap(
            &mut hosted,
            &["body", "left", "samples", "sample1-1", "check"],
        );
        replace(
            &mut hosted,
            &["body", "left", "samples", "sample1-0", "count"],
            "46",
        );
        let app = &mut hosted.window.app;
        let root = app.preview.screen.as_ref().unwrap().entity(&[]).unwrap();
        assert_eq!(app.ui.world.children(root).count(), 46, "{}", app.status);
        assert!(app.ui.world.children(root).all(|entity| {
            app.ui.world.resolve(entity, Label::TEXT).unwrap().value == preview::lorem(80)
        }));
        let canvas = app.canvas();
        assert!(
            app.preview.scroll.scroll(&mut app.ui, canvas, [0., -50.]),
            "{format:?}"
        );
        replace(
            &mut hosted,
            &["body", "left", "samples", "sample1-0", "count"],
            "0",
        );
        let app = &hosted.window.app;
        let root = app.preview.screen.as_ref().unwrap().entity(&[]).unwrap();
        assert_eq!(app.ui.world.children(root).count(), 0);
    }
}

#[test]
fn command_line_reader_files_mount_a_visible_document() {
    let mut failures = Vec::new();
    for (adapter, name) in [
        ("syna", "reader.syna"),
        ("qml", "reader.qml"),
        ("slint", "reader.slint"),
        ("gtkbuilder", "reader-gtk3.ui"),
        ("gtkbuilder", "reader-gtk4.ui"),
        ("qtdesigner", "reader.ui"),
    ] {
        let path = PathBuf::from(format!("../markdown-window-{adapter}/src/{name}"));
        let (format, source) = files::read(&path).unwrap();
        let mut hosted = Hosted::new(Editor::new(format, source, Some(path), true));
        draw(&mut hosted);
        let app = &hosted.window.app;
        if !app
            .preview
            .screen
            .as_ref()
            .and_then(|screen| {
                screen
                    .export::<syna_markdown_view::MarkdownView>("document")
                    .ok()
            })
            .and_then(|handle| app.ui.layout.geometry(handle.entity))
            .is_some_and(|(rect, _)| rect.size.width > 100. && rect.size.height > 100.)
        {
            failures.push(format!("{name}: {}", app.status));
            continue;
        }
        for width in [1800., 960.] {
            hosted.frame(Size { width, ..SIZE }, Duration::from_millis(100));
            let app = &hosted.window.app;
            let screen = app.preview.screen.as_ref().unwrap();
            let pane = screen.entity(&["pane"]).unwrap();
            assert_eq!(
                app.ui.layout.geometry(pane).unwrap().0.size.width,
                width / 2. - 68.,
                "{name}"
            );
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
}
