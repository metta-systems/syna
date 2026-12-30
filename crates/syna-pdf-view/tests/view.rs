mod common;
use {
    common::fixture,
    core::time::Duration,
    lopdf::{Document, Stream, dictionary},
    std::sync::mpsc::{self, Receiver},
    syna_a11y::{Action, Request, Role},
    syna_commands::Command,
    syna_core::{Attached, Rect, Size},
    syna_edit::Clipboard,
    syna_extract::Extractor,
    syna_host::{Application, Event, Frame, HostContext, MemoryClipboard},
    syna_host_headless::{Hosted, Runner, parse},
    syna_input::{Button, PointerChange},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_messaging::Handler,
    syna_pdf::{Annotation, Mark},
    syna_pdf_view::{PdfAction, PdfView, TextPoint, TextRange, Zoom},
    syna_widgets::Ui,
};

struct Reader {
    ui: Ui,
    view: PdfView,
    wakes: Receiver<()>,
    extractor: Extractor,
}

impl Reader {
    fn new() -> Self {
        let mut ui = Ui::default();
        let parent = ui.container(Absolute::default());
        let (sender, wakes) = mpsc::channel();
        let mut view = PdfView::mount(&mut ui, parent, 16 << 20, move || {
            let _ = sender.send(());
        })
        .unwrap();
        ui.world
            .set(
                view.root(),
                Attached::<AbsolutePlacement>::VALUE,
                AbsolutePlacement {
                    left: Some(20.),
                    right: Some(20.),
                    top: Some(10.),
                    bottom: Some(10.),
                    ..Default::default()
                },
            )
            .unwrap();
        view.open(
            &mut ui,
            fixture(&[(400, 800), (800, 400), (400, 800)], "1 0 0"),
        )
        .unwrap();
        Self {
            ui,
            view,
            wakes,
            extractor: Extractor::default(),
        }
    }

    fn settle(&mut self) {
        while self.view.busy() {
            self.wakes.recv_timeout(Duration::from_secs(10)).unwrap();
            self.view.poll(&mut self.ui).unwrap();
        }
    }
}

impl Handler<(), HostContext<'_>> for Reader {
    fn handle(&mut self, (): (), _: &mut HostContext<'_>) {}
}

impl Application for Reader {
    type Message = ();

    fn resources(&mut self) -> (&mut Ui, &mut Extractor) {
        (&mut self.ui, &mut self.extractor)
    }

    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn semantics(&self, window: &mut syna_a11y::Window) {
        self.ui
            .accessibility(window, "PDF", [self.view.accessibility()]);
    }

    fn event(&mut self, event: Event, host: &mut HostContext<'_>) {
        self.view.handle(&mut self.ui, &event, host).unwrap();
    }

    fn frame(&mut self, host: &mut HostContext<'_>) -> Frame {
        let size = host.viewport.size;
        self.view
            .resize(
                &mut self.ui,
                Rect {
                    x: 20.,
                    y: 10.,
                    size: Size {
                        width: size.width - 40.,
                        height: size.height - 20.,
                    },
                },
                host.viewport.scale,
            )
            .unwrap();
        self.settle();
        let stats = self
            .ui
            .update(
                Rect {
                    size,
                    ..Default::default()
                },
                host.now,
            )
            .unwrap();
        let transaction = self
            .extractor
            .extract(&self.ui.world, &self.ui.layout, &stats)
            .unwrap();
        Frame { transaction, stats }
    }
}

#[test]
fn replay_anchors_inside_an_offset_view_and_clips_tiles() {
    let mut runner = Runner::new(Hosted::new(Reader::new()));
    let mut replay = |source: &str| {
        for step in parse(source).unwrap() {
            runner.step(&step).unwrap();
        }
        runner.app().window.app.view.geometry().unwrap()
    };
    let initial = replay("viewport 440 320");
    assert_eq!(initial.scale(), 0.5);
    assert_eq!(initial, replay("magnify 5 5 2"));
    let zoomed = replay("magnify 200 130 2");
    assert_eq!(zoomed.scale(), 1.);
    assert_eq!(
        initial.content_at([180., 120.]),
        zoomed.content_at([180., 120.])
    );
    assert_eq!(replay("viewport 440 320 scale=2"), zoomed);
    let resized = replay("viewport 480 340");
    assert_eq!(
        zoomed.content_at(zoomed.center()),
        resized.content_at(resized.center())
    );
    let moved = replay("scroll 50");
    assert_eq!(moved.origin()[1], resized.origin()[1] + 50.);
    assert_eq!(replay("key PageDown").scale(), 1.);
    let image = runner.capture().unwrap().image;
    let pixel = |x: usize, y: usize| &image.data_as_u8_slice()[(y * 480 + x) * 4..][..4];
    assert_eq!(pixel(21, 11), [255, 0, 0, 255]);
    assert_ne!(pixel(19, 11), [255, 0, 0, 255]);
    assert_ne!(pixel(21, 9), [255, 0, 0, 255]);
    for step in parse(
        r#"key "Ctrl+-"
key "Meta+0"
viewport 640 320"#,
    )
    .unwrap()
    {
        runner.step(&step).unwrap();
    }
    let view = &runner.app().window.app.view;
    assert_eq!(view.zoom(), Some(Zoom::FitWidth));
    assert_eq!(view.geometry().unwrap().scale(), 0.75);
    assert!(runner.step(&parse("magnify 20 30 0").unwrap()[0]).is_err());
}

#[test]
fn mixed_pages_refit_on_navigation_and_preserve_zoom_while_scrolling() {
    let mut reader = Reader::new();
    let bounds = Rect {
        size: Size {
            width: 400.,
            height: 300.,
        },
        ..Default::default()
    };
    reader.view.resize(&mut reader.ui, bounds, 1.).unwrap();
    reader.settle();
    let Reader {
        mut ui, mut view, ..
    } = reader;
    assert_eq!(view.page_count(), 3);
    assert_eq!(view.zoom(), Some(Zoom::FitWidth));
    view.action(&mut ui, PdfAction::FitPage).unwrap();
    assert_eq!(view.geometry().unwrap().scale(), 0.375);
    view.action(&mut ui, PdfAction::Next).unwrap();
    assert_eq!(view.page(), Some(1));
    assert_eq!(view.geometry().unwrap().scale(), 0.5);
    view.action(&mut ui, PdfAction::Pan([0., 290.])).unwrap();
    assert_eq!(view.page(), Some(2));
    let before = view.geometry().unwrap();
    assert_eq!(before.scale(), 0.5);
    view.resize(&mut ui, Rect::default(), 1.).unwrap();
    assert_eq!(ui.world.children(view.root()).count(), 0);
    view.resize(&mut ui, bounds, 1.).unwrap();
    let after = view.geometry().unwrap();
    assert_eq!(after.scale(), 0.375);
    assert_eq!(
        after.content_at(after.center()),
        before.content_at(before.center())
    );
    assert!(view.action(&mut ui, PdfAction::GoTo(3)).is_err());
    assert_eq!(view.page(), Some(2));
    view.action(&mut ui, PdfAction::Previous).unwrap();
    let pointer = |change, y| Event::Pointer {
        id: 0,
        kind: Default::default(),
        position: [20., y],
        change,
        modifiers: Default::default(),
    };
    view.input(&mut ui, &pointer(PointerChange::Down(Button::Middle), 60.))
        .unwrap();
    let top = view.geometry().unwrap().origin()[1];
    view.input(&mut ui, &pointer(PointerChange::Move, 12.))
        .unwrap();
    assert_eq!(view.geometry().unwrap().origin()[1], top + 48.);
    view.input(&mut ui, &Event::Focus(false)).unwrap();
    assert!(
        !view
            .input(&mut ui, &pointer(PointerChange::Move, 4.))
            .unwrap()
    );
    let root = view.root();
    view.unmount(&mut ui);
    assert!(!ui.world.contains(root));
}

#[test]
fn replacing_a_document_retires_mounted_pixels_and_manual_zoom() {
    let mut reader = Reader::new();
    let bounds = Rect {
        size: Size {
            width: 400.,
            height: 300.,
        },
        ..Default::default()
    };
    reader.view.resize(&mut reader.ui, bounds, 1.).unwrap();
    reader.settle();
    let root = reader.view.root();
    reader
        .view
        .action(
            &mut reader.ui,
            PdfAction::ZoomBy {
                position: [200., 150.],
                factor: 2.,
            },
        )
        .unwrap();
    let old: Vec<_> = reader.ui.world.children(root).collect();
    assert!(!old.is_empty());
    reader
        .view
        .open(&mut reader.ui, fixture(&[(200, 400)], "0 1 0"))
        .unwrap();
    assert!(old.iter().all(|entity| !reader.ui.world.contains(*entity)));
    assert!(reader.view.page().is_none());
    reader.settle();
    assert_eq!(reader.view.page(), Some(0));
    assert_eq!(reader.view.page_count(), 1);
    assert_eq!(reader.view.zoom(), Some(Zoom::FitWidth));
    assert_eq!(reader.view.geometry().unwrap().scale(), 2.);
    let layer = reader.ui.world.children(root).next().unwrap();
    reader.view.unmount(&mut reader.ui);
    assert!(!reader.ui.world.contains(layer));
}

fn reading_fixture() -> Vec<u8> {
    let mut pdf = Document::with_version("1.7");
    let pages = pdf.new_object_id();
    let font = pdf.add_object(dictionary! {
        "Type" => "Font", "Subtype" => "Type1",
        "BaseFont" => "Helvetica", "Encoding" => "WinAnsiEncoding",
    });
    let ids = [
        pdf.new_object_id(),
        pdf.new_object_id(),
        pdf.new_object_id(),
    ];
    let link = pdf.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Link",
        "Rect" => vec![18.into(), 20.into(), 60.into(), 43.into()],
        "A" => dictionary! { "S" => "GoTo", "D" => vec![ids[2].into(), "Fit".into()] },
    });
    let back = pdf.add_object(dictionary! {
        "Type" => "Annot", "Subtype" => "Link",
        "Rect" => vec![18.into(), 20.into(), 60.into(), 43.into()],
        "Dest" => lopdf::Object::string_literal("beginning"),
    });
    for (number, id) in ids.into_iter().enumerate() {
        let text = ["Syna", "Caf\\351", "Syna"][number];
        let contents = pdf.add_object(Stream::new(
            dictionary! {},
            format!("BT /F1 14 Tf 20 70 Td ({text}) Tj 0 -40 Td (Jump) Tj ET").into_bytes(),
        ));
        let mut page = dictionary! {
            "Type" => "Page", "Parent" => pages, "Contents" => contents,
            "MediaBox" => vec![0.into(), 0.into(), 200.into(), 100.into()],
            "Resources" => dictionary! { "Font" => dictionary! { "F1" => font } },
        };
        if number == 0 {
            page.set("Annots", vec![link.into()]);
        } else if number == 2 {
            page.set("Annots", vec![back.into()]);
        }
        pdf.set_object(id, page);
    }
    pdf.set_object(
        pages,
        dictionary! {"Type"=>"Pages","Count"=>3,"Kids"=>ids.map(lopdf::Object::from).to_vec()},
    );
    let names = vec![
        lopdf::Object::string_literal("beginning"),
        lopdf::Object::Array(vec![ids[0].into(), "Fit".into()]),
    ];
    let catalog = pdf.add_object(dictionary! {
        "Type" => "Catalog", "Pages" => pages,
        "Names" => dictionary! { "Dests" => dictionary! { "Names" => names } },
    });
    pdf.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).unwrap();
    bytes
}

fn reading(height: f32) -> Reader {
    let mut reader = Reader::new();
    reader.view.open(&mut reader.ui, reading_fixture()).unwrap();
    reader
        .view
        .resize(
            &mut reader.ui,
            Rect {
                size: Size {
                    width: 200.,
                    height,
                },
                ..Default::default()
            },
            1.,
        )
        .unwrap();
    reader.settle();
    reader
}

#[test]
fn sidebar_previews_follow_the_requested_range_without_navigating() {
    let mut reader = reading(100.);
    assert!(reader.view.request_thumbnails(2..4).is_err());
    reader.view.request_thumbnails(2..3).unwrap();
    reader.settle();
    assert!(reader.view.thumbnail(2).is_some());
    assert!(reader.view.thumbnail(0).is_none());
    assert_eq!(reader.view.page(), Some(0));
    assert!(reader.view.page_text(2).is_none());
    reader.view.request_thumbnails(0..0).unwrap();
    assert!(reader.view.thumbnail(2).is_none());
}

fn span(page: usize, end: usize) -> TextRange {
    TextRange {
        anchor: TextPoint { page, byte: 0 },
        focus: TextPoint { page, byte: end },
    }
}

#[test]
fn lazy_search_and_accessible_internal_link() {
    let mut reader = reading(100.);
    assert_eq!(reader.view.page_text(0).unwrap().text, "Syna\nJump");
    assert!(reader.view.page_text(1).is_none());
    let tree = reader.view.accessibility();
    let document = &tree.nodes.last().unwrap().1;
    assert_eq!(document.children.len(), 2, "{:?}", tree.nodes);
    assert_eq!(tree.nodes[0].1.text_value(), Some("Syna"));
    let (link, node) = &tree.nodes[1];
    assert_eq!(node.role, Role::Link);
    assert_eq!(node.label.as_deref(), Some("Jump"));
    reader.view.search(&mut reader.ui, "Syna").unwrap();
    assert!(reader.view.searching());
    assert!(reader.view.matches().is_empty());
    reader.wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(reader.view.poll(&mut reader.ui).unwrap());
    assert_eq!(reader.view.matches(), [span(0, 4)]);
    reader.settle();
    assert_eq!(reader.view.matches(), [span(0, 4), span(2, 4)]);
    assert!(!reader.view.searching());
    assert!(reader.view.page_text(2).is_none());
    let request = Request {
        owner: reader.view.root(),
        target: *link,
        action: Action::Click,
        data: None,
    };
    assert!(
        reader
            .view
            .accessible_request(&mut reader.ui, &request)
            .unwrap()
    );
    reader.settle();
    assert_eq!(reader.view.page(), Some(2));
    assert!(
        !reader
            .view
            .accessible_request(&mut reader.ui, &request)
            .unwrap()
    );
    reader.view.search(&mut reader.ui, "Jump").unwrap();
    reader.view.search(&mut reader.ui, "Café").unwrap();
    reader.settle();
    assert_eq!(reader.view.matches(), [span(1, 5)]);
    reader.view.show_match(&mut reader.ui, 0).unwrap();
    reader.settle();
    assert_eq!(reader.view.page(), Some(1));
    assert!(
        reader
            .view
            .select(&mut reader.ui, Some(span(1, 4)))
            .is_err()
    );
}

#[test]
fn select_across_pages_copy_and_export_undoable_overlays() {
    let mut reader = reading(212.);
    let pointer = |position, change| Event::Pointer {
        id: 0,
        kind: Default::default(),
        position,
        change,
        modifiers: Default::default(),
    };
    for event in [
        pointer([20., 25.], PointerChange::Down(Button::Primary)),
        pointer([52., 138.], PointerChange::Move),
        pointer([52., 138.], PointerChange::Up(Button::Primary)),
    ] {
        assert!(reader.view.input(&mut reader.ui, &event).unwrap());
    }
    let mut clipboard = MemoryClipboard::default();
    assert!(
        reader
            .view
            .command(&mut reader.ui, Command::Copy, &mut clipboard)
            .unwrap()
    );
    assert_eq!(clipboard.read().unwrap(), "Syna\nJump\nCafé");
    reader.view.highlight(&mut reader.ui, "note").unwrap();
    assert_eq!(reader.view.annotations().len(), 3);
    reader
        .view
        .annotate(
            &mut reader.ui,
            Annotation {
                page: 1,
                bounds: [70., 25., 100., 60.],
                kind: Mark::Rectangle,
                comment: "old".into(),
            },
        )
        .unwrap();
    reader
        .view
        .comment(&mut reader.ui, 3, "தமிழ்".into())
        .unwrap();
    reader.view.delete_annotation(&mut reader.ui, 3).unwrap();
    reader.view.undo(&mut reader.ui).unwrap();
    reader.view.export().unwrap();
    reader.settle();
    let copy = syna_pdf::Document::open(reader.view.take_export().unwrap().unwrap()).unwrap();
    assert_eq!(copy.comments(1).unwrap(), ["note", "தமிழ்"]);
    let raster = copy.render(1, 1., 100000).unwrap();
    let pixel = |x: usize, y: usize| &raster.rgba[(y * 200 + x) * 4..][..4];
    assert_eq!(pixel(71, 35), [255, 0, 0, 255]);
    assert!(pixel(21, 19)[2] < 255);
    assert_eq!(pixel(21, 16), [255; 4]);
    reader.view.redo(&mut reader.ui).unwrap();
    assert_eq!(reader.view.annotations().len(), 3);
}

#[test]
fn rewrite_is_verified_and_undo_restores_the_original() {
    let mut reader = reading(100.);
    reader
        .view
        .select(&mut reader.ui, Some(span(0, 2)))
        .unwrap();
    reader.view.replace_selection(&mut reader.ui, "No").unwrap();
    reader.wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(reader.view.poll(&mut reader.ui).is_err());
    assert!(!reader.view.undo(&mut reader.ui).unwrap());
    reader
        .view
        .select(&mut reader.ui, Some(span(0, 4)))
        .unwrap();
    reader
        .view
        .replace_selection(&mut reader.ui, "Book")
        .unwrap();
    assert!(reader.view.export().is_err());
    reader.settle();
    assert_eq!(reader.view.page_text(0).unwrap().text, "Book\nJump");
    reader.view.undo(&mut reader.ui).unwrap();
    reader.settle();
    assert_eq!(reader.view.page_text(0).unwrap().text, "Syna\nJump");
    reader.view.redo(&mut reader.ui).unwrap();
    reader.settle();
    reader.view.export().unwrap();
    reader.settle();
    let copy = syna_pdf::Document::open(reader.view.take_export().unwrap().unwrap()).unwrap();
    assert!(copy.text(0).unwrap().contains("Book"));
    let original = syna_pdf::Document::open(reading_fixture()).unwrap();
    assert_ne!(
        copy.render(0, 1., 100000).unwrap().rgba,
        original.render(0, 1., 100000).unwrap().rgba
    );
    assert_eq!(copy.text(2).unwrap(), original.text(2).unwrap());
}

#[test]
fn replay_double_click_selects_word_and_link_navigates() {
    let mut runner = Runner::new(Hosted::new(reading(100.)));
    for step in parse("viewport 240 120\ntap 47 35\nadvance 100\ntap 47 35").unwrap() {
        runner.step(&step).unwrap();
    }
    assert_eq!(
        runner.app().window.app.view.selected_text().as_deref(),
        Some("Syna")
    );
    runner.step(&parse("tap 45 76").unwrap()[0]).unwrap();
    assert_eq!(runner.app().window.app.view.page(), Some(2));
    runner.step(&parse("tap 45 76").unwrap()[0]).unwrap();
    assert_eq!(runner.app().window.app.view.page(), Some(0));
}

#[test]
fn headless_tree_reads_visible_text_and_routes_link_actions() {
    let mut runner = Runner::new(Hosted::new(reading(100.)));
    for step in parse("viewport 240 120\nexpect-text Syna\nclick Jump").unwrap() {
        runner.step(&step).unwrap();
    }
    assert_eq!(runner.app().window.app.view.page(), Some(2));
    assert!(
        runner
            .step(&parse("expect-text \"Café\"").unwrap()[0])
            .is_err()
    );
    runner.step(&parse("key PageUp").unwrap()[0]).unwrap();
    runner
        .step(&parse("expect-text \"Café\"").unwrap()[0])
        .unwrap();
}

#[test]
fn search_prioritizes_new_view_and_ignores_obsolete_results() {
    let mut reader = reading(100.);
    reader.view.search(&mut reader.ui, "Syna").unwrap();
    reader
        .view
        .action(&mut reader.ui, PdfAction::GoTo(2))
        .unwrap();
    reader.view.search(&mut reader.ui, "Jump").unwrap();
    while reader.view.page_text(2).is_none() {
        reader.wakes.recv_timeout(Duration::from_secs(10)).unwrap();
        reader.view.poll(&mut reader.ui).unwrap();
        assert!(reader.view.matches().is_empty());
    }
    reader.settle();
    assert_eq!(reader.view.matches().len(), 3);
    reader.view.search(&mut reader.ui, "Jump").unwrap();
    reader
        .view
        .open(&mut reader.ui, fixture(&[(100, 100)], "0 1 0"))
        .unwrap();
    reader.settle();
    assert!(reader.view.matches().is_empty());
    assert_eq!(reader.view.page_text(0).unwrap().text, "");
    assert!(reader.view.annotations().is_empty());
}

#[test]
fn drag_release_waits_for_new_page_text_and_space_pans() {
    let mut reader = reading(100.);
    let pointer = |position, change| Event::Pointer {
        id: 0,
        kind: Default::default(),
        position,
        change,
        modifiers: Default::default(),
    };
    for event in [
        pointer([20., 25.], PointerChange::Down(Button::Primary)),
        Event::Scroll(syna_host::Scroll::Pixels([0., -112.])),
        pointer([53., 25.], PointerChange::Up(Button::Primary)),
    ] {
        reader.view.input(&mut reader.ui, &event).unwrap();
    }
    reader.settle();
    assert_eq!(
        reader.view.selected_text().as_deref(),
        Some("Syna\nJump\nCafé")
    );
    for event in [
        Event::Key {
            key: syna_host::Key::Named(syna_host::NamedKey::Space),
            text: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        },
        pointer([40., 40.], PointerChange::Down(Button::Primary)),
        pointer([40., 20.], PointerChange::Move),
        pointer([40., 20.], PointerChange::Up(Button::Primary)),
    ] {
        assert!(reader.view.input(&mut reader.ui, &event).unwrap());
    }
    assert_eq!(reader.view.geometry().unwrap().origin()[1], 132.);
    assert_eq!(
        reader.view.selected_text().as_deref(),
        Some("Syna\nJump\nCafé")
    );
}

#[test]
fn overlay_survives_tile_arrival_and_undo_removes_its_pixels() {
    let mut reader = reading(100.);
    reader
        .view
        .annotate(
            &mut reader.ui,
            Annotation {
                page: 0,
                bounds: [70., 25., 100., 60.],
                kind: Mark::Rectangle,
                comment: String::new(),
            },
        )
        .unwrap();
    let mut runner = Runner::new(Hosted::new(reader));
    for step in parse("viewport 240 120 scale=2\nmagnify 120 60 2").unwrap() {
        runner.step(&step).unwrap();
    }
    let before = runner.capture().unwrap().image;
    // The top-left stroke center at (71,26) lies at (62,12) after 2x zoom
    // around the view center, with a (20,10) logical layout offset.
    let start = (24 * 480 + 124) * 4;
    assert_eq!(&before.data_as_u8_slice()[start..][..4], &[255, 0, 0, 255]);
    runner.step(&parse("key \"Meta+z\"").unwrap()[0]).unwrap();
    let after = runner.capture().unwrap().image;
    assert_eq!(&after.data_as_u8_slice()[start..][..4], &[255; 4]);
}
