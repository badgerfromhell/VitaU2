//! The device's allocation sampler (ours, dev-only; item 62, listed in
//! item 201): Developer > Streaming > Allocation sampler, Off by default.
//! The runlog's `frame_laps` counts about a thousand allocations a frame
//! on the device (runs 0313 to 0316), and the host cannot run the frame
//! that makes them, so this names their sites there.
//!
//! While on, every [`EVERY`]th allocation the main thread makes copies
//! [`WORDS`] words of its stack from the allocator up into a ring of
//! [`KEPT`] samples; the frame loop writes them to the run log as
//! `alloc_sample` lines with the run-time address of a known function
//! ([`marker`]). `tools/research-speed/alloc_sites.py` reads the lines,
//! keeps the words that fall in the executable's code once the marker
//! places it, names them with `addr2line` against the `.elf` and ranks the
//! first caller outside the allocator. A stack word is a return address
//! or anything else; over many samples the callers stand out.
//!
//! The allocator calls [`note`]: nothing on that path allocates or touches
//! a thread-local (which could allocate on first use). The main thread is
//! told apart by its stack: an allocation whose frame lies within
//! [`MAIN_SPAN`] below the top `main` marked is the main thread's.
//! Usage: switch it on, drive, then
//! `py -3 tools/research-speed/alloc_sites.py <runlog.csv> --elf <nfsu2-vita.elf>`
//! with the `.elf` of the build that ran (cargo-vita's stripped one keeps
//! the function symbols; a site is then its offset in its function).

use std::cell::UnsafeCell;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};

/// One sample every this many of the main thread's allocations (a prime,
/// so no frame's pattern lines up with it): about one in eight frames at a
/// thousand allocations a frame.
pub const EVERY: u32 = 7919;
/// Stack words kept a sample: the allocator's frames and the callers'.
pub const WORDS: usize = 96;
/// Samples kept between two writes to the run log (every 120 frames).
pub const KEPT: usize = 32;
/// How far below the marked top a frame still counts as the main
/// thread's: its 1 MiB stack (`sceUserMainThreadStackSize`) less a margin
/// for what lies above `main`'s first local.
pub const MAIN_SPAN: usize = 960 * 1024;

static ON: AtomicBool = AtomicBool::new(false);
/// The main thread's stack top: no word above it is read.
static TOP: AtomicUsize = AtomicUsize::new(0);
/// The main thread's allocations seen while on.
static SEEN: AtomicU32 = AtomicU32::new(0);
/// Samples taken since the last drain; the ring's next slot is this
/// modulo [`KEPT`].
static TAKEN: AtomicUsize = AtomicUsize::new(0);
/// Set while a sample is copied or the ring drained: an allocation then
/// is not sampled.
static BUSY: AtomicBool = AtomicBool::new(false);

struct Ring(UnsafeCell<[[u32; WORDS]; KEPT]>);

// Only the main thread reaches the ring ([`note`] and [`drain`] check the
// stack), so it is never shared between threads at once.
unsafe impl Sync for Ring {}

static RING: Ring = Ring(UnsafeCell::new([[0; WORDS]; KEPT]));

/// `main`'s stack top is `top` (the address of a local in its first frame).
pub fn mark_main_thread(top: usize) {
    TOP.store(top, Ordering::Relaxed);
}

/// Sampling on or off (the Developer switch, read every 120 frames).
pub fn set_on(on: bool) {
    ON.store(on, Ordering::Relaxed);
}

pub fn on() -> bool {
    ON.load(Ordering::Relaxed)
}

/// The run-time address of a function the `.elf` names, for the script to
/// place the samples' words.
#[inline(never)]
pub fn marker() -> usize {
    marker as fn() -> usize as usize
}

/// The frame at `at` is the main thread's.
fn on_main_stack(at: usize) -> bool {
    let top = TOP.load(Ordering::Relaxed);
    top != 0 && at <= top && top - at < MAIN_SPAN
}

/// From the allocator: every [`EVERY`]th of the main thread's allocations
/// sampled while on.
#[inline]
pub fn note() {
    if !ON.load(Ordering::Relaxed) {
        return;
    }
    let here = 0u32;
    if !on_main_stack(std::ptr::addr_of!(here) as usize) || BUSY.load(Ordering::Relaxed) {
        return;
    }
    let seen = SEEN.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
    if seen % EVERY != 0 {
        return;
    }
    BUSY.store(true, Ordering::Relaxed);
    sample();
    BUSY.store(false, Ordering::Relaxed);
}

#[inline(never)]
fn sample() {
    let here = 0u32;
    let start = std::ptr::addr_of!(here) as usize;
    let top = TOP.load(Ordering::Relaxed);
    let slot = TAKEN.fetch_add(1, Ordering::Relaxed) % KEPT;
    // SAFETY: only the main thread is here (`note`), and `drain` runs on
    // it too, never inside an allocation (`BUSY`).
    let ring = unsafe { &mut *RING.0.get() };
    let words = &mut ring[slot];
    let size = std::mem::size_of::<usize>();
    for (k, word) in words.iter_mut().enumerate() {
        let at = start + k * size;
        *word = if at + size <= top {
            // SAFETY: a word of the main thread's own stack, between this
            // frame and its top.
            unsafe { std::ptr::read_volatile(at as *const usize) as u32 }
        } else {
            0
        };
    }
}

/// The samples taken since the last drain, oldest first (at most
/// [`KEPT`]), and the ring emptied; none off the main thread.
pub fn drain() -> Vec<[u32; WORDS]> {
    let here = 0u32;
    if !on_main_stack(std::ptr::addr_of!(here) as usize) {
        return Vec::new();
    }
    BUSY.store(true, Ordering::Relaxed);
    let taken = TAKEN.swap(0, Ordering::Relaxed);
    let mut out = Vec::with_capacity(taken.min(KEPT));
    // SAFETY: as in `sample`; no sample is taken while `BUSY`.
    let ring = unsafe { &*RING.0.get() };
    for k in taken.saturating_sub(KEPT)..taken {
        out.push(ring[k % KEPT]);
    }
    BUSY.store(false, Ordering::Relaxed);
    out
}

/// A sample's run log text: its words in hex.
pub fn line(words: &[u32; WORDS]) -> String {
    let mut out = String::with_capacity(WORDS * 9);
    for (k, word) in words.iter().enumerate() {
        if k > 0 {
            out.push(' ');
        }
        out.push_str(&format!("{word:08x}"));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Off, nothing is taken; on, one sample every [`EVERY`]th allocation
    /// of the main thread, the ring keeping the last [`KEPT`]; another
    /// thread's never.
    #[test]
    fn every_nth_main_thread_allocation_is_sampled() {
        let top = 0u32;
        // The test's own thread stands in for the main thread.
        mark_main_thread(std::ptr::addr_of!(top) as usize);
        drain();
        set_on(false);
        for _ in 0..(EVERY * 2) {
            note();
        }
        assert!(drain().is_empty());
        set_on(true);
        SEEN.store(0, Ordering::Relaxed);
        for _ in 0..(EVERY * 3) {
            note();
        }
        let samples = drain();
        assert_eq!(samples.len(), 3);
        assert!(samples
            .iter()
            .all(|words| words.iter().any(|&word| word != 0)));
        for _ in 0..(EVERY * (KEPT as u32 + 2)) {
            note();
        }
        assert_eq!(drain().len(), KEPT);
        std::thread::spawn(|| {
            for _ in 0..(EVERY * 2) {
                note();
            }
        })
        .join()
        .unwrap();
        assert!(drain().is_empty());
        set_on(false);
        assert_eq!(line(&[0xAB; WORDS]).split(' ').count(), WORDS);
        assert_ne!(marker(), 0);
    }
}
