use {
    core::time::Duration,
    std::{sync::mpsc, time::Instant},
    syna_render::{Event, OfferError, Retirement, Worker, cpu_frame},
    syna_scene::{Error, Ids, Op, Paint, Rect, Scene, Size, Transaction, Visual},
};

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
        let OfferError::Busy(ordered) = worker
            .offer(delta(1001, vec![Op::Animate(id, 43)]))
            .unwrap_err()
        else {
            panic!("expected temporary congestion")
        };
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
    use {
        syna_render::raster_rect,
        syna_scene::{Rect, Size},
    };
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

const HOST_BUDGET: usize = 2 * 1024 * 1024;

fn oversized_scene() -> Scene {
    let mut ids = Ids::default();
    let mut scene = Scene::default();
    for epoch in 1..=2 {
        let creates = (0..10_000)
            .map(|_| Op::Create(ids.allocate(), panel(0xff)))
            .collect();
        let journal = delta(epoch, creates);
        assert!(journal.bytes() <= HOST_BUDGET);
        scene.apply(&journal).unwrap();
    }
    scene
}

#[test]
fn individually_small_deltas_can_require_an_oversized_snapshot() {
    let scene = oversized_scene();
    let snapshot = scene.snapshot();
    assert!(snapshot.bytes() > HOST_BUDGET);
    let (sent, received) = mpsc::channel();
    let mut worker = Worker::spawn(
        2,
        HOST_BUDGET,
        || {},
        move |scene, _, _| {
            sent.send(scene.clone()).unwrap();
            Ok(())
        },
    );
    let total = snapshot.bytes();
    worker.offer(snapshot).unwrap();
    assert_eq!(worker.staging_bytes(), total);
    assert!(matches!(
        worker.offer(delta(3, vec![])),
        Err(OfferError::Busy(_))
    ));
    assert_eq!(drain_transfer(&mut worker), (1, Ok(())));
    assert_eq!(
        received.recv_timeout(Duration::from_secs(3)).unwrap(),
        scene
    );
}

fn drain_transfer(worker: &mut Worker) -> (usize, Result<(), Error>) {
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut credits = 0;
    loop {
        assert!(Instant::now() < deadline);
        assert!(worker.bytes() <= worker.byte_limit());
        assert_eq!(worker.queued(), 1);
        match worker.poll() {
            Some(Event::Staged { bytes }) => {
                assert!(bytes <= worker.byte_limit());
                credits += 1;
            }
            Some(Event::Applied { result, .. }) => {
                assert_eq!(
                    (worker.queued(), worker.bytes(), worker.staging_bytes()),
                    (0, 0, 0)
                );
                return (credits, result);
            }
            None => std::thread::yield_now(),
            event => panic!("unexpected event {event:?}"),
        }
    }
}

#[test]
fn oversized_resource_is_validated_once_after_transfer() {
    let mut worker = Worker::spawn(
        2,
        HOST_BUDGET,
        || {},
        |_, _, _| panic!("invalid font rendered"),
    );
    let resource = Op::Load(1, vec![0; HOST_BUDGET + 1].into());
    worker.offer(delta(1, vec![resource])).unwrap();
    assert_eq!(drain_transfer(&mut worker), (1, Err(Error::Resource)));
}

#[test]
fn permanent_rejection_needs_no_wakeup_or_retry() {
    let mut worker = Worker::spawn(1, 512, || panic!("unexpected wake"), |_, _, _| Ok(()))
        .with_staging_limit(1024);
    let resource = Op::Load(1, vec![0; 1024].into());
    assert!(matches!(
        worker.offer(delta(1, vec![resource])),
        Err(OfferError::TooLarge { limit: 1024, .. })
    ));
    assert_eq!(
        (worker.queued(), worker.bytes(), worker.staging_bytes()),
        (0, 0, 0)
    );
    let mut tiny = Worker::spawn(1, 1, || {}, |_, _, _| Ok(()));
    assert!(matches!(
        tiny.offer(delta(1, vec![])),
        Err(OfferError::BudgetTooSmall { .. })
    ));
}

#[test]
fn dropping_a_partial_epoch_never_renders_its_prefix() {
    let (wake, credits) = mpsc::channel();
    let (sent, received) = mpsc::channel();
    let mut worker = Worker::spawn(
        1,
        512,
        move || wake.send(()).unwrap(),
        move |scene, _, _| {
            sent.send(scene.epoch).unwrap();
            Ok(())
        },
    );
    let mut ids = Ids::default();
    let ops = (0..100)
        .map(|_| Op::Create(ids.allocate(), panel(1)))
        .collect();
    worker.offer(delta(1, ops)).unwrap();
    credits.recv_timeout(Duration::from_secs(3)).unwrap();
    // Withhold the first credit so the sender cannot finish.
    drop(worker);
    assert!(matches!(
        received.try_recv(),
        Err(mpsc::TryRecvError::Disconnected)
    ));
}

#[test]
fn invalid_final_chunk_leaves_the_previous_scene_intact() {
    let (send, received) = mpsc::channel();
    let mut worker = Worker::spawn(
        1,
        512,
        || {},
        move |scene, _, _| {
            send.send(scene.clone()).unwrap();
            Ok(())
        },
    );
    let id = Ids::default().allocate();
    worker
        .offer(delta(1, vec![Op::Create(id, panel(1))]))
        .unwrap();
    assert_eq!(drain_transfer(&mut worker), (0, Ok(())));
    let mut ops = vec![Op::Set(id, panel(2)); 30];
    ops.push(Op::Create(id, panel(3)));
    worker.offer(delta(2, ops)).unwrap();
    let (credits, result) = drain_transfer(&mut worker);
    assert!(credits > 0);
    assert_eq!(result, Err(Error::Visual));
    worker.offer(delta(2, vec![Op::Animate(id, 1)])).unwrap();
    assert_eq!(drain_transfer(&mut worker), (0, Ok(())));
    for epoch in [1, 2] {
        let scene = received.recv_timeout(Duration::from_secs(3)).unwrap();
        assert_eq!(scene.epoch, epoch);
        assert_eq!(scene.visual(id).unwrap().color, 1);
    }
}

#[test]
fn exact_one_operation_budget_drains_prior_work_before_staging() {
    let id = Ids::default().allocate();
    let first = delta(1, vec![Op::Create(id, panel(1))]);
    let budget = first.bytes();
    let mut worker = Worker::spawn(2, budget, || {}, |_, _, _| Ok(()));
    worker.offer(first).unwrap();
    let second = delta(2, vec![Op::Set(id, panel(2)), Op::Set(id, panel(3))]);
    worker.offer(second).unwrap();
    assert_eq!(worker.queued(), 1);
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        assert!(Instant::now() < deadline);
        if let Some(event) = worker.poll() {
            assert!(matches!(
                event,
                Event::Applied {
                    epoch: 1,
                    result: Ok(()),
                    ..
                }
            ));
            break;
        }
        std::thread::yield_now();
    }
    assert_eq!(drain_transfer(&mut worker), (1, Ok(())));
}

#[test]
fn command_overflow_rejects_the_entire_batch_until_acknowledged() {
    let id = Ids::default().allocate();
    let mut commands = syna_render::AnimationCommands::default();
    let limit = 2 * size_of::<Op>();
    commands
        .record(&delta(1, vec![Op::Animate(id, 1)]), limit)
        .unwrap();
    let batch = delta(2, vec![Op::Animate(id, 2), Op::Animate(id, 3)]);
    assert!(commands.record(&batch, limit).is_err());
    commands.acknowledge(1);
    commands.record(&batch, limit).unwrap();
}

#[test]
fn a_new_generation_cannot_alias_a_live_slot_in_a_transaction() {
    let mut ids = Ids::default();
    let first = ids.allocate();
    let other = ids.allocate();
    ids.retire(first);
    let replacement = ids.allocate();
    assert!(first.same_slot(replacement));
    let mut scene = Scene::default();
    let collision = delta(
        1,
        vec![
            Op::Create(first, panel(1)),
            Op::Create(other, panel(2)),
            Op::Create(replacement, panel(3)),
        ],
    );
    assert_eq!(scene.apply(&collision), Err(Error::Visual));
    assert_eq!(scene, Scene::default());
}

#[test]
fn worker_animates_a_single_epoch_while_ui_is_stalled_then_sleeps() {
    use {
        syna_animation::{Timing, Track},
        syna_scene::Motion,
    };
    let id = Ids::default().allocate();
    let (sender, receiver) = mpsc::channel();
    let mut worker = Worker::spawn(
        2,
        4096,
        || {},
        move |scene, damage, ops| {
            assert_eq!(scene.epoch, 1);
            assert!(!damage.is_empty());
            sender
                .send((scene.visual(id).unwrap().translation[0], ops.len()))
                .unwrap();
            Ok(())
        },
    );
    let mut visual = panel(0xffffffff);
    visual.translation = [30., 0.];
    let track =
        Track::new(worker.elapsed(), [0., 0.]).then(visual.translation, Timing::millis(160));
    worker
        .offer(delta(
            1,
            vec![
                Op::Create(id, visual),
                Op::Motion(
                    id,
                    Motion {
                        offset: Some(track),
                        ..Default::default()
                    }
                    .into(),
                ),
            ],
        ))
        .unwrap();
    // Deliberately do not poll credits or submit model updates.
    std::thread::sleep(Duration::from_millis(210));
    let mut samples = vec![];
    loop {
        let (position, commands) = receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        assert_eq!(commands, if samples.is_empty() { 2 } else { 0 });
        samples.push(position);
        if position == 30. {
            break;
        }
    }
    assert!(samples.len() > 2 && samples.windows(2).all(|pair| pair[0] <= pair[1]));
    assert_eq!(
        receiver.recv_timeout(Duration::from_millis(35)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    assert!(matches!(
        worker.poll(),
        Some(Event::Applied {
            epoch: 1,
            result: Ok(()),
            ..
        })
    ));
    assert!(worker.poll().is_none());
}

#[test]
fn motion_recovery_and_removal_are_atomic_and_generation_safe() {
    use {
        syna_animation::{Rgba, Timing, Track},
        syna_scene::Motion,
    };
    let mut ids = Ids::default();
    let id = ids.allocate();
    let mut model = Scene::default();
    let motion = Motion {
        color: Some(Track::new(Duration::ZERO, Rgba(0)).then(Rgba(42), Timing::millis(200))),
        ..Default::default()
    };
    model
        .apply(&delta(
            1,
            vec![
                Op::Create(id, panel(42)),
                Op::Motion(id, motion.clone().into()),
            ],
        ))
        .unwrap();
    let mut recovered = Scene::default();
    recovered.apply(&model.snapshot()).unwrap();
    assert_eq!(
        model.sample(Duration::from_millis(80)),
        recovered.sample(Duration::from_millis(80))
    );
    let invalid = delta(
        2,
        vec![Op::Set(id, panel(43)), Op::Motion(id, motion.into())],
    );
    assert_eq!(model.apply(&invalid), Err(Error::Geometry));
    assert_eq!(model, recovered);
    model.apply(&delta(2, vec![Op::Destroy(id)])).unwrap();
    ids.retire(id);
    let next = ids.allocate();
    assert!(next.same_slot(id));
    model
        .apply(&delta(3, vec![Op::Create(next, panel(12))]))
        .unwrap();
    assert!(model.sample(Duration::from_millis(90)).is_none());
}

#[test]
fn timeline_respects_queue_budget_and_occlusion_catches_up_on_expose() {
    use {
        syna_animation::{Rgba, Timing, Track},
        syna_scene::Motion,
    };
    let id = Ids::default().allocate();
    let (sender, receiver) = mpsc::channel();
    let mut worker = Worker::spawn(
        1,
        4096,
        || {},
        move |scene, _, _| {
            sender.send(scene.visual(id).unwrap().color).unwrap();
            Ok(())
        },
    );
    let build = |start| {
        let track = Track::new(start, Rgba(0)).then(Rgba(u32::MAX), Timing::millis(100));
        delta(
            1,
            vec![
                Op::Create(id, panel(u32::MAX)),
                Op::Motion(
                    id,
                    Motion {
                        color: Some(track),
                        ..Default::default()
                    }
                    .into(),
                ),
            ],
        )
    };
    let journal = build(Duration::ZERO);
    let minimum = size_of::<Transaction>() + journal.ops[1].bytes();
    let mut small = Worker::spawn(1, minimum - 1, || {}, |_, _, _| Ok(()));
    assert!(matches!(
        small.offer(journal),
        Err(OfferError::BudgetTooSmall { minimum: actual, .. }) if actual == minimum
    ));
    worker.set_occluded(true);
    worker.offer(build(worker.elapsed())).unwrap();
    receiver.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(matches!(worker.poll(), Some(Event::Applied { .. })));
    assert_eq!(
        receiver.recv_timeout(Duration::from_millis(130)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    worker.set_occluded(false);
    assert_eq!(
        receiver.recv_timeout(Duration::from_secs(2)).unwrap(),
        u32::MAX
    );
}

#[test]
fn unchanged_timer_samples_skip_draws_but_an_explicit_expose_still_presents() {
    use {
        syna_animation::{Rgba, Timing, Track},
        syna_scene::Motion,
    };
    let id = Ids::default().allocate();
    let (sender, receiver) = mpsc::channel();
    let mut worker = Worker::spawn(
        1,
        4096,
        || {},
        move |_, damage, _| {
            sender.send(damage.len()).unwrap();
            Ok(())
        },
    );
    let hold = Track::new(worker.elapsed(), Rgba(42)).then(Rgba(42), Timing::millis(80));
    let motion = Motion {
        color: Some(hold),
        ..Default::default()
    };
    worker
        .offer(delta(
            1,
            vec![Op::Create(id, panel(42)), Op::Motion(id, motion.into())],
        ))
        .unwrap();
    assert!(receiver.recv_timeout(Duration::from_secs(2)).unwrap() > 0);
    assert!(matches!(worker.poll(), Some(Event::Applied { .. })));
    assert_eq!(
        receiver.recv_timeout(Duration::from_millis(110)),
        Err(mpsc::RecvTimeoutError::Timeout)
    );
    worker.request_redraw();
    assert_eq!(receiver.recv_timeout(Duration::from_secs(2)).unwrap(), 0);
}

#[test]
#[ignore = "release recovery timing, run in a separate process"]
fn phase35_staged_recovery() {
    let scene = std::sync::Arc::new(oversized_scene());
    let mut snapshots = Vec::new();
    let mut recoveries = Vec::new();
    let mut shutdowns = Vec::new();
    for step in 0..=100 {
        let expected = scene.clone();
        let (sender, receiver) = mpsc::channel();
        let mut worker = Worker::spawn(
            2,
            HOST_BUDGET,
            || {},
            move |published, _, _| {
                sender.send(published == expected.as_ref()).unwrap();
                Ok(())
            },
        );
        // A missing base epoch forces a full snapshot on the fresh worker.
        worker.offer(delta(2, vec![])).unwrap();
        assert_eq!(drain_transfer(&mut worker), (0, Err(Error::Epoch)));
        let start = Instant::now();
        let snapshot = scene.snapshot();
        let built = start.elapsed();
        let bytes = snapshot.bytes();
        worker.offer(snapshot).unwrap();
        assert_eq!(worker.staging_bytes(), bytes);
        assert_eq!(drain_transfer(&mut worker), (1, Ok(())));
        let elapsed = start.elapsed();
        assert!(receiver.recv_timeout(Duration::from_secs(5)).unwrap());
        let closing = Instant::now();
        drop(worker);
        let shutdown = closing.elapsed();
        if step == 0 {
            println!("snapshot bytes={bytes} chunks=2");
        } else {
            snapshots.push(built);
            recoveries.push(elapsed);
            shutdowns.push(shutdown);
        }
    }
    for (name, mut samples) in [
        ("snapshot", snapshots),
        ("through-apply", recoveries),
        ("shutdown", shutdowns),
    ] {
        samples.sort_unstable();
        println!(
            "{name} p50={:?} p95={:?} p99={:?} max={:?} over={}",
            samples[49],
            samples[94],
            samples[98],
            samples[99],
            samples
                .iter()
                .filter(|sample| sample.as_nanos() * 120 > 1_000_000_000)
                .count()
        );
    }
}
