//! Check guest startup and run the live compositor counter.
#![no_std]
#![no_main]

extern crate alloc;

mod input;
mod metrics;
mod peer;
mod window;

use {
    alloc::vec::Vec,
    core::{hint::black_box, time::Duration},
    libdevice_driver::{DriverInit, driver_init},
    libheap::FRAME_BYTES,
    liblog_client::Logger,
    libobject::{EventCountKey, RawKey},
    libuser::clock::now_ns,
};

libuser::entry!(main);
include!(concat!(env!("OUT_DIR"), "/imports.rs"));

#[global_allocator]
static HEAP: metrics::MeteredHeap = metrics::MeteredHeap;
static LOGGER: Logger = Logger::new("syna-probe");

// Like Wood, reserve a separate stack Frame below the heap with unmapped
// space below the stack and between the two allocations.
const STACK_BASE: u64 = 0x1000_0000;
const STACK_TOP: u64 = STACK_BASE + FRAME_BYTES;
const HEAP_BASE: u64 = STACK_TOP + FRAME_BYTES;

fn main(init_va: u64) -> ! {
    // SAFETY: Kickstart supplies the mapped startup page in x0.
    let init = unsafe { driver_init(init_va) };
    LOGGER.install(log::LevelFilter::Info);
    let first_slot = u32::try_from(init.first_free_slot).unwrap();
    let heap_slot = libheap::map_frames(init, first_slot, 1, STACK_BASE)
        .unwrap_or_else(|error| panic!("stack mapping failed: {:?}", error.code()));
    let table_slot = metrics::POOL
        .carve(init, heap_slot, 2, HEAP_BASE)
        .unwrap_or_else(|error| panic!("heap mapping failed: {:?}", error.code()));

    // SAFETY: the freshly mapped application stack is exclusive and aligned.
    // The startup page outlives both stacks and run never returns.
    unsafe {
        core::ptr::write_bytes(STACK_BASE as *mut u8, 0xa5, FRAME_BYTES as usize);
        core::arch::asm!(
            "mov sp, {top}",
            "mov x29, xzr",
            "br {entry}",
            top = in(reg) STACK_TOP,
            entry = in(reg) run as extern "C" fn(&'static DriverInit, u32) -> !,
            in("x0") init,
            in("x1") u64::from(table_slot),
            options(noreturn),
        );
    }
}

extern "C" fn run(init: &'static DriverInit, table_slot: u32) -> ! {
    let timer = EventCountKey::from_key(RawKey::from_wire(init.event_count));
    if init.name() == "syna_peer" {
        peer::run(init, table_slot, &timer);
    }
    // Exercise runtime FP instructions and touch every element of the allocation.
    let samples: Vec<f32> = (1..=black_box(1024))
        .map(|index| index as f32 * 0.5)
        .collect();
    let sum: f32 = black_box(&samples).iter().sum();
    assert_eq!(samples.len(), 1024);
    assert_eq!(sum, 262400.0);
    log::info!(
        "syna-probe PASS samples={} sum={}",
        samples.len(),
        sum as u32
    );
    drop(samples);

    let frames = counter::replay();
    log::info!(
        "counter PASS frames={} final={} idle={:?}",
        frames.len(),
        frames[2].output.accessible_name,
        frames[2].passes
    );
    drop(frames);

    counter::widgets::replay();
    log::info!("widgets PASS locale=es pointer=1 keyboard=0 idle");

    let sans = init.resource(0).expect("DejaVu Sans");
    let tamil = init.resource(1).expect("Noto Sans Tamil");
    let shaping = counter::shaping::replay(sans, tamil);
    log::info!("shaping PASS {shaping:016x}");
    let other = peer::find(init, &timer, peer::TITLE);
    let mut window = window::Window::open(
        init,
        table_slot,
        &timer,
        counter::render::SIZE,
        peer::COUNTER,
        None,
    );
    window.check_foreign(other);
    peer::reject_resize(init, window.id());
    log::info!("counter isolation and resize PASS");
    let (pixels, mut counter) = counter::render::start(sans, tamil, |pixels, region| {
        window.present(pixels, region);
    });
    log::info!("window PASS");
    log::info!("pixels PASS {pixels:016x}");

    metrics::memory("counter");
    let mut measurements = metrics::Measurements::default();
    let mut batch = Vec::new();
    let mut ticks = 0u64;
    let mut commits = 0u64;
    let mut copied = 0u64;
    loop {
        window.wait_input(counter.next_deadline, &mut batch);
        let started = now_ns();
        let now = Duration::from_nanos(started);
        if counter.next_deadline.is_none() {
            measurements.idle_returns += 1;
            measurements.empty_returns += u64::from(batch.is_empty());
        }
        // Pause only this client. Other clients and the compositor keep
        // running while USB input exhausts the posted receive buffers.
        if batch.iter().any(|event| input::diagnostic(&event.input)) {
            measurements.report();
            log::info!("counter paused for overflow");
            timer
                .sleep(1_000_000_000)
                .unwrap_or_else(|error| panic!("pause: {:?}", error.code()));
            log::info!("counter resumed");
            continue;
        }
        if batch.is_empty()
            && counter
                .next_deadline
                .is_some_and(|deadline| now >= deadline)
        {
            ticks += 1;
        }
        let value = counter.dispatch(now, &batch, |pixels, region| {
            let submitting = now_ns();
            window.present(pixels, region);
            let committed = now_ns();
            measurements.update_ns += submitting - started;
            measurements.submit_ns += committed - submitting;
            measurements.bytes += (region[2] * region[3] * 4) as u64;
            measurements.commits += 1;
            if let Some(first) = batch.first() {
                measurements.record(first.at.as_nanos() as u64, committed);
            }
            commits += 1;
            copied += (region[2] * region[3]) as u64;
        });
        if let Some(value) = value {
            log::info!("counter value={value}");
        }
        if counter.next_deadline.is_none() {
            log::info!("idle ticks={ticks} commits={commits} pixels={copied}");
            ticks = 0;
            commits = 0;
            copied = 0;
        }
    }
}
