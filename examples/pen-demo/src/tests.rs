use {
    super::*,
    syna::{
        host::{MemoryClipboard, Viewport, Window},
        scene::Scene,
    },
};

#[test]
fn stationary_pressure_eraser_and_independent_touch_cancel() {
    let mut window = Window::new(Pad::new(), || {});
    let mut clipboard = MemoryClipboard::default();
    window.event(
        Event::Viewport(Viewport {
            size: Size {
                width: 640.,
                height: 400.,
            },
            scale: 1.,
        }),
        Duration::ZERO,
        &mut clipboard,
    );
    window.frame(Duration::ZERO, &mut clipboard);
    let sample = |id, kind, change| Event::Pointer {
        id,
        kind,
        change,
        position: [80., 180.],
        modifiers: Default::default(),
    };
    let pen = |tool, pressure| {
        PointerKind::Pen(PenData {
            tool,
            pressure: Some(pressure),
            ..Default::default()
        })
    };
    let down = PointerChange::Down(PointerButton::Primary);
    let touch = PointerKind::Touch {
        pressure: None,
        contact: None,
    };
    for (index, event) in [
        sample(9, pen(PenTool::Pen, 0.), down),
        sample(2, touch, down),
        sample(9, pen(PenTool::Pen, 1.), PointerChange::Move),
        sample(2, touch, PointerChange::Cancel),
    ]
    .into_iter()
    .enumerate()
    {
        window.event(
            event,
            Duration::from_millis(index as u64 + 1),
            &mut clipboard,
        );
    }
    let pad = &window.app;
    assert!(pad.replay.is_none());
    assert_eq!(pad.strokes.len(), 1);
    assert!(pad.strokes.contains_key(&9));
    assert!(matches!(
        pad.ink.first(),
        Some(Layer::Fill {
            shape: Shape::Rounded { radius: 1., .. },
            ..
        })
    ));
    assert!(matches!(
        pad.ink.last(),
        Some(Layer::Fill {
            shape: Shape::Rounded { radius: 13., .. },
            ..
        })
    ));
    window.event(
        sample(
            9,
            pen(PenTool::Pen, 0.),
            PointerChange::Up(PointerButton::Primary),
        ),
        Duration::from_millis(5),
        &mut clipboard,
    );
    window.event(
        sample(9, pen(PenTool::Eraser, 1.), down),
        Duration::from_millis(6),
        &mut clipboard,
    );
    assert!(matches!(
        window.app.ink.last(),
        Some(Layer::Fill {
            brush: Brush::Solid(PAPER),
            ..
        })
    ));
    window.event(
        Event::Focus(false),
        Duration::from_millis(7),
        &mut clipboard,
    );
    assert!(window.app.strokes.is_empty());
    assert!(window.app.ui.input().capture(9).is_none());
}

#[test]
fn replay_draws_variable_ink_and_releases_capture() {
    let mut window = Window::new(Pad::new(), || {});
    let mut clipboard = MemoryClipboard::default();
    let size = Size {
        width: 640.,
        height: 400.,
    };
    window.event(
        Event::Viewport(Viewport { size, scale: 1. }),
        Duration::ZERO,
        &mut clipboard,
    );
    let mut scene = Scene::default();
    for step in 0..=STEPS + 1 {
        let frame = window.frame(Duration::from_millis(u64::from(step) * 16), &mut clipboard);
        if let Some(transaction) = frame.transaction {
            scene.apply(&transaction).unwrap();
        }
    }
    let pad = &window.app;
    assert!(pad.replay.is_none());
    assert_eq!(pad.ink.len(), STEPS as usize + 1);
    assert!(pad.strokes.is_empty());
    assert_eq!(pad.ui.input().capture(REPLAY_ID), None);
    assert!(
        pad.ink
            .iter()
            .any(|layer| matches!(layer,Layer::Stroke{width,..} if *width>25.))
    );
    let pixels = syna::render::cpu_frame(&scene, 640, 400);
    let teal = pixels
        .data_as_u8_slice()
        .as_chunks::<4>()
        .0
        .iter()
        .skip(640 * 104)
        .filter(|pixel| **pixel == [21, 95, 104, 255])
        .count();
    assert!(teal > 2000, "expected visible ink, found {teal} pixels");
}

#[test]
fn headless_ink_script_keeps_each_sample_and_releases_both_contacts() {
    use syna::headless::{Hosted, Runner, parse};
    let mut runner = Runner::new(Hosted::new(Pad::new()));
    for step in parse(include_str!("../ink.kdl")).unwrap() {
        runner.step(&step).unwrap();
    }
    let pad = &runner.app().window.app;
    assert_eq!(runner.now(), Duration::from_millis(8));
    assert_eq!(pad.ink.len(), 7);
    assert!(matches!(pad.ink[3], Layer::Fill { .. }));
    assert!(pad.strokes.is_empty());
    assert_eq!(pad.ui.input().capture(7), None);
    assert_eq!(pad.ui.input().capture(8), None);
}
