//! State only the render thread reads and writes, in a plain static (ours,
//! item 62, 2026-12-26).
//!
//! The draws' surroundings (this frame's animated textures, the pass's
//! beam, the car's cube) were `thread_local!`s. The Vita's toolchain has no
//! native thread-locals, so each read was a `pthread_getspecific`: the
//! thread's block found through a system library, then a linked list of every
//! thread-local the thread ever set walked to the key. The world's draw made
//! three such reads a batch and five a call, and the cutouts are a call
//! each: some thousands a frame. Everything that draws is on the one thread
//! that owns GXM's context, so nothing is kept apart by them.
//!
//! [`RenderCell`] has the same `with`, and `get` and `set` through the
//! `Cell` inside, so its users read as they did.
//!
//! [`HashSieve`] answers "is this texture one of the frame's few moving
//! ones" from one word for almost every texture that is not.

use std::cell::Cell;
use std::ops::Deref;

/// A static of the render thread's.
pub struct RenderCell<T>(T);

// Safety: `RenderCell::new`'s caller keeps every use on the render thread.
unsafe impl<T> Sync for RenderCell<T> {}

impl<T> RenderCell<T> {
    /// # Safety
    /// Only the render thread may touch it.
    pub const unsafe fn new(value: T) -> Self {
        Self(value)
    }

    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        f(&self.0)
    }
}

impl<T> Deref for RenderCell<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.0
    }
}

/// One bit for each hash of a short list, by the hash's low six bits.
pub struct HashSieve(Cell<u64>);

impl HashSieve {
    pub const fn new() -> Self {
        Self(Cell::new(0))
    }

    /// The list's hashes, in place of the last.
    pub fn fill(&self, hashes: impl IntoIterator<Item = u32>) {
        self.0.set(
            hashes
                .into_iter()
                .fold(0, |bits, hash| bits | Self::bit(hash)),
        );
    }

    /// Whether `hash` may be in the list; never false for one that is.
    pub fn may_hold(&self, hash: u32) -> bool {
        self.0.get() & Self::bit(hash) != 0
    }

    fn bit(hash: u32) -> u64 {
        1 << (hash & 63)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sieve_never_misses_a_listed_hash() {
        let sieve = HashSieve::new();
        assert!((0..200).all(|hash| !sieve.may_hold(hash)));
        let hash = |n: u32| n.wrapping_mul(0x9E37_79B9).rotate_left(7);
        for count in [1, 4, 27] {
            sieve.fill((0..count).map(hash));
            assert!((0..count).all(|n| sieve.may_hold(hash(n))));
        }
        // Most of the others are answered from the word.
        let passed = (1_000..11_000).filter(|&n| sieve.may_hold(hash(n))).count();
        assert!(passed < 4_500, "{passed} of 10,000");
        sieve.fill([]);
        assert!(!sieve.may_hold(hash(0)));
    }

    #[test]
    fn a_cell_reads_as_the_thread_local_did() {
        static LEVEL: RenderCell<Cell<Option<f32>>> = unsafe { RenderCell::new(Cell::new(None)) };
        assert_eq!(LEVEL.get(), None);
        LEVEL.set(Some(2.0));
        assert_eq!(LEVEL.with(|level| level.take()), Some(2.0));
        assert_eq!(LEVEL.get(), None);
    }
}
