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
//! It also measures a thread's most bytes live at once and can refuse it any
//! more than a limit ([`peak_within`]): what a load asks of the Vita's fixed
//! heap, and that a refusal is answered (`heap_room`). An allocation that
//! cannot be refused aborts the tests there, as it ends the game.
//!
//! And it can write down each large block a load asks for, by whom, and
//! whether it stood at the load's peak and after it ([`large`]): the Vita's
//! heap is short of long pieces, not of bytes.
//!
//! Usage: `let (allocs, frees) = alloc_count::count(|| ...);`
//! `let peak = alloc_count::peak_within(limit, || ...);`
//! `let load = alloc_count::large(256 * 1024, || ...); println!("{load}");`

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
    // Bytes live on the armed thread, the most of them, and the limit past
    // which it is refused. A block from before it was armed, freed in it,
    // counts below 0.
    static HELD: Cell<i64> = const { Cell::new(0) };
    static PEAK: Cell<i64> = const { Cell::new(0) };
    static LIMIT: Cell<i64> = const { Cell::new(i64::MAX) };
    // The size from which a block is written down, and those written down.
    static LARGE_FROM: Cell<usize> = const { Cell::new(usize::MAX) };
    // Whether the last block asked for made the most ever live.
    static AT_MOST: Cell<bool> = const { Cell::new(false) };
    static LARGE: std::cell::RefCell<Vec<Block>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// A large block of a load's ([`large`]).
struct Block {
    address: usize,
    bytes: usize,
    /// Who asked: the port's own functions up the stack, innermost first.
    from: String,
    freed: bool,
    /// It was there when the load held the most.
    at_peak: bool,
}

/// A load's large blocks and its bytes, from [`large`].
pub struct Large {
    /// The most the load had live at once, what it left live, and the
    /// largest block it asked for.
    pub peak: usize,
    pub kept: i64,
    pub largest: usize,
    blocks: Vec<Block>,
}

impl std::fmt::Display for Large {
    /// The blocks by who asked and their size, the most bytes first: how
    /// many, how many stood at the peak and how many after the load.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut rows = std::collections::BTreeMap::<(&str, usize), [usize; 3]>::new();
        for block in &self.blocks {
            let row = rows.entry((&block.from, block.bytes)).or_default();
            row[0] += 1;
            row[1] += usize::from(block.at_peak);
            row[2] += usize::from(!block.freed);
        }
        let mut rows: Vec<_> = rows.into_iter().collect();
        rows.sort_by_key(|((_, bytes), [count, _, _])| std::cmp::Reverse(bytes * count));
        writeln!(
            f,
            "peak {} KiB, kept {} KiB, largest {} bytes, {} KiB of the peak in blocks this large",
            self.peak / 1024,
            self.kept / 1024,
            self.largest,
            self.blocks
                .iter()
                .filter(|block| block.at_peak)
                .map(|block| block.bytes)
                .sum::<usize>()
                / 1024,
        )?;
        for ((from, bytes), [count, at_peak, kept]) in rows {
            writeln!(
                f,
                "  {bytes:>9} x{count} (at the peak {at_peak}, kept {kept}): {from}"
            )?;
        }
        Ok(())
    }
}

/// The port's own functions on the stack, innermost first, three at most.
fn asked_by() -> String {
    let trace = std::backtrace::Backtrace::force_capture().to_string();
    let mut names = Vec::new();
    let mut lines = trace.lines().peekable();
    while let (Some(line), true) = (lines.next(), names.len() < 3) {
        let Some((_, name)) = line.trim().split_once(": ") else {
            continue;
        };
        let place = lines
            .next_if(|next| next.trim_start().starts_with("at "))
            .map_or("", |next| next.trim().trim_start_matches("at "));
        // By its source file: an inlined function's name has no path.
        let own = place.contains("/src/") && !place.contains("/library/");
        // The allocator's own shim stands where it is declared.
        if !own || place.contains("alloc_count.rs") || name.starts_with("__rust_") {
            continue;
        }
        let place = place
            .rsplit_once('/')
            .map_or(place, |(_, file)| file)
            .rsplit_once(':')
            .map_or("", |(line, _)| line);
        names.push(format!("{} {place}", name.replace("pcdrive::", "")));
    }
    names.join(" < ")
}

/// A block of `bytes` had at `pointer` on an armed thread, written down
/// where it is large. The writing's own allocations are not counted.
fn write_down(pointer: *mut u8, bytes: usize) {
    if pointer.is_null() || bytes < LARGE_FROM.try_with(Cell::get).unwrap_or(usize::MAX) {
        return;
    }
    if !ARMED.with(Cell::get) {
        return;
    }
    ARMED.with(|armed| armed.set(false));
    let from = asked_by();
    LARGE.with(|list| {
        list.borrow_mut().push(Block {
            address: pointer as usize,
            bytes,
            from,
            freed: false,
            at_peak: AT_MOST.with(Cell::get),
        });
    });
    ARMED.with(|armed| armed.set(true));
}

/// A block given back.
fn cross_out(pointer: *mut u8, bytes: usize) {
    if bytes < LARGE_FROM.try_with(Cell::get).unwrap_or(usize::MAX) || !ARMED.with(Cell::get) {
        return;
    }
    LARGE.with(|list| {
        if let Some(block) = list
            .borrow_mut()
            .iter_mut()
            .rev()
            .find(|block| block.address == pointer as usize && !block.freed)
        {
            block.freed = true;
        }
    });
}

/// With the most ever live now, the large blocks live are the peak's.
fn mark_peak() {
    if LARGE_FROM.try_with(Cell::get).unwrap_or(usize::MAX) == usize::MAX
        || !ARMED.with(Cell::get)
        || !AT_MOST.with(Cell::get)
    {
        return;
    }
    LARGE.with(|list| {
        if let Ok(mut list) = list.try_borrow_mut() {
            for block in list.iter_mut() {
                block.at_peak = !block.freed;
            }
        }
    });
}

/// `f` run on this thread armed, each block of `from` bytes and more it asks
/// for written down.
pub fn large(from: usize, f: impl FnOnce()) -> Large {
    LARGE.with(|list| list.borrow_mut().clear());
    LARGE_FROM.with(|cell| cell.set(from));
    let peak = peak_within(usize::MAX, f);
    LARGE_FROM.with(|cell| cell.set(usize::MAX));
    let blocks = LARGE.with(|list| std::mem::take(&mut *list.borrow_mut()));
    Large {
        peak,
        kept: HELD.with(Cell::get),
        largest: blocks.iter().map(|block| block.bytes).max().unwrap_or(0),
        blocks,
    }
}

fn note(counter: &'static std::thread::LocalKey<Cell<u64>>) {
    let armed = ARMED.try_with(Cell::get).unwrap_or(false);
    if armed {
        let _ = counter.try_with(|count| count.set(count.get() + 1));
    }
}

/// `new` bytes asked for on an armed thread and `old` given back once they
/// are had (a growth holds both, as one that moves does): whether the limit
/// allows them.
fn take(new: usize, old: usize) -> bool {
    if !ARMED.try_with(Cell::get).unwrap_or(false) {
        return true;
    }
    let with = HELD.with(Cell::get).saturating_add(new as i64);
    if with > LIMIT.with(Cell::get) {
        return false;
    }
    AT_MOST.with(|most| most.set(with > PEAK.with(Cell::get)));
    PEAK.with(|peak| peak.set(peak.get().max(with)));
    HELD.with(|held| held.set(with - old as i64));
    true
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(&ALLOCS);
        if !take(layout.size(), 0) {
            return std::ptr::null_mut();
        }
        mark_peak();
        let block = System.alloc(layout);
        write_down(block, layout.size());
        block
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        note(&ALLOCS);
        if !take(layout.size(), 0) {
            return std::ptr::null_mut();
        }
        mark_peak();
        let block = System.alloc_zeroed(layout);
        write_down(block, layout.size());
        block
    }

    unsafe fn realloc(&self, pointer: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(&ALLOCS);
        if !take(size, layout.size()) {
            return std::ptr::null_mut();
        }
        mark_peak();
        cross_out(pointer, layout.size());
        let block = System.realloc(pointer, layout, size);
        write_down(block, size);
        block
    }

    unsafe fn dealloc(&self, pointer: *mut u8, layout: Layout) {
        note(&FREES);
        take(0, layout.size());
        cross_out(pointer, layout.size());
        System.dealloc(pointer, layout)
    }
}

/// `f` run on this thread armed, refused any allocation that would take it
/// past `limit` bytes live: the most it had live at once.
pub fn peak_within(limit: usize, f: impl FnOnce()) -> usize {
    HELD.with(|held| held.set(0));
    PEAK.with(|peak| peak.set(0));
    LIMIT.with(|cell| cell.set(limit.min(i64::MAX as usize) as i64));
    count(f);
    LIMIT.with(|cell| cell.set(i64::MAX));
    PEAK.with(Cell::get) as usize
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

    /// A load's large blocks: one let go before the peak, one at it and let
    /// go, one kept; the small ones only in the bytes.
    #[test]
    fn it_writes_down_the_large_blocks() {
        let mut kept = Vec::new();
        let load = super::large(1000, || {
            drop(std::hint::black_box(vec![0u8; 1500]));
            let small = std::hint::black_box(vec![0u8; 500]);
            let mid = std::hint::black_box(vec![0u8; 2000]);
            kept = std::hint::black_box(vec![0u8; 3000]);
            drop(mid);
            drop(small);
        });
        assert_eq!((load.peak, load.kept, load.largest), (5500, 3000, 3000));
        let blocks: Vec<_> = load
            .blocks
            .iter()
            .map(|block| (block.bytes, block.at_peak, block.freed))
            .collect();
        assert_eq!(
            blocks,
            [(1500, false, true), (2000, true, true), (3000, true, false)]
        );
        assert!(load.to_string().contains("3000 x1 (at the peak 1, kept 1)"));
        drop(kept);
    }

    /// The peak is the most live at once, and a reservation past the limit
    /// is refused where it can be.
    #[test]
    fn it_measures_a_peak_and_refuses_past_a_limit() {
        let peak = super::peak_within(usize::MAX, || {
            drop(vec![0u8; 3000]);
            let kept = vec![0u8; 1000];
            drop(vec![0u8; 1500]);
            drop(kept);
        });
        assert_eq!(peak, 3000);
        let mut refused = false;
        let peak = super::peak_within(2000, || {
            let kept = vec![0u8; 1000];
            let mut more = Vec::<u8>::new();
            refused = more.try_reserve_exact(1500).is_err();
            drop(kept);
        });
        assert!(refused);
        assert_eq!(peak, 1000);
    }
}
