use {
    super::*,
    std::fs,
    syna::headless::{Event as Input, HeadlessApp, Hosted, MemoryClipboard},
    syna_pdf_view::{TextPoint, TextRange},
};

fn draw(reader: &mut Hosted<Reader>) {
    reader.frame(
        Size {
            width: 1180.,
            height: 820.,
        },
        Duration::ZERO,
    );
}

fn key(reader: &mut Hosted<Reader>, key: &str) {
    reader.input(Input::Key(key), Duration::ZERO).unwrap();
    draw(reader);
}

#[test]
fn dirty_close_cancel_save_copy_and_reopen() {
    let mut reader = Hosted::new(Reader::new("Guide".into(), SAMPLE.to_vec(), true, false));
    draw(&mut reader);
    let (view, ui) = reader.window.app.parts();
    let outline = view.outline().unwrap();
    assert_eq!(outline.len(), 4);
    assert_eq!(outline[3].page, 3);
    assert_eq!(outline[3].title, "Before sunrise");
    for page in 0..3 {
        assert!(view.thumbnail(page).is_some());
    }
    let heading = "The night sky";
    let start = view.page_text(0).unwrap().text.find(heading).unwrap();
    view.select(
        ui,
        Some(TextRange {
            anchor: TextPoint {
                page: 0,
                byte: start,
            },
            focus: TextPoint {
                page: 0,
                byte: start + heading.len(),
            },
        }),
    )
    .unwrap();
    view.box_selection(ui, "Observe").unwrap();
    assert_eq!(view.annotations().len(), 1);
    reader.window.event(
        Event::CloseRequested,
        Duration::ZERO,
        &mut MemoryClipboard::default(),
    );
    draw(&mut reader);
    assert!(!reader.window.closing());
    assert!(matches!(reader.window.app.pending, Some(Pending::Close)));
    key(&mut reader, "Escape");
    assert!(reader.window.app.pending.is_none());
    key(&mut reader, "Ctrl+s");
    assert!(reader.window.app.pdf().modified());

    let directory = std::env::temp_dir().join(format!("syna-pdf-window-{}", std::process::id()));
    fs::create_dir(&directory).unwrap();
    let path = directory.join("copy.pdf").to_str().unwrap().to_owned();
    reader.queue_file(Ok(Some(path.clone())));
    key(&mut reader, "Meta+s");
    assert!(
        !reader.window.app.pdf().modified(),
        "{}",
        reader.window.app.status
    );
    let saved = fs::read(&path).unwrap();
    let document = syna_pdf::Document::open(saved.clone()).unwrap();
    assert!(document.text(0).unwrap().contains(heading));
    reader.queue_file(Ok(Some(
        concat!(env!("CARGO_MANIFEST_DIR"), "/reader.kdl").into(),
    )));
    key(&mut reader, "Ctrl+o");
    assert_eq!(reader.window.app.title, "Guide");
    assert_eq!(reader.window.app.pdf().annotations().len(), 1);
    let (view, ui) = reader.window.app.parts();
    view.undo(ui).unwrap();
    assert!(view.modified());
    reader.queue_file(Ok(Some(path.clone())));
    key(&mut reader, "Ctrl+s");
    assert!(reader.window.app.status.contains("new filename"));
    assert_eq!(fs::read(&path).unwrap(), saved);
    let (view, ui) = reader.window.app.parts();
    view.redo(ui).unwrap();
    assert!(!view.modified());
    reader.queue_file(Ok(Some(path.clone())));
    key(&mut reader, "Ctrl+o");
    assert_eq!(reader.window.app.title, path);
    assert_eq!(reader.window.app.pdf().page_count(), 4);
    reader.window.event(
        Event::CloseRequested,
        Duration::ZERO,
        &mut MemoryClipboard::default(),
    );
    assert!(reader.window.closing());
    fs::remove_file(path).unwrap();
    fs::remove_dir(directory).unwrap();
}

#[test]
fn cancel_restores_comment_field() {
    let mut reader = Hosted::new(Reader::new("Guide".into(), SAMPLE.to_vec(), true, false));
    draw(&mut reader);
    reader
        .input(Input::Tap([40., 74.]), Duration::ZERO)
        .unwrap();
    draw(&mut reader);
    assert!(reader.window.app.editing);
    let note = reader
        .window
        .app
        .screen
        .export::<TextField>("note")
        .unwrap()
        .entity;
    assert_eq!(reader.window.app.ui.input().focus(), Some(note));
    reader
        .input(Input::Text("Field note"), Duration::ZERO)
        .unwrap();
    draw(&mut reader);
    assert_eq!(reader.window.app.field("note"), "Field note");
    reader.window.app.pending = Some(Pending::Close);
    draw(&mut reader);
    key(&mut reader, "Escape");
    assert_eq!(reader.window.app.field("note"), "Field note");
}

#[test]
fn resizing_wraps_controls_and_keeps_the_document_and_draft() {
    let mut reader = Hosted::new(Reader::new("Guide".into(), SAMPLE.to_vec(), true, false));
    draw(&mut reader);
    let button = reader
        .window
        .app
        .screen
        .export::<Button>("mode")
        .unwrap()
        .entity;
    let bounds = reader.window.app.ui.layout.geometry(button).unwrap().0;
    reader
        .input(Input::Tap([bounds.x + 5., bounds.y + 5.]), Duration::ZERO)
        .unwrap();
    draw(&mut reader);
    reader.input(Input::Text("Draft"), Duration::ZERO).unwrap();
    let document = reader.window.app.pdf().root();
    for width in [520., 740., 1180.] {
        reader.frame(
            Size {
                width,
                height: 640.,
            },
            Duration::ZERO,
        );
        let app = &reader.window.app;
        assert_eq!(app.pdf().root(), document);
        assert_eq!(app.field("note"), "Draft");
        let rect = |entity| app.ui.layout.geometry(entity).unwrap().0;
        let button = |key| rect(app.screen.export::<Button>(key).unwrap().entity);
        assert_eq!(button("plus").y, button("minus").y);
        assert_eq!(button("open").y < button("redo").y, width < 640.);
        let page = rect(document);
        let footer = rect(app.screen.entity(&["footer"]).unwrap());
        assert!(page.size.height > 300.);
        assert!(page.y + page.size.height <= footer.y);
        for key in ["open", "redo", "mode", "highlight", "delete"] {
            let bounds = button(key);
            assert!(bounds.x >= 0. && bounds.x + bounds.size.width <= width);
            assert!(bounds.y + bounds.size.height <= page.y);
        }
        let (_, row) = app.preview_rows().nth(1).unwrap();
        let preview = rect(
            app.screen
                .export_under::<syna::fit::FittedBox>(row, "preview")
                .unwrap()
                .entity,
        );
        assert!(preview.size.height > 0. && preview.x + preview.size.width <= page.x);
    }
}

#[test]
fn toolbar_preserves_captions_and_icon_only_accessible_names() {
    let mut reader = Hosted::new(Reader::new("Guide".into(), SAMPLE.to_vec(), true, false));
    draw(&mut reader);
    let app = &reader.window.app;
    for key in ["open", "save", "outline", "pages", "mode"] {
        let entity = app.screen.export::<Button>(key).unwrap().entity;
        let label = Button(entity).label(&app.ui).unwrap();
        let output = app.ui.layout.label(label.0).unwrap();
        assert_eq!(output.paragraph.as_ref().unwrap().lines.len(), 1, "{key}");
    }
    for (key, name) in [
        ("open", "Open"),
        ("save", "Save copy"),
        ("side", "Sidebar"),
        ("previous", "Previous"),
        ("next", "Next"),
        ("width", "Fit width"),
        ("page", "Fit page"),
        ("priorHit", "Previous hit"),
        ("nextHit", "Next hit"),
        ("minus", "Zoom out"),
        ("plus", "Zoom in"),
        ("undo", "Undo"),
        ("redo", "Redo"),
    ] {
        let entity = app.screen.export::<Button>(key).unwrap().entity;
        assert_eq!(app.ui.semantics(entity).unwrap().name, name);
        let label = Button(entity).label(&app.ui).unwrap().0;
        let face = app.ui.world.parent(label).unwrap();
        let image = app.ui.world.children(face).next().unwrap();
        assert!(
            app.ui.world.resolve(image, PaintStyle::BITMAP).is_some(),
            "{key}"
        );
        let hidden = app.ui.world.resolve(label, LayoutStyle::OVERLAY).is_some();
        assert_eq!(hidden, !matches!(key, "open" | "save"), "{key}");
    }
}

#[test]
fn icon_help_wakes_an_idle_reader_then_retires_on_pointer_exit() {
    let mut reader = Hosted::new(Reader::new("Guide".into(), SAMPLE.to_vec(), true, false));
    draw(&mut reader);
    let mut clipboard = MemoryClipboard::default();
    let has_text = |app: &Reader, text: &str| {
        app.ui.world.iter::<Label>().any(|(entity, _)| {
            app.ui
                .world
                .resolve(entity, Label::TEXT)
                .is_some_and(|value| value.value == text)
                && app
                    .ui
                    .layout
                    .paint_geometry(&app.ui.world, entity)
                    .is_some_and(|geometry| {
                        geometry.overlay
                            && geometry.clip.size.width > 0.
                            && geometry.clip.size.height > 0.
                    })
                && app
                    .ui
                    .world
                    .resolve(entity, PaintStyle::OPACITY)
                    .is_some_and(|opacity| opacity.value > 0.)
        })
    };
    let mut pointer = |key: &str, help: &str, at: u64| {
        let app = &reader.window.app;
        let button = app.screen.export::<Button>(key).unwrap().entity;
        let rect = app.ui.layout.geometry(button).unwrap().0;
        let now = Duration::from_millis(at);
        let event = |change| Event::Pointer {
            id: 0,
            kind: Default::default(),
            position: [rect.x + 10., rect.y + 10.],
            change,
            modifiers: Default::default(),
        };
        reader
            .window
            .event(event(PointerChange::Move), now, &mut clipboard);
        reader.window.frame(now, &mut clipboard);
        assert!(!has_text(&reader.window.app, help), "{key}");
        let deadline = now + Duration::from_millis(500);
        assert!(reader.window.due(deadline));
        let frame = reader.window.frame(deadline, &mut clipboard);
        assert!(frame.transaction.is_some());
        assert!(has_text(&reader.window.app, help), "{key}");
        reader
            .window
            .event(event(PointerChange::Cancel), deadline, &mut clipboard);
        assert!(
            reader
                .window
                .frame(deadline, &mut clipboard)
                .transaction
                .is_some()
        );
        assert!(!has_text(&reader.window.app, help), "{key}");
    };
    pointer("side", "Show or hide the sidebar", 1000);
    pointer("plus", "Zoom in", 2000);
    pointer("plus", "Zoom in", 3000);
}
