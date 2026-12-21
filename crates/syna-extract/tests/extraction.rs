extern crate alloc;

use {
    core::time::Duration,
    std::sync::mpsc,
    syna_core::{Background, Entity, Layout, PaintStyle, Rect, Size, World},
    syna_extract::{Extractor, VisualRole},
    syna_render::{Event, Worker, cpu_frame},
    syna_scene::{Error, Op, Scene, Transaction},
};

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

#[test]
fn shaped_clip_constrains_background_and_child_bitmap_across_translations() {
    use syna_core::{
        Bitmap,
        painting::{Rect as BoxRect, Shape},
    };
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let root = world.spawn();
    let child = world.spawn();
    world.attach(root, child).unwrap();
    fill(&mut world, root, 0xff0000ff);
    world
        .set(
            root,
            PaintStyle::SHAPE_CLIP,
            Shape::Rounded {
                rect: BoxRect::new(0., 0., 16., 16.),
                radius: 8.,
            }
            .into(),
        )
        .unwrap();
    world.set(root, PaintStyle::TRANSLATION, [4., 0.]).unwrap();
    world.set(child, PaintStyle::TRANSLATION, [8., 0.]).unwrap();
    world
        .set(
            child,
            PaintStyle::BITMAP,
            Bitmap {
                width: 1,
                height: 1,
                pixels: [0, 255, 0, 255].into(),
            },
        )
        .unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let frame = cpu_frame(extractor.scene(), 32, 16);
    let sample = |x: usize, y: usize| frame.data_as_u8_slice().as_chunks::<4>().0[y * 32 + x];
    assert_eq!(sample(4, 0), [0; 4]);
    assert_eq!(sample(9, 8), [255, 0, 0, 255]);
    assert_eq!(sample(15, 8), [0, 255, 0, 255]);
    assert_eq!(sample(21, 8), [0; 4]);
}

#[test]
fn changing_shadow_damages_old_and_new_ink_and_removal_clears_the_tail() {
    use syna_core::painting::{Layer, Rect as BoxRect};
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let mut scene = Scene::default();
    let entity = world.spawn();
    for offset in [0., 12.] {
        world
            .set(
                entity,
                PaintStyle::LAYERS,
                [Layer::Shadow {
                    rect: BoxRect::new(5. + offset, 5., 12. + offset, 11.),
                    radius: 1.,
                    sigma: 2.,
                    color: 0xff,
                }]
                .into(),
            )
            .unwrap();
        let delta = extract(&mut world, &mut layout, &mut extractor).unwrap();
        let damage = scene.apply(&delta).unwrap();
        if offset > 0. {
            assert_eq!(damage, [region(0., 17.), region(12., 17.)]);
        }
    }
    world.clear(entity, PaintStyle::LAYERS).unwrap();
    let delta = extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert_eq!(scene.apply(&delta).unwrap(), [region(12., 17.)]);
    assert!(scene.items().is_empty());
}

#[test]
fn thin_stroke_keeps_partial_pixel_coverage_and_layer_order() {
    use syna_core::painting::{Brush, Layer, PathEl::*, Shape};
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let entity = world.spawn();
    let shape = Shape::Path([MoveTo((2., 8.).into()), LineTo((30., 8.).into())].into());
    let stroke = |color| Layer::Stroke {
        shape: shape.clone(),
        width: 0.6,
        brush: Brush::Solid(color),
    };
    world
        .set(
            entity,
            PaintStyle::LAYERS,
            [stroke(0xff0000ff), stroke(0x0000ffff)].into(),
        )
        .unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let frame = cpu_frame(extractor.scene(), 32, 16);
    for row in [7, 8] {
        let [red, _, blue, alpha] = frame.data_as_u8_slice().as_chunks::<4>().0[row * 32 + 16];
        assert!(blue > red && red > 0 && alpha < 255);
    }
}

#[test]
fn opacity_is_applied_once_across_overlaps_and_nested_groups() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let root = world.spawn();
    let child = world.spawn();
    let neighbor = world.spawn();
    world.attach(root, child).unwrap();
    world.set(root, PaintStyle::GROUP_OPACITY, 0.5).unwrap();
    for (entity, x, color) in [
        (root, 0., 0xff0000ff),
        (child, 8., 0x00ff00ff),
        (neighbor, 24., 0x0000ffff),
    ] {
        world
            .set(
                entity,
                PaintStyle::BACKGROUND,
                Background {
                    bounds: Some(region(x, 16.)),
                    color,
                },
            )
            .unwrap();
    }
    assert!(world.set(root, PaintStyle::GROUP_OPACITY, 1.1).is_err());
    for nested in [false, true] {
        if nested {
            world.set(child, PaintStyle::GROUP_OPACITY, 0.5).unwrap();
        }
        extract(&mut world, &mut layout, &mut extractor).unwrap();
        let image = cpu_frame(extractor.scene(), 32, 16);
        let sample = |x: usize| image.data_as_u8_slice().as_chunks::<4>().0[32 * 8 + x];
        assert!(sample(2)[3].abs_diff(128) <= 1);
        assert!(sample(12)[3].abs_diff(128) <= 1, "{:?}", sample(12));
        assert!(sample(20)[3].abs_diff(if nested { 64 } else { 128 }) <= 1);
        assert_eq!(sample(28), [0, 0, 255, 255]);
    }
}

#[test]
fn rotated_bitmap_damage_collapse_rejection_and_snapshot_recovery() {
    use syna_core::{Bitmap, painting::Affine};
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let mut scene = Scene::default();
    let root = world.spawn();
    let child = world.spawn();
    world.attach(root, child).unwrap();
    world
        .set(
            child,
            PaintStyle::BITMAP,
            Bitmap {
                width: 2,
                height: 1,
                pixels: [255, 0, 0, 255, 0, 255, 0, 255].into(),
            },
        )
        .unwrap();
    let turn = Affine::new([0., 0.5, -0.5, 0., 14., 0.]);
    for (index, matrix) in [turn, Affine::scale(0.), turn].into_iter().enumerate() {
        world.set(root, PaintStyle::TRANSFORM, matrix).unwrap();
        let delta = extract(&mut world, &mut layout, &mut extractor).unwrap();
        if index == 2 {
            let mut invalid = delta.clone();
            invalid.base = Some(0);
            assert!(scene.apply(&invalid).is_err());
            assert_eq!(scene.epoch, 2);
            scene.apply(&extractor.scene().snapshot()).unwrap();
        } else {
            let damage = scene.apply(&delta).unwrap();
            assert!(damage.contains(&region(6., 8.)));
        }
        let image = cpu_frame(&scene, 32, 16);
        let sample = |x: usize, y: usize| image.data_as_u8_slice().as_chunks::<4>().0[32 * y + x];
        if index == 1 {
            assert!(image.data_as_u8_slice().iter().all(|value| *value == 0));
        } else {
            assert!(sample(10, 2)[0] > 200, "{:?}", sample(10, 2));
            assert!(sample(10, 13)[1] > 200);
            assert_eq!(sample(15, 5), [0; 4]);
        }
    }
}

#[test]
fn parent_clip_stays_fixed_and_empty_intersections_stay_empty_under_shear() {
    use syna_core::painting::Affine;
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let parent = world.spawn();
    let child = world.spawn();
    world.attach(parent, child).unwrap();
    fill(&mut world, child, 0xffffffff);
    world
        .set(parent, PaintStyle::CLIP, region(0., 15.))
        .unwrap();
    world
        .set(child, PaintStyle::TRANSFORM, Affine::skew(0.5, 0.))
        .unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let frame = cpu_frame(extractor.scene(), 32, 16);
    let alpha = |x: usize| frame.data_as_u8_slice().as_chunks::<4>().0[8 * 32 + x][3];
    assert_eq!((alpha(2), alpha(10), alpha(17)), (0, 255, 0));
    world.set(child, PaintStyle::CLIP, region(0., 0.)).unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert!(
        cpu_frame(extractor.scene(), 32, 16)
            .data_as_u8_slice()
            .iter()
            .all(|value| *value == 0)
    );
}

#[test]
fn sibling_overlap_is_not_darker_and_opacity_edits_reuse_hits() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let root = world.spawn();
    let first = world.spawn();
    let second = world.spawn();
    for child in [first, second] {
        world.attach(root, child).unwrap();
        layout.viewport(child, region(0., 16.).size, 0.);
        fill(&mut world, child, 0xffffffff);
    }
    world
        .set(second, PaintStyle::TRANSLATION, [-8., 0.])
        .unwrap();
    world.set(root, PaintStyle::GROUP_OPACITY, 0.5).unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let image = cpu_frame(extractor.scene(), 32, 16);
    let sample = |x: usize| image.data_as_u8_slice().as_chunks::<4>().0[32 * 8 + x];
    assert!(sample(2)[3].abs_diff(128) <= 1);
    assert_eq!(sample(2), sample(10));
    assert_eq!(sample(2), sample(19));
    assert_eq!(sample(28), [0; 4]);
    let revision = layout.geometry_revision(&world).unwrap();
    world.set(root, PaintStyle::GROUP_OPACITY, 0.75).unwrap();
    let delta = extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert_eq!(layout.geometry_revision(&world), Some(revision));
    assert_eq!(delta.ops.len(), 1);
    let mut invalid = extractor.scene().snapshot();
    for op in &mut invalid.ops {
        if let Op::Create(_, visual) = op
            && let syna_scene::Paint::Group(group) = &mut visual.paint
        {
            alloc::sync::Arc::make_mut(group).transform = syna_scene::Affine::scale(f64::INFINITY);
        }
    }
    let mut scene = Scene::default();
    assert_eq!(scene.apply(&invalid), Err(Error::Geometry));
    assert_eq!(scene.epoch, 0);
}

#[test]
fn local_moves_preserve_visual_identity_and_skip_unrelated_roots() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let parent = world.spawn();
    let child = world.spawn();
    let sibling = world.spawn();
    fill(&mut world, child, 0x112233ff);
    fill(&mut world, sibling, 0xaaff00ff);
    world
        .set(parent, PaintStyle::TRANSLATION, [4., 0.])
        .unwrap();
    for _ in 0..500 {
        world.spawn();
    }
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    let id = extractor.id(child, VisualRole::Background).unwrap();
    // Same position, different placement chain.
    world.attach(parent, child).unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert_eq!(extractor.visited(), 1);
    assert_eq!(extractor.scene().visual(id).unwrap().translation, [4., 0.]);

    world.reparent(sibling, None, Some(parent)).unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert_eq!(extractor.visited(), 3);
    assert_eq!(extractor.id(child, VisualRole::Background), Some(id));
    let mut fresh = Extractor::default();
    extract(&mut world, &mut layout, &mut fresh).unwrap();
    let visuals = |scene: &Scene| {
        scene
            .items()
            .into_iter()
            .map(|item| (item.visual.clone(), item.bounds, item.clip))
            .collect::<Vec<_>>()
    };
    assert_eq!(visuals(extractor.scene()), visuals(fresh.scene()));

    world.despawn(child);
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert!(extractor.scene().visual(id).is_none());
    assert_eq!(extractor.scene().items().len(), 1);
}

#[test]
fn sparse_resize_discovers_new_roles_and_skipped_revisions_rebuild() {
    let mut world = World::new();
    let mut layout = Layout::default();
    let mut extractor = Extractor::default();
    let first = world.spawn();
    let second = world.spawn();
    fill(&mut world, first, 0x112233ff);
    for _ in 0..500 {
        world.spawn();
    }
    extract(&mut world, &mut layout, &mut extractor).unwrap();

    fill(&mut world, second, 0x443322ff);
    let frame = layout
        .update(&mut world, region(0., 64.), Duration::ZERO)
        .unwrap();
    extractor.extract(&world, &layout, &frame).unwrap();
    assert_eq!(extractor.visited(), 2);
    assert_eq!(extractor.scene().items().len(), 2);
    assert!(
        extractor
            .scene()
            .items()
            .iter()
            .all(|item| item.bounds.size.width == 64.)
    );

    world.despawn(second);
    layout
        .update(&mut world, region(0., 64.), Duration::ZERO)
        .unwrap();
    world.set(first, PaintStyle::OFFSET, [1., 0.]).unwrap();
    extract(&mut world, &mut layout, &mut extractor).unwrap();
    assert_eq!(extractor.visited(), 501);
    assert_eq!(extractor.scene().items().len(), 1);
}
