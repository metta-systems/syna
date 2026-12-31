use {
    core::time::Duration,
    syna_core::{Background, Entity, Layout, PaintStyle, Rect, Size, World},
    syna_input::{
        Button, Control, Dispatcher, Event, Input, Interactive, Key, Outcome, Phase,
        PointerChange::*,
    },
};

fn pointer(id: u64, x: f32, change: syna_input::PointerChange) -> Input {
    Input::Pointer {
        kind: if id == 0 {
            Default::default()
        } else {
            syna_input::PointerKind::Touch {
                pressure: None,
                contact: None,
            }
        },
        id,
        position: [x, 10.],
        change,
    }
}

fn key(key: Key, pressed: bool) -> Input {
    Input::Key {
        key,
        pressed,
        repeat: false,
    }
}

fn rect(width: f32) -> Rect {
    Rect {
        size: Size { width, height: 50. },
        ..Rect::default()
    }
}

#[derive(Default)]
struct Fixture {
    world: World,
    layout: Layout,
    input: Dispatcher,
}

impl Fixture {
    fn control(&mut self) -> Entity {
        let entity = self.world.spawn();
        self.world.insert(entity, Interactive::default()).unwrap();
        entity
    }

    fn commit(&mut self) {
        self.layout
            .update(&mut self.world, rect(100.), Duration::ZERO)
            .unwrap();
        self.input.commit(&self.world, &self.layout);
    }

    fn send(&mut self, input: Input) -> Outcome {
        self.route(input, false, |_, _, _| {})
    }

    fn route(
        &mut self,
        input: Input,
        shift: bool,
        handler: impl FnMut(&World, syna_input::Delivery<'_>, &mut Control),
    ) -> Outcome {
        self.input.dispatch(
            &mut self.world,
            &Event {
                at: Duration::ZERO,
                modifiers: syna_input::Modifiers {
                    shift,
                    ..Default::default()
                },
                input,
            },
            handler,
        )
    }
}

#[test]
fn clipped_scrolled_overlap_and_logical_phases() {
    let mut fixture = Fixture::default();
    let behind = fixture.control();
    let root = fixture.world.spawn();
    let middle = fixture.world.spawn();
    let leaf = fixture.control();
    fixture.world.attach(root, middle).unwrap();
    fixture.world.attach(middle, leaf).unwrap();
    fixture
        .world
        .set(
            root,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color: 0xff,
            },
        )
        .unwrap();
    fixture
        .world
        .set(root, PaintStyle::TRANSLATION, [20., 0.])
        .unwrap();
    fixture
        .world
        .set(middle, PaintStyle::TRANSLATION, [3., 0.])
        .unwrap();
    fixture
        .world
        .set(middle, PaintStyle::CLIP, rect(30.))
        .unwrap();
    fixture.layout.viewport(root, rect(60.).size, 5.);
    fixture.commit();
    let mut calls = Vec::new();
    let result = fixture.route(pointer(1, 28., Move), false, |_, delivery, _| {
        calls.push((delivery.phase, delivery.current, delivery.local.unwrap()));
    });
    assert_eq!(result.target, Some(leaf));
    assert_eq!((result.depth, result.visits), (3, 1));
    assert_eq!(
        calls,
        [
            (Phase::Capture, root, [8., 10.]),
            (Phase::Capture, middle, [10., 10.]),
            (Phase::Target, leaf, [10., 10.]),
            (Phase::Bubble, middle, [10., 10.]),
            (Phase::Bubble, root, [8., 10.]),
        ]
    );
    assert_eq!(fixture.send(pointer(1, 53., Move)).target, Some(behind));
    assert_eq!(fixture.send(pointer(1, 22., Move)).target, Some(behind));
    assert_eq!(fixture.send(pointer(1, 100., Move)).target, None);
    fixture.world.reparent(behind, None, None).unwrap();
    fixture.commit();
    assert_eq!(fixture.send(pointer(1, 28., Move)).target, Some(behind));
}

#[test]
fn stopping_propagation_is_independent_of_preventing_activation() {
    let mut fixture = Fixture::default();
    let parent = fixture.world.spawn();
    let child = fixture.control();
    fixture.world.attach(parent, child).unwrap();
    fixture.commit();
    let mut calls = 0;
    fixture.route(
        pointer(1, 15., Down(Button::Primary)),
        false,
        |_, delivery, control| {
            assert_eq!(delivery.current, parent);
            calls += 1;
            control.stop_propagation()
        },
    );
    assert_eq!(calls, 1);
    assert_eq!(fixture.input.capture(1), Some(child));
    let mut phases = Vec::new();
    let release = fixture.route(
        pointer(1, 15., Up(Button::Primary)),
        false,
        |_, delivery, control| {
            phases.push(delivery.phase);
            if delivery.phase == Phase::Target {
                control.prevent_default()
            }
        },
    );
    assert_eq!(phases, [Phase::Capture, Phase::Target, Phase::Bubble]);
    assert!(release.prevented);
    assert_eq!(release.activated, None);
    assert_eq!(fixture.input.capture(1), None);
}

#[test]
fn capture_is_per_pointer_and_released_even_when_cancelled() {
    let mut fixture = Fixture::default();
    let left = fixture.control();
    let right = fixture.control();
    fixture
        .world
        .set(right, PaintStyle::TRANSLATION, [50., 0.])
        .unwrap();
    fixture.commit();
    fixture.send(pointer(1, 10., Down(Button::Primary)));
    fixture.send(pointer(2, 70., Down(Button::Primary)));
    assert_eq!(fixture.send(pointer(1, 70., Move)).target, Some(left));
    assert_eq!(fixture.send(pointer(1, 70., Cancel)).target, Some(left));
    assert_eq!(fixture.input.capture(1), None);
    assert_eq!(fixture.input.capture(2), Some(right));
    assert_eq!(
        fixture.send(pointer(2, 70., Up(Button::Primary))).activated,
        Some(right)
    );
    fixture.send(pointer(1, 10., Down(Button::Primary)));
    fixture.send(Input::Focus(false));
    assert_eq!(fixture.input.focus(), None);
    assert_eq!(fixture.input.capture(1), None);
    fixture.send(Input::Focus(true));
    assert_eq!(
        fixture.send(pointer(1, 10., Up(Button::Primary))).activated,
        None
    );
}

#[test]
fn removal_is_deferred_until_bubbling_finishes_and_reuse_stays_unarmed() {
    let mut fixture = Fixture::default();
    let parent = fixture.world.spawn();
    let child = fixture.control();
    fixture.world.attach(parent, child).unwrap();
    fixture.commit();
    fixture.send(pointer(1, 10., Down(Button::Primary)));
    let mut bubbled = false;
    let result = fixture.route(
        pointer(1, 10., Up(Button::Primary)),
        false,
        |world, delivery, control| {
            if delivery.phase == Phase::Capture {
                control.defer(move |world| {
                    world.despawn(child);
                });
            }
            if delivery.phase == Phase::Bubble {
                assert!(world.contains(child));
                bubbled = true;
            }
        },
    );
    assert!(bubbled && result.mutated);
    assert_eq!(result.activated, None);
    let next = fixture.control();
    assert_ne!(child, next);
    fixture.commit();
    assert_eq!(fixture.input.focus(), None);
    assert_eq!(fixture.input.capture(1), None);
    assert_eq!(
        fixture.send(pointer(1, 10., Up(Button::Primary))).activated,
        None
    );
}

#[test]
fn keyboard_traversal_skips_disabled_and_unfocusable_controls() {
    let mut fixture = Fixture::default();
    let first = fixture.control();
    let disabled = fixture.control();
    let pointer_only = fixture.control();
    let last = fixture.control();
    fixture
        .world
        .insert(
            disabled,
            Interactive {
                enabled: false,
                focusable: true,
            },
        )
        .unwrap();
    fixture
        .world
        .insert(
            pointer_only,
            Interactive {
                enabled: true,
                focusable: false,
            },
        )
        .unwrap();
    fixture.commit();
    for (reverse, expected) in [(false, first), (false, last), (false, first), (true, last)] {
        fixture.route(key(Key::Tab, true), reverse, |_, _, _| {});
        assert_eq!(fixture.input.focus(), Some(expected));
    }
    fixture.route(key(Key::Tab, true), false, |_, _, control| {
        control.prevent_default()
    });
    assert_eq!(fixture.input.focus(), Some(last));
    fixture.send(key(Key::Enter, true));
    assert_eq!(fixture.send(key(Key::Enter, false)).activated, Some(last));
    fixture.send(key(Key::Space, true));
    fixture.send(pointer(1, 10., Down(Button::Primary)));
    fixture
        .world
        .insert(
            last,
            Interactive {
                enabled: false,
                focusable: true,
            },
        )
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.input.capture(1), None);
    assert_eq!(fixture.input.focus(), None);
    assert_eq!(fixture.send(key(Key::Space, false)).activated, None);
}

#[test]
fn cached_commits_match_full_publication_through_focus_capture_and_tree_edits() {
    #[derive(Debug, PartialEq)]
    struct Snapshot {
        target: Option<Entity>,
        focus: Option<Entity>,
        capture: Option<Entity>,
        hovered: Option<Entity>,
        pressed: bool,
    }

    fn replay(force: bool) -> Vec<Snapshot> {
        let mut fixture = Fixture::default();
        let back = fixture.control();
        let group = fixture.world.spawn();
        let front = fixture.control();
        fixture.world.attach(group, front).unwrap();
        let mut trace = Vec::new();
        for step in 0..=14 {
            match step {
                0 | 3 | 10 => {}
                1 | 2 => {
                    fixture
                        .world
                        .set(
                            group,
                            PaintStyle::BACKGROUND,
                            Background {
                                bounds: None,
                                color: step,
                            },
                        )
                        .unwrap();
                }
                4 => {
                    fixture
                        .world
                        .set(group, PaintStyle::TRANSLATION, [40., 0.])
                        .unwrap();
                }
                5 => {
                    fixture
                        .world
                        .set(group, PaintStyle::CLIP, rect(5.))
                        .unwrap();
                }
                6 => {
                    fixture.world.clear(group, PaintStyle::CLIP).unwrap();
                }
                7 => {
                    fixture.world.reparent(group, None, Some(back)).unwrap();
                }
                8 => {
                    fixture.world.attach(back, front).unwrap();
                }
                9 => {
                    fixture.world.remove::<Interactive>(front).unwrap();
                }
                11 => {
                    fixture.world.insert(front, Interactive::default()).unwrap();
                }
                12 => {
                    fixture
                        .world
                        .insert(
                            front,
                            Interactive {
                                focusable: false,
                                enabled: true,
                            },
                        )
                        .unwrap();
                }
                13 => {
                    fixture.world.despawn(front);
                }
                14 => {
                    fixture.layout.viewport(back, rect(5.).size, 0.);
                }
                _ => unreachable!(),
            }
            // An equal replacement deliberately forces a full publication.
            if force {
                fixture.world.insert(back, Interactive::default()).unwrap();
            }
            fixture.commit();
            if !force && matches!(step, 2 | 3 | 10) {
                assert_eq!(fixture.input.commit_visits(), 0);
            } else {
                assert!(fixture.input.commit_visits() > 0, "step {step}");
            }
            let change = match step {
                0 | 8 | 11 => Down(Button::Primary),
                5 | 10 | 14 => Up(Button::Primary),
                _ => Move,
            };
            let result = fixture.send(pointer(0, 10., change));
            trace.push(Snapshot {
                target: result.target,
                focus: fixture.input.focus(),
                capture: fixture.input.capture(0),
                hovered: fixture.input.hovered(),
                pressed: fixture.input.pressed(front),
            });
        }
        trace
    }
    assert_eq!(replay(false), replay(true));
}

#[test]
fn pending_offset_and_a_new_layout_cannot_reuse_old_hits() {
    let mut fixture = Fixture::default();
    let entity = fixture.control();
    fixture.commit();
    fixture
        .world
        .set(entity, PaintStyle::OFFSET, [60., 0.])
        .unwrap();
    fixture.input.commit(&fixture.world, &fixture.layout);
    assert_eq!(fixture.send(pointer(0, 10., Move)).target, None);
    fixture.commit();
    fixture.commit();
    assert_eq!(fixture.input.commit_visits(), 0);
    fixture.layout = Layout::default();
    fixture.layout.viewport(entity, rect(5.).size, 0.);
    fixture.commit();
    assert_eq!(fixture.input.commit_visits(), 1);
    assert_eq!(fixture.send(pointer(0, 80., Move)).target, None);
}

#[test]
fn overlay_escapes_clip_bubbles_logically_and_nested_scopes_restore_focus() {
    use syna_core::LayoutStyle;
    let mut fixture = Fixture::default();
    let owner = fixture.control();
    let other = fixture.control();
    let popup = fixture.control();
    fixture.world.attach(owner, popup).unwrap();
    fixture
        .world
        .set(owner, PaintStyle::CLIP, rect(15.))
        .unwrap();
    fixture
        .world
        .set(
            popup,
            LayoutStyle::OVERLAY,
            Rect {
                x: 88.,
                ..rect(40.)
            },
        )
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.layout.geometry(popup).unwrap().0.x, 60.);
    let mut bubbled = false;
    let result = fixture.route(pointer(0, 70., Move), false, |_, event, _| {
        bubbled |= event.phase == Phase::Bubble && event.current == owner
    });
    assert_eq!(result.target, Some(popup));
    assert!(bubbled);
    assert!(fixture.input.focus_entity(&fixture.world, other));
    assert!(fixture.input.push_scope(&fixture.world, owner));
    assert_eq!(fixture.input.focus(), Some(owner));
    assert!(fixture.input.push_scope(&fixture.world, popup));
    fixture.send(key(Key::Tab, true));
    assert_eq!(fixture.input.focus(), Some(popup));
    assert_eq!(fixture.send(pointer(0, 5., Move)).target, None);
    fixture.send(pointer(0, 70., Down(Button::Primary)));
    fixture.world.despawn(popup);
    fixture.commit();
    assert_eq!(fixture.input.capture(0), None);
    assert_eq!(fixture.input.focus(), Some(owner));
    assert_eq!(fixture.input.pop_scope(&fixture.world), Some(owner));
    assert_eq!(fixture.input.focus(), Some(other));
}

#[test]
fn nested_translated_clips_reject_corners_and_holes_until_removed() {
    use syna_core::painting::{PathEl::*, Rect as BoxRect, Shape};
    let mut fixture = Fixture::default();
    let behind = fixture.control();
    let outer = fixture.world.spawn();
    let inner = fixture.world.spawn();
    let target = fixture.control();
    fixture.world.attach(outer, inner).unwrap();
    fixture.world.attach(inner, target).unwrap();
    fixture
        .world
        .set(outer, PaintStyle::TRANSLATION, [10., 0.])
        .unwrap();
    fixture
        .world
        .set(
            outer,
            PaintStyle::SHAPE_CLIP,
            Shape::Rounded {
                rect: BoxRect::new(0., 0., 60., 50.),
                radius: 25.,
            }
            .into(),
        )
        .unwrap();
    let path = Shape::Path(
        [
            MoveTo((0., 0.).into()),
            LineTo((60., 0.).into()),
            LineTo((60., 50.).into()),
            LineTo((0., 50.).into()),
            ClosePath,
            MoveTo((20., 5.).into()),
            LineTo((20., 20.).into()),
            LineTo((30., 20.).into()),
            LineTo((30., 5.).into()),
            ClosePath,
        ]
        .into(),
    );
    fixture
        .world
        .set(inner, PaintStyle::SHAPE_CLIP, path.into())
        .unwrap();
    fixture.commit();
    for (x, expected) in [(11., behind), (26., target), (35., behind), (48., target)] {
        assert_eq!(
            fixture.send(pointer(1, x, Move)).target,
            Some(expected),
            "at {x}"
        );
    }
    fixture.world.clear(inner, PaintStyle::SHAPE_CLIP).unwrap();
    fixture.commit();
    assert_eq!(fixture.send(pointer(1, 35., Move)).target, Some(target));
}

#[test]
fn affine_local_coordinates_exact_clips_and_singular_capture_recovery() {
    use syna_core::painting::Affine;
    let mut fixture = Fixture::default();
    let behind = fixture.control();
    let owner = fixture.world.spawn();
    let leaf = fixture.control();
    fixture.world.attach(owner, leaf).unwrap();
    let matrix = Affine::new([1., 0., 0.5, 1., 0., 0.]);
    fixture
        .world
        .set(owner, PaintStyle::TRANSFORM, matrix)
        .unwrap();
    fixture
        .world
        .set(owner, PaintStyle::TRANSLATION, [5., 0.])
        .unwrap();
    fixture
        .world
        .set(owner, PaintStyle::OFFSET, [3., 0.])
        .unwrap();
    fixture
        .world
        .set(owner, PaintStyle::CLIP, rect(40.))
        .unwrap();
    fixture
        .world
        .set(
            leaf,
            PaintStyle::TRANSFORM,
            Affine::new([-0.5, 0., 0., 2., 50., 0.]),
        )
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.send(pointer(1, 54., Move)).target, Some(behind));
    let event = pointer(1, 33., Down(Button::Primary));
    let outcome = fixture.route(event, false, |_, delivery, _| {
        let expected = if delivery.current == leaf {
            [60., 5.]
        } else {
            [20., 10.]
        };
        assert_eq!(delivery.local, Some(expected));
    });
    assert_eq!(outcome.target, Some(leaf));
    assert_eq!(fixture.input.capture(1), Some(leaf));
    assert!(
        fixture
            .world
            .set(owner, PaintStyle::TRANSFORM, Affine::scale(f64::NAN))
            .is_err()
    );
    fixture
        .world
        .set(owner, PaintStyle::TRANSFORM, Affine::scale(0.))
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.input.capture(1), None);
    assert_eq!(fixture.input.focus(), None);
    assert_eq!(fixture.send(pointer(1, 33., Move)).target, Some(behind));
    fixture
        .world
        .set(owner, PaintStyle::TRANSFORM, matrix)
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.send(pointer(1, 33., Move)).target, Some(leaf));
}

#[test]
fn partial_commits_preserve_hit_order_across_moves_overlays_and_skipped_updates() {
    let mut fixture = Fixture::default();
    let parent = fixture.world.spawn();
    let child = fixture.control();
    let sibling = fixture.control();
    fixture
        .world
        .set(parent, PaintStyle::TRANSLATION, [20., 0.])
        .unwrap();
    for _ in 0..500 {
        fixture.world.spawn();
    }
    fixture.commit();
    fixture.world.attach(parent, child).unwrap();
    fixture.commit();
    assert_eq!(fixture.input.commit_visits(), 1);
    assert_eq!(fixture.input.placement(child).unwrap().bounds.x, 20.);
    fixture.world.reparent(sibling, None, Some(parent)).unwrap();
    fixture.commit();
    assert_eq!(fixture.input.commit_visits(), 3);
    assert_eq!(fixture.send(pointer(0, 30., Move)).target, Some(child));
    assert_eq!(fixture.send(pointer(0, 10., Move)).target, Some(sibling));

    fixture
        .world
        .set(child, syna_core::LayoutStyle::OVERLAY, rect(40.))
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.send(pointer(0, 10., Move)).target, Some(child));
    fixture
        .world
        .clear(child, syna_core::LayoutStyle::OVERLAY)
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.send(pointer(0, 10., Move)).target, Some(sibling));

    fixture
        .world
        .set(parent, PaintStyle::TRANSLATION, [50., 0.])
        .unwrap();
    fixture
        .layout
        .update(&mut fixture.world, rect(100.), Duration::ZERO)
        .unwrap();
    fixture
        .world
        .set(sibling, PaintStyle::CLIP, rect(5.))
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.input.commit_visits(), 503);
    assert_eq!(fixture.send(pointer(0, 30., Move)).target, None);
    assert_eq!(fixture.send(pointer(0, 60., Move)).target, Some(child));
}

#[test]
fn pen_samples_keep_capture_and_hover_independent_of_fingers() {
    use syna_input::{PenData, PenTool, PointerKind};
    let mut fixture = Fixture::default();
    let left = fixture.control();
    let right = fixture.control();
    fixture
        .world
        .set(right, PaintStyle::TRANSLATION, [50., 0.])
        .unwrap();
    fixture.commit();
    let pen = |change, pressure| Input::Pointer {
        id: 21,
        position: [10., 10.],
        change,
        kind: PointerKind::Pen(PenData {
            tool: PenTool::Brush,
            contact: Some([3., 1.5]),
            pressure: Some(pressure),
            tilt: Some([10., -40.]),
            twist: Some(90.),
            tangential_pressure: Some(-0.2),
            distance: Some(0.),
        }),
    };
    fixture.send(pen(Move, 0.));
    assert_eq!(fixture.input.hovered(), Some(left));
    fixture.send(pen(Down(Button::Primary), 0.2));
    fixture.send(pointer(2, 70., Down(Button::Primary)));
    let mut samples = Vec::new();
    for force in [0.2, 0.9] {
        fixture.route(pen(Move, force), false, |_, delivery, _| {
            assert_eq!(delivery.target, left);
            samples.push(delivery.event.input.clone());
        });
    }
    assert_eq!(samples, [pen(Move, 0.2), pen(Move, 0.9)]);
    assert_eq!(fixture.input.capture(2), Some(right));
    assert_eq!(
        fixture.send(pen(Up(Button::Primary), 0.)).activated,
        Some(left)
    );
    fixture.send(pointer(2, 70., Up(Button::Primary)));
    fixture.commit();
    assert_eq!(fixture.input.hovered(), Some(left));
    fixture.send(pen(Cancel, 0.));
    assert_eq!(fixture.input.hovered(), None);
    fixture.send(pen(Down(Button::Primary), 0.8));
    fixture.send(Input::Focus(false));
    assert_eq!(fixture.input.capture(21), None);
    assert_eq!(fixture.input.hovered(), None);
}

#[test]
fn orientation_uses_clockwise_screen_axes_and_preserves_absent_pressure() {
    use {
        core::f32::consts::{FRAC_PI_2, FRAC_PI_4, PI},
        syna_input::{PenData, PointerKind},
    };
    assert_eq!(PenData::default().orientation(), None);
    assert_eq!(PointerKind::Pen(PenData::default()).pressure(), None);
    for (tilt, expected) in [
        ([0., 0.], [FRAC_PI_2, 0.]),
        ([45., 0.], [FRAC_PI_4, 0.]),
        ([0., -45.], [FRAC_PI_4, 3. * FRAC_PI_2]),
        ([-90., 0.], [0., PI]),
    ] {
        let data = PenData {
            tilt: Some(tilt),
            pressure: Some(0.),
            ..Default::default()
        };
        assert_eq!(PointerKind::Pen(data).pressure(), Some(0.));
        let [altitude, azimuth] = data.orientation().unwrap();
        assert!((altitude - expected[0]).abs() < 0.0001);
        assert!((azimuth - expected[1]).abs() < 0.0001);
    }
}

#[test]
fn simultaneous_mouse_and_pen_hover_survive_relayout_and_independent_exit() {
    let mut fixture = Fixture::default();
    let left = fixture.control();
    let right = fixture.control();
    fixture
        .world
        .set(right, PaintStyle::TRANSLATION, [50., 0.])
        .unwrap();
    fixture.commit();
    let pen = |change| Input::Pointer {
        id: 17,
        kind: syna_input::PointerKind::Pen(Default::default()),
        position: [70., 10.],
        change,
    };
    fixture.send(pointer(0, 10., Move));
    fixture.send(pen(Move));
    assert_eq!(fixture.input.hovered(), Some(right));
    assert!(fixture.input.is_hovered(left));
    assert_eq!(fixture.input.hovered_by(17), Some(right));
    fixture
        .world
        .set(right, PaintStyle::TRANSLATION, [90., 0.])
        .unwrap();
    fixture.commit();
    assert_eq!(fixture.input.hovered_by(17), Some(left));
    assert_eq!(fixture.input.hovered_by(0), Some(left));
    fixture.send(pen(Cancel));
    assert_eq!(fixture.input.hovered(), Some(left));
    fixture.send(Input::Focus(false));
    assert!(!fixture.input.is_hovered(left));
}
