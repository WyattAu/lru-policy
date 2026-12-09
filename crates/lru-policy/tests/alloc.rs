//! The allocation contract: after warming up to capacity, steady-state
//! operations allocate nothing.
//!
//! A counting global allocator is the only way to observe the contract. The
//! `unsafe impl GlobalAlloc` below is confined to this test binary and is the
//! standard test-harness exception to the crate's `unsafe_code` deny; the
//! counter only records allocations made by the thread that opted in, so the
//! libtest harness and any parallel tests cannot pollute the measurement.

#![allow(unsafe_code)] // test-only counting allocator; justified above

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::sync::atomic::{AtomicUsize, Ordering};

use lru_policy::Lru;

thread_local! {
    /// Whether the current thread's allocations are being counted.
    static TRACK: Cell<bool> = const { Cell::new(false) };
}

static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn count() {
    if TRACK.try_with(Cell::get).unwrap_or(false) {
        ALLOCATIONS.fetch_add(1, Ordering::Relaxed);
    }
}

// SAFETY: forwards every operation to the system allocator unchanged; the
// only added behavior is a counter increment.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc(layout)
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        System.dealloc(ptr, layout);
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        count();
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        count();
        System.realloc(ptr, layout, new_size)
    }
}

#[global_allocator]
static GLOBAL: Counting = Counting;

#[test]
fn steady_state_operations_do_not_allocate() {
    let mut lru = Lru::with_capacity(8);
    for key in 0..8u32 {
        lru.touch(key);
    }

    TRACK.with(|track| track.set(true));
    let before = ALLOCATIONS.load(Ordering::Relaxed);

    for key in 0..64u32 {
        lru.touch(key); // insert + evict at steady state
        assert!(lru.contains(&key));
        assert_eq!(lru.iter_recency().count(), 8);
    }

    let after = ALLOCATIONS.load(Ordering::Relaxed);
    TRACK.with(|track| track.set(false));
    assert_eq!(after, before, "steady-state operations must not allocate");
}
