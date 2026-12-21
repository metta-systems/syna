use {
    core::{
        alloc::{GlobalAlloc, Layout},
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    },
    std::alloc::System,
};
// Count process-wide Rust heap requests, including renderer threads.
struct Heap;

#[global_allocator]
static HEAP: Heap = Heap;
static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// SAFETY: every allocation and deallocation forwards the original layout
// and pointer to System. The counters never allocate or inspect the memory.
unsafe impl GlobalAlloc for Heap {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let pointer = unsafe { System.alloc(layout) };
        if !pointer.is_null() {
            ALLOCATIONS.fetch_add(1, Relaxed);
            let previous = LIVE.fetch_add(layout.size(), Relaxed);
            PEAK.fetch_max(previous + layout.size(), Relaxed);
        }
        pointer
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Relaxed);
        unsafe { System.dealloc(pointer, layout) };
    }
}

pub fn reset() {
    ALLOCATIONS.store(0, Relaxed);
    PEAK.store(live(), Relaxed);
}

pub fn counters() -> (usize, usize) {
    (ALLOCATIONS.load(Relaxed), PEAK.load(Relaxed))
}

pub fn live() -> usize {
    LIVE.load(Relaxed)
}
