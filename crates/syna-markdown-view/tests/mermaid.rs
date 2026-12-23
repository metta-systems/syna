use {
    core::time::Duration,
    std::{sync::Arc, time::Instant},
    syna_a11y::Role,
    syna_extract::Extractor,
    syna_layout::{Rect, Size},
    syna_markdown::Kind,
    syna_markdown_view::MarkdownView,
    syna_scene::Paint,
    syna_text::Text,
    syna_theme::Colors,
    syna_widgets::Ui,
};

const SOURCE: &str = "~~~Mermaid extra\nflowchart LR\naccTitle: Delivery\naccDescr: From A to B\nA --> B\n~~~\n\nAfter";

fn reader(source: &str) -> (Ui, MarkdownView, Extractor) {
    let mut ui = Ui::default();
    ui.layout.set_text(
        Text::new([Arc::<[u8]>::from(dejavu::sans::regular())], 1024 * 1024).unwrap(),
        1.,
    );
    let root = ui.row();
    let view = MarkdownView::mount(&mut ui, root, source.into());
    (ui, view, Extractor::default())
}

fn frame(ui: &mut Ui, view: &mut MarkdownView, extractor: &mut Extractor, width: f32) -> bool {
    let size = Size {
        width,
        height: 600.,
    };
    view.resize(ui, size);
    view.update(ui).unwrap();
    let stats = ui
        .update(
            Rect {
                size,
                ..Default::default()
            },
            Duration::ZERO,
        )
        .unwrap();
    extractor
        .extract(&ui.world, &ui.layout, &stats)
        .unwrap()
        .is_some()
}

fn layers(extractor: &Extractor) -> usize {
    extractor
        .scene()
        .items()
        .iter()
        .filter(|item| matches!(item.visual.paint, Paint::Layer(_)))
        .count()
}

#[test]
fn diagram_resizes_recolors_and_round_trips_through_source() {
    let (mut ui, mut view, mut extractor) = reader(SOURCE);
    frame(&mut ui, &mut view, &mut extractor, 640.);
    assert_eq!(view.document().blocks[0].kind, Kind::Mermaid);
    assert!(layers(&extractor) > 0);
    assert!(extractor.scene().items().iter().any(|item| matches!(
        item.visual.paint,
        Paint::Layer(_)
    ) && item.clip.size.height > 0.
        && item.bounds.size.height > 0.));
    assert!(
        view.accessibility(&ui)
            .nodes
            .iter()
            .any(|(_, node)| node.role == Role::Label
                && node.value.as_deref() == Some("Delivery. From A to B"))
    );
    let height = view.list().row_offset(1);
    assert!(!frame(&mut ui, &mut view, &mut extractor, 640.));
    frame(&mut ui, &mut view, &mut extractor, 120.);
    assert!(view.list().row_offset(1) < height);
    Colors::DARK.apply(&mut ui.world).unwrap();
    frame(&mut ui, &mut view, &mut extractor, 120.);
    assert!(extractor.scene().items().iter().any(|item| matches!(
        item.visual.paint,
        Paint::Glyphs { .. }
    ) && item.visual.color
        == Colors::DARK.text
        && item.bounds.y < view.list().row_offset(1) as f32));
    view.set_editing(&mut ui, true);
    frame(&mut ui, &mut view, &mut extractor, 640.);
    assert_eq!(layers(&extractor), 0);
    assert!(view.document().blocks[0].text.starts_with("~~~Mermaid"));
    view.set_editing(&mut ui, false);
    frame(&mut ui, &mut view, &mut extractor, 640.);
    assert!(layers(&extractor) > 0);
    assert_eq!(view.source().to_string(), SOURCE);
}

#[test]
fn changing_only_the_fence_language_retires_the_drawing_and_invalid_input_stays_readable() {
    let (mut ui, mut view, mut extractor) = reader(SOURCE);
    frame(&mut ui, &mut view, &mut extractor, 640.);
    view.replace(&mut ui, SOURCE.replace("Mermaid", "text"));
    frame(&mut ui, &mut view, &mut extractor, 640.);
    assert_eq!(layers(&extractor), 0);
    view.replace(&mut ui, "```mermaid\nunknown-diagram\n```".into());
    frame(&mut ui, &mut view, &mut extractor, 640.);
    assert_eq!(layers(&extractor), 0);
    assert!(view.accessibility(&ui).nodes.iter().any(|(_, node)| {
        node.value
            .as_deref()
            .is_some_and(|value| value.contains("unknown-diagram"))
    }));
}

#[test]
#[ignore = "manual timing of layout and extraction"]
fn retained_frames() {
    let (mut ui, mut view, mut extractor) = reader(SOURCE);
    let start = Instant::now();
    frame(&mut ui, &mut view, &mut extractor, 640.);
    let first = start.elapsed();
    let start = Instant::now();
    for _ in 0..1000 {
        assert!(!frame(&mut ui, &mut view, &mut extractor, 640.));
    }
    eprintln!(
        "first frame {first:?}, mean retained {:?}",
        start.elapsed() / 1000
    );
}
