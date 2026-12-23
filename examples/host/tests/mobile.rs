use {
    host_demo::Counter,
    std::{cell::Cell, rc::Rc},
    syna_host::cpu::{self, Status},
};

#[test]
fn mobile_surface_dispatches_touch_skips_idle_and_restores_after_pause() {
    let count = Rc::new(Cell::new(0));
    let observed = count.clone();
    let id = cpu::mount(Counter::touch().on_change(move |value| observed.set(value)));
    let mut pixels = vec![0; 360 * 180 * 4];
    let draw = |pixels: &mut [u8]| cpu::tick(id, 360, 180, 1.5, pixels);
    assert_eq!(draw(&mut pixels), Status::Idle);
    cpu::active(id, true);
    assert_eq!(draw(&mut pixels), Status::Drawn);
    cpu::presented(id);
    assert!(pixels.as_chunks::<4>().0.contains(&[24, 38, 52, 255]));
    let initial = pixels.clone();
    pixels.fill(17);
    assert_eq!(draw(&mut pixels), Status::Idle);
    assert!(pixels.iter().all(|&value| value == 17));

    cpu::touch(id, 0, 20., 10.);
    cpu::touch(id, 0, 30., 10.);
    assert_eq!(draw(&mut pixels), Status::Drawn);
    cpu::presented(id);
    assert_ne!(pixels, initial);
    assert_eq!(count.get(), 1);

    cpu::active(id, false);
    cpu::touch(id, 0, 20., 10.);
    assert_eq!(draw(&mut pixels), Status::Idle);
    cpu::active(id, true);
    let resized = || cpu::tick(id, 180, 360, 1., &mut vec![0; 360 * 180 * 4]);
    assert_eq!(resized(), Status::Drawn);
    cpu::presented(id);
    assert_eq!(count.get(), 1);
    cpu::touch(id, 0, 10., 20.);
    cpu::touch(id, 1, 10., 20.);
    assert_eq!(resized(), Status::Drawn);
    assert_eq!(count.get(), 2);

    cpu::close(id);
    assert_eq!(draw(&mut pixels), Status::Invalid);
}

#[test]
fn invalid_buffers_and_wrong_thread_handles_are_rejected() {
    let id = cpu::mount(Counter::touch());
    cpu::active(id, true);
    for (width, height, scale) in [
        (0, 1, 1.),
        (1, 1, f32::NAN),
        (1, 1, 0.),
        (2, 1, 1.),
        (65536, 65536, 1.),
    ] {
        assert_eq!(
            cpu::tick(id, width, height, scale, &mut [0; 4]),
            Status::Invalid
        );
    }
    assert_eq!(
        std::thread::spawn(move || cpu::tick(id, 1, 1, 1., &mut [0; 4]))
            .join()
            .unwrap(),
        Status::Invalid
    );
    cpu::close(id);
}

#[test]
fn skipped_surface_retries_the_same_scene_then_falls_back_without_remounting() {
    let count = Rc::new(Cell::new(0));
    let observed = count.clone();
    let id = cpu::mount(Counter::touch().on_change(move |value| observed.set(value)));
    cpu::active(id, true);
    let mut epoch = None;
    for accepted in [false, true] {
        let status = cpu::tick_with(id, 360, 180, 1., |scene| {
            assert_eq!(*epoch.get_or_insert(scene.epoch), scene.epoch);
            accepted
        });
        assert_eq!(
            status,
            if accepted {
                Status::Drawn
            } else {
                Status::Idle
            }
        );
    }
    cpu::presented(id);
    assert_eq!(
        cpu::tick_with(id, 360, 180, 1., |_| panic!("idle draw")),
        Status::Idle
    );
    cpu::touch(id, 0, 20., 10.);
    cpu::touch(id, 1, 20., 10.);
    assert_eq!(cpu::tick_with(id, 360, 180, 1., |_| false), Status::Idle);
    let mut pixels = vec![0; 360 * 180 * 4];
    assert_eq!(cpu::tick(id, 360, 180, 1., &mut pixels), Status::Drawn);
    assert!(pixels.iter().any(|&byte| byte != 0));
    assert_eq!(count.get(), 1);
    cpu::presented(id);
    assert_eq!(cpu::tick(id, 360, 180, 1., &mut pixels), Status::Idle);
    cpu::close(id);
}
