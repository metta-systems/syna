use {
    core::time::Duration,
    lopdf::{Document, Stream, dictionary},
    std::sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    syna_pdf_view::{PdfViewport, Viewport},
};

fn fixture(pages: &[(i32, i32)], color: &str) -> Vec<u8> {
    let mut pdf = Document::with_version("1.7");
    let root = pdf.new_object_id();
    let contents = pdf.add_object(Stream::new(
        dictionary! {},
        format!("{color} rg 0 0 10000 10000 re f").into_bytes(),
    ));
    let mut children = Vec::<lopdf::Object>::new();
    for &(width, height) in pages {
        let page = pdf.add_object(dictionary! {
            "Type"=>"Page","Parent"=>root,"Contents"=>contents,
            "MediaBox"=>vec![0.into(),0.into(),width.into(),height.into()],
        });
        children.push(page.into());
    }
    pdf.set_object(
        root,
        dictionary! {"Type"=>"Pages","Count"=>children.len() as i64,"Kids"=>children},
    );
    let catalog = pdf.add_object(dictionary! {"Type"=>"Catalog","Pages"=>root});
    pdf.trailer.set("Root", catalog);
    let mut bytes = Vec::new();
    pdf.save_to(&mut bytes).unwrap();
    bytes
}

const PREVIEW_BYTES: usize = 256 * 256 * 4;
const TILE_BYTES: usize = 512 * 512 * 4;

fn viewport(budget: usize) -> (PdfViewport, Receiver<()>) {
    let (wake, receiver) = mpsc::channel();
    let owner = std::thread::current().id();
    let mut viewport = PdfViewport::new(budget, move || {
        assert_ne!(std::thread::current().id(), owner);
        let _ = wake.send(());
    })
    .unwrap();
    viewport
        .update(Viewport {
            origin: [0., 0.],
            extent: [512, 512],
            scale: 1.,
        })
        .unwrap();
    (viewport, receiver)
}

fn next(view: &mut PdfViewport, wakes: &Receiver<()>) -> bool {
    wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    view.poll().unwrap()
}

fn drain(view: &mut PdfViewport, wakes: &Receiver<()>) -> usize {
    let mut count = 0;
    while view.busy() {
        next(view, wakes);
        count += 1;
        assert!(count < 32, "unexpected queue growth");
    }
    count
}

#[test]
fn rapid_zoom_keeps_preview_and_retires_stale_tiles() {
    let (mut view, wakes) = viewport(PREVIEW_BYTES + TILE_BYTES);
    view.open(fixture(&[(1024, 1024)], "1 0 0")).unwrap();
    assert!(next(&mut view, &wakes));
    assert!(next(&mut view, &wakes));
    let mut preview = None;
    view.visit(|layer| preview = Some(layer.bitmap.clone()));
    let preview = preview.unwrap();
    for step in 1..=100 {
        view.update(Viewport {
            origin: [512., 0.],
            extent: [512, 512],
            scale: 1. + step as f32 / 100.,
        })
        .unwrap();
    }
    assert!(!next(&mut view, &wakes));
    assert_eq!(view.cached_bytes(), PREVIEW_BYTES);
    assert_eq!(drain(&mut view, &wakes), 1);
    let mut layers = Vec::new();
    view.visit(|layer| {
        if layer.preview {
            assert!(Arc::ptr_eq(&preview.pixels, &layer.bitmap.pixels));
        }
        layers.push((layer.preview, layer.position, layer.size));
    });
    assert_eq!(
        layers,
        [
            (true, [-512., 0.], [2048, 2048]),
            (false, [0., 0.], [512, 512])
        ]
    );
    assert_eq!(view.cached_bytes(), PREVIEW_BYTES + TILE_BYTES);
}

#[test]
fn only_neighbors_are_prefetched_and_no_offscreen_layers_are_published() {
    let budget = 3 * PREVIEW_BYTES + TILE_BYTES;
    let (mut view, wakes) = viewport(budget);
    view.open(fixture(&[(512, 512); 1000], "0 0 1")).unwrap();
    next(&mut view, &wakes);
    assert_eq!(view.page_top(500), Some(524. * 500.));
    view.update(Viewport {
        origin: [0., 524. * 500.],
        extent: [512, 512],
        scale: 1.,
    })
    .unwrap();
    assert_eq!(drain(&mut view, &wakes), 5); // retired page zero, visible pair and two previews
    assert_eq!(view.cached_bytes(), budget);
    let mut pages = Vec::new();
    view.visit(|layer| pages.push(layer.page));
    assert_eq!(pages, [500, 500]);
    view.update(Viewport {
        origin: [0., 524. * 501.],
        extent: [512, 512],
        scale: 1.,
    })
    .unwrap();
    let mut ready = Vec::new();
    view.visit(|layer| ready.push((layer.page, layer.preview)));
    assert_eq!(ready, [(501, true)]);
    assert_eq!(drain(&mut view, &wakes), 2);
    assert_eq!(view.cached_bytes(), budget);
}

#[test]
fn mixed_pages_use_clipped_edge_tiles_and_centered_coordinates() {
    let (mut view, wakes) = viewport(8 * TILE_BYTES);
    view.open(fixture(&[(700, 600), (400, 300)], "0 0 1"))
        .unwrap();
    view.update(Viewport {
        origin: [510., 580.],
        extent: [200, 150],
        scale: 1.,
    })
    .unwrap();
    drain(&mut view, &wakes);
    assert_eq!(view.dimensions(), Some([700., 912.]));
    let mut details = Vec::new();
    view.visit(|layer| {
        if !layer.preview {
            details.push((layer.page, layer.position, layer.size));
        }
    });
    assert_eq!(
        details,
        [
            (0, [-510., -68.], [512, 88]),
            (0, [2., -68.], [188, 88]),
            (1, [-360., 32.], [400, 300])
        ]
    );
}

#[test]
fn cancellation_and_replacement_discard_waiting_pixels() {
    let (mut view, wakes) = viewport(4 * TILE_BYTES);
    view.open(fixture(&[(512, 512)], "1 0 0")).unwrap();
    next(&mut view, &wakes);
    view.update(Viewport {
        origin: [0., 0.],
        extent: [0, 0],
        scale: 1.,
    })
    .unwrap();
    assert!(!next(&mut view, &wakes));
    assert!(!view.busy());
    assert_eq!(view.cached_bytes(), 0);
    view.update(Viewport {
        origin: [0., 0.],
        extent: [512, 512],
        scale: 1.,
    })
    .unwrap();
    wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    view.open(vec![]).unwrap();
    view.open(fixture(&[(512, 512)], "0 0 1")).unwrap();
    assert!(!view.poll().unwrap());
    assert!(view.sizes().is_empty());
    assert_eq!(drain(&mut view, &wakes), 3);
    view.visit(|layer| assert_eq!(&layer.bitmap.pixels[..4], &[0, 0, 255, 255]));
}

#[test]
fn failed_open_recovers_and_small_budget_keeps_preview_without_spinning() {
    let (mut view, wakes) = viewport(PREVIEW_BYTES);
    view.open(vec![]).unwrap();
    wakes.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(view.poll().is_err());
    view.open(fixture(&[(512, 512)], "0 0 1")).unwrap();
    assert_eq!(drain(&mut view, &wakes), 2);
    assert_eq!(view.cached_bytes(), PREVIEW_BYTES);
    assert!(
        view.update(Viewport {
            origin: [0., 0.],
            extent: [512, 512],
            scale: f32::NAN
        })
        .is_err()
    );
    view.visit(|layer| assert!(layer.preview));
    assert!(!view.busy());
}

#[test]
fn extreme_zoom_renders_only_one_tile_even_beyond_whole_page_limits() {
    let (mut view, wakes) = viewport(PREVIEW_BYTES + TILE_BYTES);
    view.open(fixture(&[(1024, 1024)], "1 0 0")).unwrap();
    view.update(Viewport {
        origin: [70000., 70000.],
        extent: [20, 20],
        scale: 128.,
    })
    .unwrap();
    assert_eq!(drain(&mut view, &wakes), 3);
    let mut count = 0;
    view.visit(|layer| {
        count += 1;
        if !layer.preview {
            assert_eq!(layer.size, [512, 512]);
            assert_eq!(&layer.bitmap.pixels[..4], &[255, 0, 0, 255]);
        }
    });
    assert_eq!(count, 2);
    assert_eq!(view.cached_bytes(), PREVIEW_BYTES + TILE_BYTES);
}

#[test]
fn thin_neighbor_cannot_block_a_visible_page() {
    let (mut view, wakes) = viewport(2 * TILE_BYTES);
    view.open(fixture(&[(512, 512), (1, 1024)], "1 0 0"))
        .unwrap();
    assert_eq!(drain(&mut view, &wakes), 4);
    assert_eq!(view.cached_bytes(), TILE_BYTES + PREVIEW_BYTES + 256 * 4);
}
