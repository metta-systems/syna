mod common;
use {
    common::fixture,
    core::time::Duration,
    std::sync::mpsc::{self, Receiver},
    syna_core::{Attached, Rect, Size},
    syna_extract::Extractor,
    syna_host::{Application, Event, Frame, HostContext},
    syna_host_headless::{Hosted, Runner, parse},
    syna_input::{Button, PointerChange},
    syna_layout_absolute::{Absolute, AbsolutePlacement},
    syna_messaging::Handler,
    syna_pdf_view::{PdfAction, PdfView, Zoom},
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

    fn event(&mut self, event: Event, _: &mut HostContext<'_>) {
        self.view.input(&mut self.ui, &event).unwrap();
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
