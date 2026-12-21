//! A counting allocator for the tests (ours, the push's group 34): whether
//! the sound threads' ticks allocate or free anything. The original's sound
//! library makes no C-runtime heap call on its mixer's paths (it cuts every
//! object from the one arena it is handed, `0x724792`, and gives it back by
//! `0x724894`); on the Vita, Rust's allocator takes newlib's one malloc lock,
//! which the light workers take for every vector (REPORT-cpu 1.7).
//!
//! It counts `alloc`, `realloc` and `dealloc` only on a thread armed through
//! [`count`], so the tests running beside it on other threads are not
//! counted. A binary has one global allocator: only `pcdrive` declares this,
//! `#[cfg(test)] #[global_allocator]`, and the tests that use it live in its
//! own test module (the probes that include the sound modules without it
//! must still build their tests).
//!
//! Usage: `let (allocs, frees) = alloc_count::count(|| ...);`

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;

/// The system allocator, counted on an armed thread.
pub struct Counting;

thread_local! {
    // Const-initialised and without a destructor, so reading them inside
    // the allocator allocates nothing and never fails.
    static ARMED: Cell<bool> = const { Cell::new(false) };
    static ALLOCS: Cell<u64> = const { Cell::new(0) };
    static FREES: Cell<u64> = const { Cell::new(0) };
}

fn note(counter: &'static std::thread::LocalKey<Cell<u64>>) {
    let armed = ARMED.try_with(Cell::get).unwrap_or(false);
    if armed {
        let _ = counter.try_with(|count| count.set(count.get() + 1));
    }
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(&ALLOCS);
        System.alloc(layout)
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(&ALLOCS);
        System.alloc_zeroed(layout)
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(&ALLOCS);
        System.realloc(pointer, layout, size)
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        note(&FREES);
        System.dealloc(pointer, layout)
    }
}

/// `f` run on this thread armed: the allocations (a `realloc` one) and the
/// frees it made here.
pub fn count(f: impl FnOnce()) -> (u64, u64) {
    ALLOCS.with(|count| count.set(0));
    FREES.with(|count| count.set(0));
    ARMED.with(|armed| armed.set(true));
    f();
    ARMED.with(|armed| armed.set(false));
    (ALLOCS.with(Cell::get), FREES.with(Cell::get))
}

#[cfg(test)]
mod tests {
    /// The count sees an armed thread's vector made and dropped, a growth
    /// as an allocation, and nothing of another thread's.
    #[test]
    fn it_counts_the_armed_thread_alone() {
        let (allocs, frees) = super::count(|| {
            let mut grown = Vec::<u8>::with_capacity(1);
            grown.extend_from_slice(&[1, 2, 3]);
            drop(grown);
        });
        assert_eq!((allocs, frees), (2, 1));
        let (allocs, frees) = super::count(|| {
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    for _ in 0..1_000 {
                        drop(vec![0u8; 64]);
                    }
                });
            });
        });
        // The spawn's own bookkeeping is this thread's; the other thread's
        // thousand vectors are not counted.
        assert!(allocs < 100 && frees < 100, "{allocs} {frees}");
        let (allocs, frees) = super::count(|| {});
        assert_eq!((allocs, frees), (0, 0));
    }
}
