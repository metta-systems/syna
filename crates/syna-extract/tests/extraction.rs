use core::time::Duration;
use std::sync::mpsc;
use syna_core::{Background, Entity, Layout, PaintStyle, Rect, Size, World};
use syna_extract::{Extractor, VisualRole};
use syna_render::{Event, Worker, cpu_frame};
use syna_scene::{Error, Op, Scene, Transaction};

fn region(x: f32, width: f32) -> Rect {
    Rect {
        x,
        y: 0.,
        size: Size { width, height: 16. },
    }
}
fn fill(world: &mut World, entity: Entity, color: u32) {
    world
        .set(
            entity,
            PaintStyle::BACKGROUND,
            Background {
                bounds: None,
                color,
            },
        )
        .unwrap();
}
fn extract(
    world: &mut World,
    layout: &mut Layout,
    extractor: &mut Extractor,
) -> Option<Transaction> {
    let stats = layout
        .update(world, region(0., 32.), Duration::ZERO)
        .unwrap();
    extractor.extract(world, layout, &stats).unwrap()
}

// Independent walk using logical links and absolute clipping. The fixture
// has one solid per node and deliberately overlaps root siblings.
fn reference(world: &World, layout: &Layout) -> Vec<(u32, Rect, Rect)> {
    let mut output = Vec::new();
    let mut pending: Vec<_> = world
        .roots()
        .rev()
        .map(|entity| (entity, 0., region(0., 32.)))
        .collect();
    while let Some((entity, parent_x, parent_clip)) = pending.pop() {
        let offset = parent_x
            + world
                .resolve(entity, PaintStyle::TRANSLATION)
                .map_or(0., |value| value.value[0]);
        let (mut bounds, mut clip) = layout.geometry(entity).unwrap();
        bounds.x += offset;
        if let Some(local) = world.resolve(entity, PaintStyle::CLIP) {
            clip = clip.clipped_to(local.value)
        }
        clip.x += offset;
        clip = clip.clipped_to(parent_clip);
        if let Some(fill) = world.resolve(entity, PaintStyle::BACKGROUND) {
            output.push((fill.value.color, bounds, clip))
        }
        pending.extend(
            world
                .children(entity)
                .rev()
                .map(|child| (child, offset, clip)),
        );
    }
    output
}

#[test]
fn incremental_matches_tree_walk_even_when_geometry_does_not_change() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let mut replay = Scene::default();
    let first = world.spawn();
    let second = world.spawn();
    let child = world.spawn();
    fill(&mut world, first, 0xff0000ff);
    fill(&mut world, second, 0x0000ffff);
    fill(&mut world, child, 0x00ff00ff);
    world.attach(first, child).unwrap();
    let mut identity = None;
    for step in 0..8 {
        match step {
            1 => {
                world.reparent(second, None, Some(first)).unwrap();
            }
            2 => {
                world.attach(second, child).unwrap();
            }
            3 => {
                world
                    .set(second, PaintStyle::CLIP, region(0., 12.))
                    .unwrap();
            }
            4 => {
                world
                    .set(second, PaintStyle::TRANSLATION, [3., 0.])
                    .unwrap();
            }
            5 => {
                world.clear(second, PaintStyle::BACKGROUND).unwrap();
            }
            6 => {
                fill(&mut world, child, 0x112233ff);
            }
            7 => {
                world.despawn(child);
                let replacement = world.spawn();
                fill(&mut world, replacement, 0xc0c0c0ff);
            }
            _ => {}
        }
        let journal = extract(&mut world, &mut layout, &mut extractor).unwrap();
        replay.apply(&journal).unwrap();
        assert_eq!(&replay, extractor.scene());
        let actual: Vec<_> = replay
            .items()
            .iter()
            .map(|item| (item.visual.color, item.bounds, item.clip))
            .collect();
        assert_eq!(actual, reference(&world, &layout), "step {step}");
        if step <= 1 {
            let image = cpu_frame(&replay, 32, 16);
            assert_eq!(
                &image.data_as_u8_slice()[..4],
                if step == 0 {
                    &[0, 0, 255, 255]
                } else {
                    &[0, 255, 0, 255]
                }
            );
        }
        if step == 0 {
            identity = extractor.id(child, VisualRole::Background);
        }
        if step < 7 {
            assert_eq!(identity, extractor.id(child, VisualRole::Background));
        }
        if step == 6 {
            assert_eq!(extractor.visited(), 1);
            assert!(matches!(journal.ops.as_slice(), [Op::Set(_, _)]));
        }
    }
    assert!(extract(&mut world, &mut layout, &mut extractor).is_none());
    assert_eq!(extractor.visited(), 0);
}

#[test]
fn failed_binding_publishes_nothing() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let entity = world.spawn();
    fill(&mut world, entity, 0xff);
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let committed = extractor.scene().clone();
    world
        .bind(entity, PaintStyle::TRANSLATION, |_| Ok([f32::NAN, 0.]))
        .unwrap();
    assert!(
        layout
            .update(&mut world, region(0., 32.), Duration::ZERO)
            .is_err()
    );
    assert_eq!(extractor.scene(), &committed);
    world
        .set(entity, PaintStyle::TRANSLATION, [2., 0.])
        .unwrap();
    let journal = extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert_eq!(journal.base, Some(1));
}

#[test]
fn credit_during_stall_cannot_retire_a_destroyed_visual() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let entity = world.spawn();
    fill(&mut world, entity, 0xff0000ff);
    let initial = extract(&mut world, &mut layout, &mut extractor).unwrap();
    let original = extractor.id(entity, VisualRole::Background).unwrap();
    let (wake, events) = mpsc::channel();
    let (resume, gate) = mpsc::channel();
    let (send, pixels) = mpsc::channel();
    let mut worker = Worker::spawn_with_retirement(
        1,
        4096,
        move || {
            let _ = wake.send(());
        },
        move |scene, _, _| {
            if scene.epoch == 1 {
                gate.recv_timeout(Duration::from_secs(5)).unwrap();
            }
            send.send(cpu_frame(scene, 32, 16).data_as_u8_slice().to_vec())
                .unwrap();
            Ok(Some(scene.epoch - 1))
        },
    );
    let poll = |worker: &mut Worker| {
        events.recv_timeout(Duration::from_secs(5)).unwrap();
        worker.poll().unwrap()
    };
    worker.offer(initial).unwrap();
    assert!(matches!(
        poll(&mut worker),
        Event::Applied {
            epoch: 1,
            result: Ok(()),
            ..
        }
    ));
    world.despawn(entity);
    let mut removal = extract(&mut world, &mut layout, &mut extractor).unwrap();
    removal.ops.push(Op::Destroy(original));
    worker.offer(removal).unwrap();
    let replacement = world.spawn();
    fill(&mut world, replacement, 0x00ff00ff);
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let current = extractor.id(replacement, VisualRole::Background).unwrap();
    assert!(!original.same_slot(current));
    resume.send(()).unwrap();
    assert!(matches!(
        poll(&mut worker),
        Event::Applied {
            result: Err(Error::Visual),
            ..
        }
    ));
    worker.offer(extractor.scene().snapshot()).unwrap();
    assert!(matches!(
        poll(&mut worker),
        Event::Applied {
            epoch: 3,
            result: Ok(()),
            ..
        }
    ));
    let Event::Retired { through } = poll(&mut worker) else {
        panic!("missing retirement")
    };
    assert_eq!(through, 2);
    extractor.retire_through(through);
    let first = pixels.recv().unwrap();
    assert_eq!(&first[..4], &[255, 0, 0, 255]);
    assert_eq!(
        pixels.recv().unwrap(),
        cpu_frame(extractor.scene(), 32, 16).data_as_u8_slice()
    );
    let last = world.spawn();
    fill(&mut world, last, 0xff);
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let recycled = extractor.id(last, VisualRole::Background).unwrap();
    assert!(original.same_slot(recycled));
    assert_ne!(original, recycled);
}

#[test]
fn invalid_local_edit_cannot_publish_a_prefix() {
    let mut scene = Scene::default();
    let mut ids = syna_scene::Ids::default();
    let first = ids.allocate();
    let second = ids.allocate();
    let mut visual = syna_scene::Visual {
        parent: None,
        order: 0,
        bounds: region(0., 8.),
        clip: region(0., 16.),
        translation: [2., 0.],
        color: 0xff,
        paint: syna_scene::Paint::Solid,
    };
    scene
        .apply(&Transaction {
            base: Some(0),
            epoch: 1,
            ops: vec![
                Op::Create(first, visual.clone()),
                Op::Create(second, visual.clone()),
            ],
        })
        .unwrap();
    let committed = scene.clone();
    visual.color = 0xff0000ff;
    let mut invalid = visual.clone();
    invalid.bounds.x = f32::NAN;
    let mut batch = Transaction {
        base: Some(1),
        epoch: 2,
        ops: vec![Op::Set(first, visual), Op::Set(second, invalid)],
    };
    assert_eq!(scene.apply(&batch), Err(Error::Geometry));
    assert_eq!(scene, committed);
    batch.ops.pop();
    let damage = scene.apply(&batch).unwrap();
    assert!(damage.contains(&region(2., 8.)));
}
