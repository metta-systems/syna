//! Full recomputation for the phase 4 fixture. Read only the logical tree,
//! current components and supplied dimensions, independent of dirty flags.

use core::time::Duration;
use syna_core::{
    Entity, FrameStats, Label, Layout, Rect, Size, TextStyle, VirtualList, World, passes,
};

#[derive(Debug, PartialEq)]
struct LabelOutput {
    entity: Entity,
    bounds: Rect,
    clip: Rect,
    hit: Option<Rect>,
    accessible_name: String,
    color: u32,
}

struct Row {
    bounds: Rect,
    content: LabelOutput,
    panel: LabelOutput,
}

fn measure_label(world: &World, entity: Entity, clip: Rect, scroll: f32) -> LabelOutput {
    let text = world.get::<Label>(entity).unwrap().text();
    let font_size = world.resolve(entity, TextStyle::SIZE).unwrap().value;
    // Fixture metrics: one unwrapped line with a half-em advance per character.
    let size = Size {
        width: text.chars().count() as f32 * font_size / 2.0,
        height: font_size,
    };
    let bounds = Rect {
        x: clip.x - scroll,
        y: clip.y,
        size,
    };
    let visible_width = (size.width - scroll).min(clip.size.width);
    let visible_height = size.height.min(clip.size.height);
    let hit = (visible_width > 0.0 && visible_height > 0.0).then_some(Rect {
        x: clip.x,
        y: clip.y,
        size: Size {
            width: visible_width,
            height: visible_height,
        },
    });
    LabelOutput {
        entity,
        bounds,
        clip,
        hit,
        accessible_name: text.to_owned(),
        color: world.resolve(entity, TextStyle::COLOR).unwrap().value,
    }
}

/// A horizontal row reserves the viewport's width first. The adjacent panel
/// takes the remainder. Both children receive the row's height.
fn rebuild(world: &World, row: Entity, bounds: Rect, viewport_width: f32, scroll: f32) -> Row {
    let mut children = world.children(row);
    let viewport = children.next().unwrap();
    let panel = children.next().unwrap();
    let label = world.children(viewport).next().unwrap();
    let width = viewport_width.min(bounds.size.width);
    let viewport_clip = Rect {
        size: Size {
            width,
            ..bounds.size
        },
        ..bounds
    };
    let panel_clip = Rect {
        x: bounds.x + width,
        size: Size {
            width: bounds.size.width - width,
            ..bounds.size
        },
        ..bounds
    };
    Row {
        bounds,
        content: measure_label(world, label, viewport_clip, scroll),
        panel: measure_label(world, panel, panel_clip, 0.0),
    }
}

#[test]
fn reference_clips_scrolled_content_and_preserves_the_adjacent_panel() {
    let mut world = World::new();
    let [row, viewport, label, panel] = core::array::from_fn(|_| world.spawn());
    world.attach(row, viewport).unwrap();
    world.attach(row, panel).unwrap();
    world.attach(viewport, label).unwrap();
    world.set(row, TextStyle::SIZE, 16.0).unwrap();
    world.insert(label, Label::new("One")).unwrap();
    world.insert(panel, Label::new("Tools")).unwrap();
    let bounds = Rect {
        x: 10.0,
        y: 5.0,
        size: Size {
            width: 120.0,
            height: 20.0,
        },
    };
    let initial = rebuild(&world, row, bounds, 48.0, 0.0);
    assert_eq!(initial.content.hit.unwrap().size.width, 24.0);
    assert_eq!(initial.panel.bounds.x, 58.0);

    world.insert(label, Label::new("Count: 1")).unwrap();
    world.set(viewport, TextStyle::SIZE, 24.0).unwrap();
    let edited = rebuild(&world, row, bounds, 48.0, 12.0);
    assert_eq!(edited.bounds, initial.bounds);
    assert_eq!(edited.panel, initial.panel);
    assert_eq!(edited.content.accessible_name, "Count: 1");
    assert_eq!(edited.content.bounds.x, -2.0);
    assert_eq!(edited.content.bounds.size.width, 96.0);
    assert_eq!(edited.content.hit, Some(edited.content.clip));

    let hidden = rebuild(&world, row, bounds, 48.0, 96.0);
    assert_eq!(hidden.content.hit, None);
    assert_eq!(hidden.content.accessible_name, "Count: 1");
    let narrow = rebuild(
        &world,
        row,
        Rect {
            size: Size {
                width: 40.0,
                ..bounds.size
            },
            ..bounds
        },
        48.0,
        0.0,
    );
    assert_eq!(narrow.content.clip.size.width, 40.0);
    assert_eq!(narrow.panel.hit, None);
}

fn check(layout: &Layout, reference: Row) {
    for expected in [reference.content, reference.panel] {
        let actual = layout.label(expected.entity).unwrap();
        assert_eq!(actual.bounds, expected.bounds);
        assert_eq!(actual.clip, expected.clip);
        assert_eq!(actual.hit, expected.hit);
        assert_eq!(actual.accessible_name, expected.accessible_name);
        assert_eq!(actual.color, expected.color);
    }
}

fn replay() -> Vec<FrameStats> {
    let mut world = World::new();
    let mut layout = Layout::default();
    let [row, viewport, label, panel] = core::array::from_fn(|_| world.spawn());
    world.attach(row, viewport).unwrap();
    world.attach(viewport, label).unwrap();
    world.attach(row, panel).unwrap();
    world.set(row, TextStyle::SIZE, 16.0).unwrap();
    world.insert(label, Label::new("One")).unwrap();
    world.insert(panel, Label::new("Tools")).unwrap();
    let viewport_size = Size {
        width: 48.0,
        height: 20.0,
    };
    let mut bounds = Rect {
        x: 10.0,
        y: 5.0,
        size: Size {
            width: 120.0,
            height: 20.0,
        },
    };
    layout.viewport(viewport, viewport_size, 0.0);
    let mut frames = vec![layout.update(&mut world, bounds, Duration::ZERO).unwrap()];
    check(&layout, rebuild(&world, row, bounds, 48.0, 0.0));

    world.insert(label, Label::new("Count: 1")).unwrap();
    let edited = layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    assert_eq!(edited.arranged, 2);
    assert_eq!(edited.changed, [label]);
    frames.push(edited);
    check(&layout, rebuild(&world, row, bounds, 48.0, 0.0));

    world.set(label, Label::TEXT, "Count: 1".into()).unwrap();
    assert_eq!(
        layout.update(&mut world, bounds, Duration::ZERO).unwrap(),
        FrameStats::default()
    );
    world.set(viewport, TextStyle::SIZE, 24.0).unwrap();
    world.set(row, TextStyle::COLOR, 0xff00ffff).unwrap();
    layout.viewport(viewport, viewport_size, 12.0);
    frames.push(layout.update(&mut world, bounds, Duration::ZERO).unwrap());
    check(&layout, rebuild(&world, row, bounds, 48.0, 12.0));

    layout.viewport(viewport, viewport_size, 96.0);
    let scrolled = layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    assert_eq!(scrolled.measured, 0);
    assert_eq!(scrolled.cache_hits, 2);
    check(&layout, rebuild(&world, row, bounds, 48.0, 96.0));
    frames.push(scrolled);
    bounds.size.width = 40.0;
    layout.viewport(viewport, viewport_size, 0.0);
    frames.push(layout.update(&mut world, bounds, Duration::ZERO).unwrap());
    check(&layout, rebuild(&world, row, bounds, 48.0, 0.0));

    let deadline = Duration::from_millis(16);
    layout.repaint_at(label, deadline);
    let waiting = layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    assert_eq!(waiting.next_deadline, Some(deadline));
    assert_eq!(waiting.passes, [0; 7]);
    frames.push(waiting);
    let tick = layout.update(&mut world, bounds, deadline).unwrap();
    assert_eq!(tick.next_deadline, None);
    assert_eq!(tick.passes[passes::PAINT.trailing_zeros() as usize], 1);
    assert_eq!(tick.changed, [label]);
    frames.push(tick);
    frames
}

#[test]
fn incremental_updates_match_full_rebuild_and_replay_deterministically() {
    assert_eq!(replay(), replay());
}

#[test]
fn moving_a_label_updates_both_branches_and_recycling_clears_old_output() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let [left, right, label, sibling] = core::array::from_fn(|_| world.spawn());
    world.attach(left, label).unwrap();
    world.attach(left, sibling).unwrap();
    world.insert(label, Label::new("old")).unwrap();
    world.insert(sibling, Label::new("next")).unwrap();
    let bounds = Rect {
        size: Size {
            width: 120.0,
            height: 20.0,
        },
        ..Rect::default()
    };
    layout.viewport(
        right,
        Size {
            width: 40.0,
            height: 20.0,
        },
        0.0,
    );
    layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    assert!(layout.label(sibling).unwrap().bounds.x > 0.0);
    world.attach(right, label).unwrap();
    layout.update(&mut world, bounds, Duration::ZERO).unwrap();
    assert_eq!(layout.label(sibling).unwrap().bounds.x, 0.0);
    assert_eq!(layout.label(label).unwrap().clip.size.width, 40.0);
    layout.repaint_at(label, Duration::from_secs(1));
    world.despawn(label);
    let replacement = world.spawn();
    world.insert(replacement, Label::new("new")).unwrap();
    let stats = layout
        .update(&mut world, bounds, Duration::from_secs(1))
        .unwrap();
    assert_eq!(stats.removed, [label]);
    assert!(layout.label(label).is_none());
    assert_eq!(layout.label(replacement).unwrap().accessible_name, "new");
}

#[test]
fn virtual_list_retains_only_intersecting_rows() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let list_size = Size {
        width: 120.0,
        height: 40.0,
    };
    let mut list = VirtualList::new(&mut world, 20.0);
    let mut retained = None;
    for (offset, expected) in [
        (0.0, 0..2),
        (25.0, 1..4),
        (20.0, 1..3),
        (2_000_000.0, 100_000..100_000),
    ] {
        list.show(
            &mut world,
            &mut layout,
            100_000,
            list_size,
            offset,
            |index| Label::new(index.to_string()),
        );
        layout
            .update(
                &mut world,
                Rect {
                    size: list_size,
                    ..Rect::default()
                },
                Duration::ZERO,
            )
            .unwrap();
        assert_eq!(world.iter::<Label>().count(), expected.len());
        for (entity, index) in world.children(list.viewport).zip(expected) {
            let output = layout.label(entity).unwrap();
            assert_eq!(output.accessible_name, index.to_string());
            assert_eq!(output.bounds.y, index as f32 * 20.0 - offset);
            if index == 1 {
                assert_eq!(*retained.get_or_insert(entity), entity);
            }
        }
    }
}

#[test]
fn flex_respects_fixed_boundaries_but_item_edits_reach_parent() {
    use syna_core::{Axis, Flex, FlexItem, LayoutStyle};
    let mut world = World::new();
    let mut layout = Layout::default();
    let [row, left, right, label, other] = core::array::from_fn(|_| world.spawn());
    world
        .set(
            row,
            LayoutStyle::CONTAINER,
            Flex {
                axis: Axis::Row,
                ..Default::default()
            },
        )
        .unwrap();
    for (panel, child) in [(left, label), (right, other)] {
        world.attach(row, panel).unwrap();
        world.attach(panel, child).unwrap();
        layout.viewport(
            panel,
            Size {
                width: 80.,
                height: 30.,
            },
            0.,
        );
        world.insert(child, Label::new("x")).unwrap();
    }
    let frame = Rect {
        size: Size {
            width: 200.,
            height: 40.,
        },
        ..Default::default()
    };
    layout.update(&mut world, frame, Duration::ZERO).unwrap();
    let before = layout.geometry(other);
    world.set(label, Label::TEXT, "Changed".into()).unwrap();
    let stats = layout.update(&mut world, frame, Duration::ZERO).unwrap();
    assert_eq!(stats.arranged, 2);
    assert_eq!(layout.geometry(other), before);
    world
        .set(left, LayoutStyle::ITEM, FlexItem::fixed(100.))
        .unwrap();
    layout.update(&mut world, frame, Duration::ZERO).unwrap();
    assert_eq!(layout.geometry(right).unwrap().0.x, 100.);
    assert!(
        world
            .set(left, LayoutStyle::ITEM, FlexItem::fixed(f32::NAN))
            .is_err()
    );
}

#[test]
fn window_sizing_stops_at_fixed_viewports_and_ignores_resize() {
    use syna_core::{Flex, LayoutStyle};
    let mut world = World::new();
    let mut layout = Layout::default();
    let root = world.spawn();
    world
        .set(root, LayoutStyle::CONTAINER, Flex::default())
        .unwrap();
    let panel = world.spawn();
    let label = world.spawn();
    world.attach(root, panel).unwrap();
    world.attach(panel, label).unwrap();
    world.insert(label, Label::new("x")).unwrap();
    let fixed = Size {
        width: 80.,
        height: 24.,
    };
    layout.viewport(panel, fixed, 0.);
    let initial = layout.window_size(&world, root).unwrap();
    assert_eq!((initial.minimum, initial.preferred), (fixed, fixed));
    world
        .set(
            label,
            Label::TEXT,
            "A long label inside the fixed viewport".into(),
        )
        .unwrap();
    layout
        .update(&mut world, Rect::default(), Duration::ZERO)
        .unwrap();
    assert_eq!(layout.window_size(&world, root), Some(initial));
    layout.viewport(
        panel,
        Size {
            width: 140.,
            ..fixed
        },
        0.,
    );
    layout
        .update(&mut world, Rect::default(), Duration::ZERO)
        .unwrap();
    assert_eq!(
        layout.window_size(&world, root).unwrap().minimum.width,
        140.
    );
    world.despawn(root);
    assert_eq!(layout.window_size(&world, root), None);
}

#[test]
fn scrolling_clears_departed_bindings_and_preserves_overlapping_rows() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut list = VirtualList::new(&mut world, 20.);
    let bounds = Rect {
        size: Size {
            width: 120.,
            height: 40.,
        },
        ..Default::default()
    };
    let signal = world.signal(1u32);
    let mut show = |world: &mut World, offset| {
        list.show(world, &mut layout, 100_000, bounds.size, offset, |index| {
            Label::new(index.to_string())
        });
        layout.update(world, bounds, Duration::ZERO).unwrap();
        world.children(list.viewport).collect::<Vec<_>>()
    };
    let initial = show(&mut world, 0.);
    for &entity in &initial {
        world
            .bind(entity, TextStyle::COLOR, move |context| {
                context.read(signal)
            })
            .unwrap();
    }
    assert_eq!(show(&mut world, 0.), initial);
    assert_eq!(world.binding_stats().edges, 2);

    let shifted = show(&mut world, 20.);
    assert_eq!(shifted.len(), 2);
    assert_eq!(shifted[0], initial[1]);
    assert!(!world.contains(initial[0]));
    assert_eq!(world.binding_stats().edges, 1);
    world.set_signal(signal, 2).unwrap();
    world.commit().unwrap();
    assert_eq!(world.binding_stats().evaluations, 1);
    assert_eq!(
        world.resolve(shifted[0], TextStyle::COLOR).unwrap().value,
        2
    );
    assert_eq!(world.get::<Label>(shifted[1]).unwrap().text(), "2");
    assert_eq!(
        world.resolve(shifted[1], TextStyle::COLOR).unwrap().value,
        0xff
    );

    let last = show(&mut world, 1_999_960.);
    assert_eq!(last.len(), 2);
    assert_eq!(world.get::<Label>(last[1]).unwrap().text(), "99999");
    assert_eq!(world.binding_stats().edges, 0);
    let restored = show(&mut world, 0.);
    assert_ne!(restored, initial);
    world.set_signal(signal, 3).unwrap();
    world.commit().unwrap();
    assert_eq!(world.binding_stats().evaluations, 0);
}
