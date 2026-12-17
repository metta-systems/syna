use core::time::Duration;
use std::{sync::mpsc, time::Instant};
use syna_render::{Event, Retirement, Worker, cpu_frame};
use syna_scene::{Error, Ids, Op, Paint, Rect, Scene, Size, Transaction, Visual};

fn panel(color: u32) -> Visual {
    let bounds = Rect {
        x: 0.,
        y: 0.,
        size: Size {
            width: 12.,
            height: 12.,
        },
    };
    Visual {
        bounds,
        clip: bounds,
        parent: None,
        order: 0,
        translation: [0., 0.],
        paint: Paint::Solid,
        color,
    }
}
fn delta(epoch: u64, ops: Vec<Op>) -> Transaction {
    Transaction {
        base: Some(epoch - 1),
        epoch,
        ops,
    }
}

#[test]
fn rejected_prefix_stays_invisible_until_snapshot() {
    let mut ids = Ids::default();
    let label = ids.allocate();
    let unknown = ids.allocate();
    let mut scene = Scene::default();
    scene
        .apply(&delta(1, vec![Op::Create(label, panel(0xff0000ff))]))
        .unwrap();
    let before = scene.clone();
    let mut author = scene.clone();
    let mut update = delta(2, vec![Op::Set(label, panel(0x0000ffff))]);
    author.apply(&update).unwrap();
    update.ops.push(Op::Destroy(unknown));
    assert_eq!(scene.apply(&update), Err(Error::Visual));
    assert_eq!(scene.apply(&delta(3, vec![])), Err(Error::Epoch));
    assert_eq!(scene, before);
    assert_eq!(
        cpu_frame(&scene, 16, 16).data(),
        cpu_frame(&before, 16, 16).data()
    );
    let start = Instant::now();
    scene.apply(&author.snapshot()).unwrap();
    println!("snapshot recovery {:?}", start.elapsed());
    assert_eq!(scene, author);
}

#[test]
fn moving_parent_and_reordering_changes_damage_and_pixels() {
    let mut ids = Ids::default();
    let parent = ids.allocate();
    let child = ids.allocate();
    let mut scene = Scene::default();
    let mut red = panel(0xff0000ff);
    let mut blue = panel(0x0000ffff);
    blue.parent = Some(parent);
    scene
        .apply(&delta(
            1,
            vec![
                Op::Create(parent, red.clone()),
                Op::Create(child, blue.clone()),
            ],
        ))
        .unwrap();
    red.translation = [12., 0.];
    let damage = scene
        .apply(&delta(2, vec![Op::Set(parent, red.clone())]))
        .unwrap();
    assert!(damage.iter().any(|area| area.x == 0.));
    assert!(damage.iter().any(|area| area.x == 12.));
    let image = cpu_frame(&scene, 24, 12);
    assert_eq!(&image.data_as_u8_slice()[48..52], &[0, 0, 255, 255]);
    red.parent = Some(child);
    assert_eq!(
        scene.apply(&delta(3, vec![Op::Set(parent, red.clone())])),
        Err(Error::Cycle)
    );
    red.parent = None;
    red.order = 1;
    blue.parent = None;
    blue.translation = [12., 0.];
    scene
        .apply(&delta(3, vec![Op::Set(parent, red), Op::Set(child, blue)]))
        .unwrap();
    assert_eq!(
        &cpu_frame(&scene, 24, 12).data_as_u8_slice()[48..52],
        &[255, 0, 0, 255]
    );
}

#[test]
fn both_release_orders_gate_generation_reuse() {
    for gpu_first in [true, false] {
        let mut ids = Ids::default();
        let visual = ids.allocate();
        let mut lifetime = Retirement::<Vec<_>>::default();
        let mut scene = Scene::default();
        scene
            .apply(&delta(1, vec![Op::Create(visual, panel(0))]))
            .unwrap();
        lifetime.submit(1, vec![visual]);
        scene.apply(&delta(2, vec![Op::Destroy(visual)])).unwrap();
        lifetime.present(1);
        if gpu_first {
            lifetime.gpu_done(1)
        } else {
            lifetime.release(1)
        }
        assert!(lifetime.retired().next().is_none());
        assert_ne!(ids.allocate(), visual);
        if gpu_first {
            lifetime.release(1)
        } else {
            lifetime.gpu_done(1)
        }
        for id in lifetime.retired().flatten() {
            ids.retire(id)
        }
        assert!(lifetime.retired().next().is_none());
        let next = ids.allocate();
        assert_ne!(next, visual);
        scene
            .apply(&delta(3, vec![Op::Create(next, panel(0))]))
            .unwrap();
        assert_eq!(
            scene.apply(&delta(4, vec![Op::Destroy(visual)])),
            Err(Error::Visual)
        );
    }
}

#[test]
fn stalled_consumer_returns_credits_and_preserves_commands() {
    let id = Ids::default().allocate();
    let initial = delta(1, vec![Op::Create(id, panel(1))]);
    for (limit, budget) in [(2, 1024 * 1024), (8, initial.bytes() * 2)] {
        let (resume, gate) = mpsc::channel();
        let (sent, received) = mpsc::channel();
        let mut worker = Worker::spawn(
            limit,
            budget,
            || {},
            move |scene, _, ops| {
                if scene.epoch == 1 {
                    gate.recv_timeout(Duration::from_secs(3)).unwrap();
                }
                let command = ops.iter().find_map(|op| {
                    if let Op::Animate(_, command) = op {
                        Some(*command)
                    } else {
                        None
                    }
                });
                sent.send((scene.epoch, scene.visual(id).unwrap().color, command))
                    .unwrap();
                Ok(())
            },
        );
        worker.offer(initial.clone()).unwrap();
        worker.offer(delta(2, vec![Op::Animate(id, 42)])).unwrap();
        for epoch in 3..=1000 {
            worker
                .offer(delta(epoch, vec![Op::Set(id, panel(epoch as u32))]))
                .unwrap();
        }
        let ordered = worker
            .offer(delta(1001, vec![Op::Animate(id, 43)]))
            .unwrap_err();
        assert_eq!(worker.queued(), 2);
        assert!(worker.bytes() <= budget && worker.pending_bytes() <= budget);
        println!(
            "queue {} bytes {}, pending {}",
            worker.queued(),
            worker.bytes(),
            worker.pending_bytes()
        );
        resume.send(()).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        while worker.queued() > 0 {
            assert!(Instant::now() < deadline);
            if let Some(event) = worker.poll() {
                assert!(matches!(event, Event::Applied { result: Ok(()), .. }));
            }
            std::thread::yield_now();
        }
        worker.offer(ordered).unwrap();
        for expected in [
            (1, 1, None),
            (2, 1, Some(42)),
            (1000, 1000, None),
            (1001, 1000, Some(43)),
        ] {
            assert_eq!(
                received.recv_timeout(Duration::from_secs(2)).unwrap(),
                expected
            )
        }
    }
}

#[test]
fn shared_edges_snap_once_at_fractional_scales() {
    use syna_render::raster_rect;
    use syna_scene::{Rect, Size};
    for scale in [1., 1.25, 1.5, 2.] {
        let left = Rect {
            x: 0.,
            y: 0.,
            size: Size {
                width: 80.375,
                height: 20.,
            },
        };
        let right = Rect { x: 80.375, ..left };
        let first = raster_rect(left, scale);
        let second = raster_rect(right, scale);
        assert_eq!(first.x1, second.x0);
        assert_eq!(
            first.width() + second.width(),
            f64::from((160.75_f32 * scale).round())
        );
    }
}
