use {
    syna_theme::{Colors, Theme},
    syna_world::{Component, Local, Property, PropertyRegistry, Source, World},
};

#[test]
fn scope_changes_follow_the_tree_and_keep_independent_overrides() {
    let mut world = World::new();
    let panel = world.spawn();
    let other = world.spawn();
    let label = world.spawn();
    world.attach(panel, label).unwrap();
    world.set(panel, Theme::TEXT, Colors::LIGHT.text).unwrap();
    world.set(other, Theme::TEXT, 123).unwrap();
    world.set_theme(Theme::SCALE, Some(1.25)).unwrap();
    Colors::DARK.apply(&mut world).unwrap();
    assert_eq!(
        Colors::resolve(&world, label),
        Colors {
            text: Colors::LIGHT.text,
            ..Colors::DARK
        }
    );
    world.reset(label, Theme::TEXT).unwrap();
    assert_eq!(Colors::resolve(&world, label), Colors::DARK);
    world.clear(label, Theme::TEXT).unwrap();
    assert_eq!(
        world.resolve(label, Theme::TEXT).unwrap().source,
        Source::Local(panel)
    );
    world.reparent(label, Some(other), None).unwrap();
    assert_eq!(Colors::resolve(&world, label).text, 123);
    for invalid in [0., -1., f32::NAN, f32::INFINITY, f32::MAX] {
        assert!(world.set_theme(Theme::SCALE, Some(invalid)).is_err());
    }
    assert_eq!(world.resolve(label, Theme::SCALE).unwrap().value, 1.25);
}

#[derive(Default, Clone)]
struct Chart {
    line: Local<u32>,
}

impl Component for Chart {
    fn register_properties(registry: &mut PropertyRegistry<Self>) {
        registry.register(LINE);
    }
}

const LINE: &Property<Chart, u32> = &Property {
    name: "line",
    read: |chart| &chart.line,
    write: |chart| &mut chart.line,
    inherit: true,
    default: Some(|| 7),
    equal: PartialEq::eq,
    validate: |_| true,
    affects: 0,
};

#[test]
fn custom_control_respects_pending_and_committed_bindings_literals_and_reset() {
    let mut world = World::new();
    let chart = world.spawn();
    world.set_style(chart, LINE, 1).unwrap();
    world.bind(chart, LINE, |_| Ok(2)).unwrap();
    world.set_style(chart, LINE, 3).unwrap();
    world.commit().unwrap();
    world.set_style(chart, LINE, 4).unwrap();
    assert_eq!(world.resolve(chart, LINE).unwrap().value, 2);
    world.set(chart, LINE, 2).unwrap();
    world.set_style(chart, LINE, 5).unwrap();
    assert_eq!(world.resolve(chart, LINE).unwrap().value, 2);
    world.reset(chart, LINE).unwrap();
    world.set_style(chart, LINE, 6).unwrap();
    assert_eq!(world.resolve(chart, LINE).unwrap().value, 7);
    world.clear(chart, LINE).unwrap();
    world.set_style(chart, LINE, 8).unwrap();
    assert_eq!(
        world.resolve(chart, LINE).unwrap().source,
        Source::Styled(chart)
    );
}
