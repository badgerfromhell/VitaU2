//! The move of overlapping memory rustc calls for (`__aeabi_memmove`): every
//! `Vec::remove`, `insert`, `drain` and `retain`, every B-tree insert, and
//! the sorts of anything over a few words. newlib's, which the Vita's build
//! took until 2026-12-26, is its size-optimised one: a byte a turn, four
//! instructions each. `main.rs` puts [`move_bytes`] in its place, short moves
//! here and the rest the system's own `sceClibMemmove`, where newlib's plain
//! `memmove` and `memcpy` already go. The bytes moved are the same.

/// The longest move made here.
const SHORT: usize = 32;

/// Moves `bytes` bytes from `from` to `to`, which may overlap; more than
/// [`SHORT`] of them by `long`.
///
/// # Safety
/// `from` is readable and `to` writable for `bytes` bytes, and `long` moves
/// overlapping memory.
#[inline(always)]
pub unsafe fn move_bytes(
    to: *mut u8,
    from: *const u8,
    bytes: usize,
    long: impl FnOnce(*mut u8, *const u8, usize),
) {
    if bytes > SHORT {
        long(to, from, bytes);
    } else if bytes >= 16 {
        // The first sixteen and the last, all read before any is written.
        let (first, last) = (from.cast::<u64>(), from.add(bytes - 16).cast::<u64>());
        let words = [
            first.read_unaligned(),
            first.add(1).read_unaligned(),
            last.read_unaligned(),
            last.add(1).read_unaligned(),
        ];
        let (first, last) = (to.cast::<u64>(), to.add(bytes - 16).cast::<u64>());
        first.write_unaligned(words[0]);
        first.add(1).write_unaligned(words[1]);
        last.write_unaligned(words[2]);
        last.add(1).write_unaligned(words[3]);
    } else if bytes >= 8 {
        both_ends::<u64>(to, from, bytes);
    } else if bytes >= 4 {
        both_ends::<u32>(to, from, bytes);
    } else if bytes >= 2 {
        both_ends::<u16>(to, from, bytes);
    } else if bytes == 1 {
        *to = *from;
    }
}

/// The first `T` of `bytes` and the last, which between them hold them all,
/// both read before either is written.
#[inline(always)]
unsafe fn both_ends<T: Copy>(to: *mut u8, from: *const u8, bytes: usize) {
    let at = bytes - std::mem::size_of::<T>();
    let first = from.cast::<T>().read_unaligned();
    let last = from.add(at).cast::<T>().read_unaligned();
    to.cast::<T>().write_unaligned(first);
    to.add(at).cast::<T>().write_unaligned(last);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every length to 80, past [`SHORT`], from every alignment, moved up and
    /// down over itself and clear of itself: the bytes are those of a copy
    /// taken aside first, and none outside the move is touched.
    #[test]
    fn every_short_move_is_a_copy_taken_aside() {
        const ROOM: usize = 256;
        for bytes in 0..=80 {
            for from in 80..88usize {
                for to in 8..=170usize {
                    let mut moved: Vec<u8> = (0..ROOM).map(|at| (at * 37 + 11) as u8).collect();
                    let mut aside = moved.clone();
                    let taken = aside[from..from + bytes].to_vec();
                    aside[to..to + bytes].copy_from_slice(&taken);
                    let mut long = false;
                    unsafe {
                        let base = moved.as_mut_ptr();
                        move_bytes(base.add(to), base.add(from), bytes, |to, from, bytes| {
                            long = true;
                            std::ptr::copy(from, to, bytes);
                        });
                    }
                    assert_eq!(moved, aside, "{bytes} from {from} to {to}");
                    assert_eq!(long, bytes > SHORT);
                }
            }
        }
    }
}
