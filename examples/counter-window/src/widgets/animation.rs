use super::*;

fn pointer(at: Duration, change: PointerChange, position: [f32; 2]) -> InputEvent {
    InputEvent {
        at,
        modifiers: Default::default(),
        input: Input::Pointer {
            kind: Default::default(),
            id: 0,
            position,
            change,
        },
    }
}

/// Drive the same UI with synthetic deadlines, independent of rasterization time.
pub fn replay(gpu: bool) -> Result<(), String> {
    let mut counter = WidgetCounter::live(false);
    let mut scene = syna::scene::Scene::default();
    let mut renderer = if gpu {
        Some(syna::wgpu::Gpu::offscreen(640, 360)?)
    } else {
        None
    };
    let mut width = 640;
    let down = PointerChange::Down(PointerButton::Primary);
    let up = PointerChange::Up(PointerButton::Primary);
    // The first release is inside the resting bounds but above the moved control.
    let mut events = [
        (0, None),
        (10, Some((PointerChange::Move, [210., 225.]))),
        (70, Some((down, [210., 225.]))),
        (150, Some((up, [210., 197.]))),
        (190, Some((down, [210., 225.]))),
        (230, None),
        (270, Some((up, [240., 240.]))),
        (900, None),
    ]
    .into_iter()
    .map(|(time, event)| (Duration::from_millis(time), event))
    .peekable();
    let mut previous = Duration::ZERO;
    let mut deadline: Option<Duration> = None;
    println!("time_us,interval_us,lateness_us,cause,count,measured,arranged,submitted,next_us");
    while let Some(&(event_time, _)) = events.peek() {
        let mut now = deadline.map_or(event_time, |due| due.min(event_time));
        // Simulate one stalled wakeup during the count reveal.
        if now.as_millis() == 303 {
            now = Duration::from_millis(350);
        }
        let cause = if now == event_time {
            if let Some((change, point)) = events.next().unwrap().1 {
                counter.input(&pointer(now, change, point));
                "input"
            } else if now.as_millis() == 230 {
                width = 720;
                if let Some(gpu) = &mut renderer {
                    gpu.resize(width, 420);
                }
                "resize"
            } else if now.is_zero() {
                "startup"
            } else {
                "idle_probe"
            }
        } else {
            "timer"
        };
        let height = if width == 640 { 360 } else { 420 };
        let (stats, journal) = counter.update_at(width as f32, height as f32, now);
        assert_eq!(
            counter.count(),
            u64::from(now.as_millis() >= 270),
            "{now:?}"
        );
        if !matches!(now.as_millis(), 0 | 230 | 270) {
            assert_eq!((stats.measured, stats.arranged), (0, 0));
        }
        let late = deadline.map_or(Duration::ZERO, |due| now.saturating_sub(due));
        if cause == "idle_probe" {
            assert!(deadline.is_none() && journal.is_none());
        }
        deadline = stats.next_deadline;
        assert!(deadline.is_none_or(|next| next > now));
        println!(
            "{},{},{},{cause},{},{},{},{},{}",
            now.as_micros(),
            (now - previous).as_micros(),
            late.as_micros(),
            counter.count(),
            stats.measured,
            stats.arranged,
            u8::from(journal.is_some()),
            deadline.map_or(0, |next| next.as_micros())
        );
        previous = now;
        let Some(transaction) = journal else { continue };
        let damage = scene.apply(&transaction).unwrap();
        assert_eq!(&scene, counter.extractor.scene());
        let cpu = syna::render::cpu_frame(&scene, width as u16, height as u16);
        let pixels = cpu.data_as_u8_slice();
        let geometry = counter
            .ui
            .layout
            .paint_geometry(&counter.ui.world, counter.increment.0)
            .unwrap()
            .in_window(None);
        let x = geometry.bounds.x.round() as usize;
        let y = geometry.bounds.y.round() as usize;
        let border = (y * width as usize + x) * 4;
        let face = border + 4 * (width as usize * 4 + 4);
        if counter.ui.semantics(counter.increment.0).unwrap().focused {
            assert_eq!(pixels[border..border + 4], [112, 226, 204, 255]);
        }
        if let Some(gpu) = &mut renderer {
            gpu.draw(&scene, Some(&damage))?;
            let retained = gpu.readback()?;
            for index in [border, face] {
                assert_eq!(
                    retained[index..index + 4],
                    pixels[index..index + 4],
                    "{now:?}"
                );
            }
            gpu.draw(&scene, None)?;
            let full = gpu.readback()?;
            assert!(
                retained
                    .iter()
                    .zip(full)
                    .all(|(left, right)| left.abs_diff(right) <= 1),
                "damage mismatch at {now:?}"
            );
        }
        counter.extractor.retire_through(scene.epoch - 1);
    }
    Ok(())
}

#[test]
fn animated_input_and_resize() {
    replay(false).unwrap();
}

#[test]
fn stalled_worker_recovers_current_presentation_and_ordered_commands() {
    use {
        std::sync::mpsc,
        syna::{
            render::{AnimationCommands, Event, OfferError, Worker},
            scene::Op,
        },
    };
    let (release, gate) = mpsc::channel();
    let (sent, received) = mpsc::channel();
    let (wake, events) = mpsc::channel();
    let timeout = Duration::from_secs(5);
    let mut worker = Worker::spawn(
        1,
        16 * 1024,
        move || wake.send(()).unwrap(),
        move |scene, _, ops| {
            if scene.epoch == 1 {
                gate.recv_timeout(timeout).unwrap();
            }
            let commands = ops
                .iter()
                .filter_map(|op| {
                    if let Op::Animate(_, command) = op {
                        Some(*command)
                    } else {
                        None
                    }
                })
                .collect::<Vec<_>>();
            sent.send((scene.clone(), commands)).unwrap();
            Ok(())
        },
    );
    let mut counter = WidgetCounter::live(false);
    let mut commands = AnimationCommands::default();
    let mut initial = counter.update_at(640., 360., Duration::ZERO).1.unwrap();
    let id = counter
        .extractor
        .id(counter.increment.0, syna::extract::VisualRole::Background)
        .unwrap();
    initial.ops.push(Op::Animate(id, 1));
    commands.record(&initial, worker.staging_limit()).unwrap();
    let font = initial
        .ops
        .iter()
        .find(|op| matches!(op, Op::Load(..)))
        .unwrap()
        .clone();
    assert!(font.bytes() > worker.byte_limit());
    let applied = |worker: &mut Worker| {
        let mut chunks = 0;
        loop {
            events.recv_timeout(timeout).unwrap();
            assert!(worker.bytes() <= worker.byte_limit());
            match worker.poll().unwrap() {
                Event::Staged { .. } => chunks += 1,
                Event::Applied { epoch, result, .. } => {
                    assert!(chunks > 0);
                    return (epoch, result);
                }
                event => panic!("unexpected event {event:?}"),
            }
        }
    };
    worker.offer(initial).unwrap();
    let (epoch, result) = applied(&mut worker);
    result.unwrap();
    commands.acknowledge(epoch);
    // The first render is blocked. Queue a multipart delta with a stale base.
    let at = Duration::from_millis;
    counter.input(&pointer(
        at(10),
        PointerChange::Down(PointerButton::Primary),
        [210., 225.],
    ));
    let mut bad = counter.update_at(640., 360., at(10)).1.unwrap();
    bad.ops.push(font);
    bad.ops.push(Op::Animate(id, 2));
    bad.base = Some(0);
    commands.record(&bad, worker.staging_limit()).unwrap();
    worker.offer(bad).unwrap();
    let mut overflow = counter.update_at(720., 420., at(50)).1.unwrap();
    overflow.ops.push(Op::Animate(id, 3));
    commands.record(&overflow, worker.staging_limit()).unwrap();
    assert!(matches!(worker.offer(overflow), Err(OfferError::Busy(_))));
    assert_eq!(worker.queued(), 1);
    assert_eq!(worker.pending_bytes(), 0);
    assert!(worker.staging_bytes() <= worker.staging_limit());
    counter.input(&pointer(
        at(60),
        PointerChange::Up(PointerButton::Primary),
        [240., 240.],
    ));
    assert_eq!(counter.count(), 1);
    counter.update_at(720., 420., at(60));
    counter.update_at(720., 420., at(120));
    release.send(()).unwrap();
    assert_eq!(applied(&mut worker).1, Err(syna::scene::Error::Epoch));
    worker
        .offer(commands.snapshot(counter.extractor.scene()))
        .unwrap();
    let (epoch, result) = applied(&mut worker);
    result.unwrap();
    commands.acknowledge(epoch);
    assert_eq!(received.recv_timeout(timeout).unwrap().1, [1]);
    let (presented, replayed) = received.recv_timeout(timeout).unwrap();
    assert_eq!(replayed, [2, 3]);
    assert_eq!(&presented, counter.extractor.scene());
    assert_eq!(commands.snapshot(&presented).ops, presented.snapshot().ops);
}

#[test]
fn count_reveal_keeps_bound_text_and_samples_only_presentation() {
    let mut counter = WidgetCounter::live(false);
    let at = Duration::from_millis;
    counter.update_at(640., 360., at(0));
    let label = counter.ui.world.children(counter.column.0).nth(1).unwrap();
    counter.ui.world.set_signal(counter.count, 1).unwrap();
    for (time, opacity, offset) in [(10, 0.25, 5.), (100, 0.90625, 0.625), (190, 1., 0.)] {
        let (stats, _) = counter.update_at(640., 360., at(time));
        let world = &counter.ui.world;
        assert_eq!(world.resolve(label, Label::TEXT).unwrap().value, "Count: 1");
        assert_eq!(
            world.resolve(label, TextStyle::COLOR).unwrap().value,
            0xf4f7ffff
        );
        assert_eq!(
            world.resolve(label, PaintStyle::OPACITY).unwrap().value,
            opacity
        );
        assert_eq!(
            world.resolve(label, PaintStyle::OFFSET).unwrap().value,
            [0., offset]
        );
        assert_eq!(stats.next_deadline.is_some(), time < 190);
        if time > 10 {
            assert_eq!(stats.arranged, 0);
        }
    }
    counter.ui.world.set_signal(counter.count, 2).unwrap();
    counter.update_at(640., 360., at(200));
    counter.ui.reduced_motion = true;
    let (stats, _) = counter.update_at(640., 360., at(205));
    assert!(stats.next_deadline.is_none());
    assert_eq!(
        counter
            .ui
            .world
            .resolve(label, PaintStyle::OPACITY)
            .unwrap()
            .value,
        1.
    );
    assert_eq!(
        counter
            .ui
            .world
            .resolve(label, PaintStyle::OFFSET)
            .unwrap()
            .value,
        [0., 0.]
    );
}
