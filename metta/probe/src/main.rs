//! Check guest startup and run the shared headless counter.
#![no_std]
#![no_main]

extern crate alloc;

use {
    alloc::vec::Vec,
    core::hint::black_box,
    libdevice_driver::driver_init,
    libheap::Heap,
    liblog_client::Logger,
    libobject::{EventCountKey, RawKey},
};

libuser::entry!(main);
include!(concat!(env!("OUT_DIR"), "/imports.rs"));

#[global_allocator]
static HEAP: Heap = Heap::new();
static LOGGER: Logger = Logger::new("syna-probe");

fn main(init_va: u64) -> ! {
    // SAFETY: Kickstart supplies the mapped startup page in x0.
    let init = unsafe { driver_init(init_va) };
    LOGGER.install(log::LevelFilter::Info);
    let first_slot = u32::try_from(init.first_free_slot).unwrap();
    HEAP.carve(init, first_slot, 1, 0x1000_0000)
        .unwrap_or_else(|error| panic!("heap mapping failed: {:?}", error.code()));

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

    let timer = EventCountKey::from_key(RawKey::from_wire(init.event_count));
    loop {
        let _ = timer.await_ge(u64::MAX, EventCountKey::WAIT_INFINITE);
    }
}
