//! Count live allocations across all Rust threads, including short peaks.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

#[cfg_attr(any(target_os = "android", target_os = "ios"), global_allocator)]
static ALLOCATOR: Worker = Worker;
struct Worker;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

pub(super) fn begin() {
    PEAK.store(LIVE.load(Relaxed), Relaxed);
}

pub(super) fn usage() -> (usize, usize) {
    (LIVE.load(Relaxed), PEAK.load(Relaxed))
}

fn charge(size: usize) {
    let total = LIVE.fetch_add(size, Relaxed).saturating_add(size);
    // Only the Android service loads this library. On Apple devices the
    // worker shares the UI process, so reject at the next safe checkpoint.
    if cfg!(target_os = "android") && total > super::MEMORY {
        std::process::abort();
    }
    PEAK.fetch_max(total, Relaxed);
}

fn release(size: usize) {
    LIVE.fetch_sub(size, Relaxed);
}

// SAFETY: delegate the original layouts to System, never allocate or unwind
// in accounting, and retain the old charge if realloc fails.
unsafe impl GlobalAlloc for Worker {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        charge(layout.size());
        // SAFETY: layout is unchanged from the allocator call.
        let ptr = unsafe { System.alloc(layout) };
        if ptr.is_null() {
            release(layout.size());
        }
        ptr
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: ptr is a live System allocation with this layout.
        unsafe { System.dealloc(ptr, layout) };
        release(layout.size());
    }

    unsafe fn realloc(&self, ptr: *mut u8, old: Layout, new: usize) -> *mut u8 {
        let growth = new.saturating_sub(old.size());
        charge(growth);
        // SAFETY: ptr, layout and size obey the caller's realloc contract.
        let result = unsafe { System.realloc(ptr, old, new) };
        if result.is_null() {
            release(growth);
        } else {
            release(old.size().saturating_sub(new));
        }
        result
    }
}

#[cfg(all(test, not(any(target_os = "android", target_os = "ios"))))]
#[test]
fn realloc_and_release_keep_the_peak_until_the_next_job() {
    // On a host, only this test uses the worker allocator.
    let small = Layout::from_size_align(32, 8).unwrap();
    let big = Layout::from_size_align(96, 8).unwrap();
    begin();
    // SAFETY: the layouts match the corresponding allocations, with the
    // same alignment. Each pointer is replaced or freed exactly once.
    unsafe {
        let ptr = ALLOCATOR.alloc(small);
        assert!(!ptr.is_null());
        let grown = ALLOCATOR.realloc(ptr, small, big.size());
        assert!(!grown.is_null());
        assert_eq!(usage(), (96, 96));
        let shrunk = ALLOCATOR.realloc(grown, big, small.size());
        assert!(!shrunk.is_null());
        assert_eq!(usage(), (32, 96));
        ALLOCATOR.dealloc(shrunk, small);
    }
    assert_eq!(usage(), (0, 96));
    begin();
    assert_eq!(usage(), (0, 0));
}
