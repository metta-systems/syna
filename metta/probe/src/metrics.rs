//! Per-process diagnostics for the board probe. Keep the hot path allocation-free.
use {
    crate::{STACK_BASE, STACK_TOP},
    core::{
        alloc::{GlobalAlloc, Layout},
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    },
    libheap::Heap,
};

pub static POOL: Heap = Heap::new();
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

pub struct MeteredHeap;

fn account(previous: usize, current: usize) {
    if current > previous {
        let added = current - previous;
        PEAK.fetch_max(LIVE.fetch_add(added, Relaxed) + added, Relaxed);
    } else {
        LIVE.fetch_sub(previous - current, Relaxed);
    }
}

// SAFETY: forward all allocation contracts unchanged to the same pool.
// The counters allocate nothing and only track successful requests.
unsafe impl GlobalAlloc for MeteredHeap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let block = unsafe { POOL.alloc(layout) };
        if !block.is_null() {
            account(0, layout.size());
        }
        block
    }

    unsafe fn dealloc(&self, block: *mut u8, layout: Layout) {
        unsafe { POOL.dealloc(block, layout) };
        account(layout.size(), 0);
    }

    unsafe fn realloc(&self, block: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        let resized = unsafe { POOL.realloc(block, layout, size) };
        if !resized.is_null() {
            account(layout.size(), size);
        }
        resized
    }
}

pub fn memory(client: &str) {
    // The stack grows downward. Scan the painted frame without creating
    // references to live stack objects or reading uninitialized Rust values.
    let mut address = STACK_BASE;
    // SAFETY: the entire frame remains mapped. Stop before the current SP.
    unsafe {
        core::arch::asm!(
            "2:",
            "mov {word}, sp",
            "cmp {address}, {word}",
            "b.hs 3f",
            "ldr {word}, [{address}]",
            "cmp {word}, {paint}",
            "b.ne 3f",
            "add {address}, {address}, #8",
            "b 2b",
            "3:",
            address = inout(reg) address,
            word = out(reg) _,
            paint = in(reg) 0xa5a5_a5a5_a5a5_a5a5u64,
            options(readonly, nostack),
        );
    }
    log::info!(
        "{client} heap_live={} heap_peak={} stack_used={}",
        LIVE.load(Relaxed),
        PEAK.load(Relaxed),
        STACK_TOP - address
    );
}

#[derive(Default)]
pub struct Measurements {
    pub idle_returns: u64,
    pub empty_returns: u64,
    pub update_ns: u64,
    pub submit_ns: u64,
    pub bytes: u64,
    pub commits: u64,
    samples: usize,
    latency: [[u64; 32]; 4],
}

impl Measurements {
    pub fn record(&mut self, timestamp: u64, committed: u64) {
        if timestamp != 0 && timestamp <= committed {
            let recent = self.latency.as_flattened_mut();
            recent[self.samples % recent.len()] = committed - timestamp;
            self.samples += 1;
        }
    }

    pub fn report(&self) {
        memory("counter");
        log::info!(
            "idle_returns={} empty={} commits={} bytes={}",
            self.idle_returns,
            self.empty_returns,
            self.commits,
            self.bytes
        );
        log::info!("update_ns={} submit_ns={}", self.update_ns, self.submit_ns);
        let mut recent = self.latency;
        let count = self.samples.min(recent.as_flattened().len());
        if count > 0 {
            let sorted = &mut recent.as_flattened_mut()[..count];
            sorted.sort_unstable();
            let percentile = |rank: usize| sorted[(count * rank).div_ceil(100) - 1];
            log::info!(
                "input_commit_ns n={count} p50={} p95={} p99={}",
                percentile(50),
                percentile(95),
                percentile(99)
            );
        }
    }
}
