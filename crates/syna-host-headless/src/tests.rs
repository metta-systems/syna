use {
    super::*,
    syna_a11y::{Node, Subtree},
    syna_core::Entity,
};

struct Fixture {
    ui: Ui,
    owner: Entity,
    extractor: Extractor,
    changed: bool,
    diverge: bool,
    samples: Vec<(Duration, syna_host::Event)>,
    frames: usize,
}

impl Fixture {
    fn new(diverge: bool) -> Self {
        let mut ui = Ui::default();
        let owner = ui.world.spawn();
        Self {
            ui,
            owner,
            extractor: Extractor::default(),
            changed: false,
            diverge,
            samples: vec![],
            frames: 0,
        }
    }
}

impl HeadlessApp for Fixture {
    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn input(&mut self, event: Event<'_>, at: Duration) -> Result<(), String> {
        if matches!(event, Event::Key("Enter")) {
            self.changed = true
        }
        dispatch_input(event, |input| self.samples.push((at, input)))
    }

    fn frame(&mut self, _: Size, _: Duration) -> Frame<'_> {
        self.frames += 1;
        Frame {
            extractor: &mut self.extractor,
            transaction: None,
            next_deadline: None,
        }
    }

    fn semantics(&self, window: &mut Window) {
        let key = NodeId(if self.changed { 2 } else { 1 });
        let mut node = Node::new(Role::Button);
        node.set_label(if self.changed && self.diverge {
            "Wrong"
        } else {
            "Run"
        });
        window.compose(
            "Run",
            [Subtree {
                owner: self.owner,
                root: key,
                nodes: vec![(key, node)],
                revision: None,
                focus: Some(key),
            }],
        );
    }
}

#[test]
fn rejects_bad_input_before_dispatch() {
    for source in [
        "",
        "advance -1",
        "key",
        "viewport 12 12 foo=1",
        "tap 1 2 3",
        "text hi {}",
        "click 0",
        "advance 1.5",
        "pointer touch 7 move 0 0 width=2",
        "pointer pen 7 down 0 0 pressure=1.1",
        "pointer pen 7 down 0 0 tilt-x=10",
        "pointer mouse 7 move 0 0 pressure=0.1",
        "pointer touch -1 up 0 0",
        "pointer pen 1 move 0 0 twist=360",
        "pointer pen 1 move 0 0 pressure=0 pressure=1",
        "pointer pen 1 move { sample 4 2 3; sample 1 4 5; }",
        "pointer pen 1 down { sample 0 1 2; }",
        "pointer pen 1 move {}",
    ] {
        assert!(parse(source).is_err(), "{source}");
    }
    let mut runner = Runner::new(Fixture::new(false));
    for source in [
        "advance 1",
        "viewport 0 42",
        "viewport 20 30 scale=-1",
        "viewport 9000 9000",
    ] {
        assert!(runner.step(&parse(source).unwrap()[0]).is_err());
    }
    assert_eq!(runner.now(), Duration::ZERO);
}

#[test]
fn stale_and_ambiguous_targets_are_rejected() {
    let mut runner = Runner::new(Fixture::new(false));
    runner.step(&parse("viewport 32 32").unwrap()[0]).unwrap();
    assert!(
        runner
            .resolve(&Target::Name("Run".into()))
            .unwrap_err()
            .contains("ambiguous")
    );
    let target = Target::Id(runner.window().focus());
    runner.step(&Step::Key("Enter".into())).unwrap();
    assert!(
        runner
            .step(&Step::Action(target, Action::Click))
            .unwrap_err()
            .contains("stale")
    );
    assert!(runner.resolve(&Target::Name("absent".into())).is_err());
}

#[test]
fn lockstep_stops_at_the_first_different_action() {
    let steps = parse("viewport 32 32; advance 20; key Enter; expect-text missing").unwrap();
    let mut second = false;
    let error = verify(
        || {
            let app = Fixture::new(second);
            second = true;
            app
        },
        &steps,
        None,
    )
    .unwrap_err();
    assert!(
        error.contains("step 3 at 20ms") && error.contains("label") && error.contains("Wrong"),
        "{error}"
    );
    let error = verify(|| Fixture::new(false), &steps, None).unwrap_err();
    assert!(
        error.contains("step 4 at 20ms") && error.contains("missing"),
        "{error}"
    );
}

#[test]
fn captures_are_repeatable_and_report_the_first_changed_pixel() {
    let mut runner = Runner::new(Fixture::new(false));
    runner
        .step(&parse("viewport 32 16 scale=1.5").unwrap()[0])
        .unwrap();
    let expected = runner.capture().unwrap();
    let mut observed = runner.capture().unwrap();
    expected.compare(&observed).unwrap();
    assert_eq!((observed.image.width(), observed.image.height()), (48, 24));
    observed.image.data_as_u8_slice_mut()[4 * (48 + 2) + 1] ^= 1;
    let error = expected.compare(&observed).unwrap_err();
    assert!(error.contains("pixel (2, 1) channel 1"), "{error}");
    expected.compare(&runner.capture().unwrap()).unwrap();
}

#[test]
fn historical_samples_keep_axes_identity_and_time_with_one_frame_per_batch() {
    use syna_input::{Button, PenTool};
    let mut runner = Runner::new(Fixture::new(false));
    let steps=parse(r#"
        viewport 200 300 scale=2
        pointer pen 9 down 10 20 pressure=0
        pointer touch 4 down 30 40 width=12.5 height=9
        pointer pen 9 move {
            sample 2 10 20 pressure=0.25
            sample 4 10 20 pressure=0.75 tool=eraser tilt-x=-30 tilt-y=55 twist=40 tangential-pressure=-0.2 distance=0 width=2 height=3
        }
        pointer touch 4 cancel 30 40
        pointer pen 9 up 10 20
    "#).unwrap();
    for step in &steps {
        runner.step(step).unwrap();
    }
    let app = runner.app();
    assert_eq!(app.frames, steps.len());
    assert_eq!(runner.now(), Duration::from_millis(4));
    let samples = app
        .samples
        .iter()
        .map(|(at, input)| {
            let syna_host::Event::Pointer {
                id,
                kind,
                position,
                change,
                ..
            } = input
            else {
                panic!()
            };
            (at.as_millis(), *id, *kind, *position, *change)
        })
        .collect::<Vec<_>>();
    assert_eq!(samples.len(), 6);
    assert_eq!(samples[0].2.pressure(), Some(0.));
    assert_eq!(samples[1].2.contact(), Some([12.5, 9.]));
    assert_eq!(samples[2].2.pressure(), Some(0.25));
    assert_eq!(samples[2].0, 2);
    assert_eq!(samples[3].0, 4);
    assert_eq!(samples[3].1, 9);
    assert_eq!(samples[3].3, [10., 20.]);
    let PointerKind::Pen(pen) = samples[3].2 else {
        panic!()
    };
    assert_eq!(pen.tool, PenTool::Eraser);
    assert_eq!(pen.pressure, Some(0.75));
    assert_eq!(pen.tilt, Some([-30., 55.]));
    assert_eq!(pen.twist, Some(40.));
    assert_eq!(pen.tangential_pressure, Some(-0.2));
    assert_eq!(pen.distance, Some(0.));
    assert_eq!(pen.contact, Some([2., 3.]));
    assert_eq!(samples[4].4, PointerChange::Cancel);
    assert_eq!(samples[5].4, PointerChange::Up(Button::Primary));
    assert_eq!(samples[5].2.pressure(), None);
}
