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
        }
    }
}

impl HeadlessApp for Fixture {
    fn ui(&self) -> &Ui {
        &self.ui
    }

    fn input(&mut self, event: Event<'_>, _: Duration) -> Result<(), String> {
        if matches!(event, Event::Key("Enter")) {
            self.changed = true
        }
        Ok(())
    }

    fn frame(&mut self, _: Size, _: Duration) -> Frame<'_> {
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
