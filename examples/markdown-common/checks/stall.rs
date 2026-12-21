use {
    crate::{SAMPLE, reader::Reader},
    std::time::Instant,
    syna::{Size, wgpu::Gpu},
};

/// Block the producer after each change. Only the worker can produce samples.
pub fn run(
    mut gpu: Gpu,
    before_draw: impl Fn(u64) + Send + 'static,
    visible: fn() -> bool,
    show: impl FnOnce(),
) {
    use {
        core::time::Duration,
        std::sync::mpsc,
        syna::render::{Event, Worker},
    };
    let mut reader = Reader::new(SAMPLE.into());
    reader.resize(Size {
        width: 1000.,
        height: 760.,
    });
    let (sender, receiver) = mpsc::channel();
    let mut worker = Worker::spawn_with_retirement(
        2,
        32 * 1024 * 1024,
        || {},
        move |scene, damage, ops| {
            before_draw(scene.epoch);
            let retired = gpu.draw(scene, Some(damage))?;
            sender
                .send((Instant::now(), scene.epoch, ops.len()))
                .unwrap();
            Ok(retired)
        },
    );
    let initial = reader.frame_at(worker.elapsed(), false).0.unwrap();
    worker.offer(initial).unwrap();
    receiver.recv_timeout(Duration::from_secs(10)).unwrap();
    show();
    // A mapped window may still be occluded. Replay the initial frame until
    // the display confirms visibility, before advancing the animation clock.
    let startup = Instant::now();
    let mut retries = 0;
    while !visible() {
        assert!(
            startup.elapsed() < Duration::from_secs(5),
            "no visible startup frame"
        );
        std::thread::sleep(Duration::from_millis(17));
        if visible() {
            break;
        }
        while let Some(event) = worker.poll() {
            if let Event::Failed(error) = event {
                panic!("startup draw failed: {error}");
            }
        }
        worker.request_redraw();
        receiver.recv_timeout(Duration::from_secs(2)).unwrap();
        retries += 1;
    }
    if retries > 0 {
        println!("startup redraws {retries} in {:?}", startup.elapsed());
    }
    if std::env::var_os("SYNA_SETTLE_WINDOW").is_some() {
        println!("Waiting 320 ms before the first motion");
        std::thread::sleep(Duration::from_millis(320));
    }
    let mut intervals = Vec::new();
    for _ in 0..6 {
        while let Some(event) = worker.poll() {
            if let Event::Retired { through } = event {
                reader.extractor.retire_through(through);
            }
        }
        reader.toggle();
        let delta = reader.frame_at(worker.elapsed(), false).0.unwrap();
        let epoch = delta.epoch;
        worker.offer(delta).unwrap();
        std::thread::sleep(Duration::from_millis(320));
        let frames = receiver.try_iter().collect::<Vec<_>>();
        assert!(frames.len() > 2 && frames.iter().all(|sample| sample.1 == epoch));
        assert!(frames[1..].iter().all(|sample| sample.2 == 0));
        intervals.extend(frames.windows(2).map(|pair| pair[1].0 - pair[0].0));
    }
    intervals.sort_unstable();
    let count = intervals.len();
    let late = intervals
        .iter()
        .filter(|&&gap| gap > Duration::from_millis(12))
        .count();
    println!(
        "{count} worker intervals during six 320 ms stalls, p50 {:?} p95 {:?} p99 {:?}, {late} over 12 ms",
        intervals[count / 2],
        intervals[count * 95 / 100],
        intervals[count * 99 / 100]
    );
}
