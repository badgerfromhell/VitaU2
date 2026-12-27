//! Large one-off reservations asked of the heap so that a refusal is an
//! answer (ours; items 8, 70, 193). On the Vita the C heap is one fixed
//! block, and late in a run its free part is thousands of small pieces: a
//! block of several MB comes only from the end that has never been used. An
//! allocation that cannot be refused ends the game there, from any thread
//! (runs 0224, 0239, 0261 to 0263, 0401); these cost a sound, a delay or
//! another try.
//!
//! None of this belongs on the frame's path: a scene's sound, a racer's load,
//! a shop's.

#[cfg(target_os = "vita")]
extern "C" {
    /// `count` blocks of `piece` bytes asked for and given back under the
    /// heap's lock (`vita_heap_lock.c`): no other thread is refused for them
    /// meanwhile, and the heap's last room is not among them.
    fn nfsu2_heap_has(piece: usize, count: i32) -> i32;
}

/// Whether the heap has `bytes` in one piece now: asked for and given back.
/// Another thread may take them before the caller does, so it is a measure of
/// how near the end the heap is, not a promise.
#[cfg(target_os = "vita")]
pub fn spare(bytes: usize) -> bool {
    unsafe { nfsu2_heap_has(bytes, 1) != 0 }
}

/// Whether the heap has `total` bytes now in pieces of `piece`, all at once:
/// what a load made of many blocks needs, the free pieces inside the heap
/// counted with its unused end. At most [`PIECES`] of them.
#[cfg(target_os = "vita")]
pub fn spare_in(total: usize, piece: usize) -> bool {
    let count = total.div_ceil(piece.max(1)).min(PIECES);
    unsafe { nfsu2_heap_has(piece, count as i32) != 0 }
}

/// [`spare`] on a computer, which has no such lock.
#[cfg(not(target_os = "vita"))]
pub fn spare(bytes: usize) -> bool {
    let mut block = Vec::<u8>::new();
    let given = block.try_reserve_exact(bytes).is_ok();
    // Seen, or the optimiser may drop the pair of calls and answer yes.
    std::hint::black_box(&mut block);
    given
}

/// The most pieces [`spare_in`] asks for.
const PIECES: usize = 32;

/// [`spare_in`] on a computer.
#[cfg(not(target_os = "vita"))]
pub fn spare_in(total: usize, piece: usize) -> bool {
    let mut held: [Vec<u8>; PIECES] = Default::default();
    let count = total.div_ceil(piece.max(1)).min(PIECES);
    let given = held[..count]
        .iter_mut()
        .all(|block| block.try_reserve_exact(piece).is_ok());
    std::hint::black_box(&mut held);
    given
}

/// A free roam racer's load at its most, read and built: on the host 9.5 to
/// 13.8 MiB over the 29 cars in stock trim, and 14.3 to 18.2 in the last part
/// of every slot with a spinner and two vinyls
/// (`a_racers_build_in_large_pieces`). In blocks of the size of its textures',
/// which cannot be refused one by one: the decoder is a library's (runs 0261
/// to 0263).
pub const RACER: usize = 20 << 20;
/// What the city takes beside a racer while it loads: records read, decoded
/// and indexed, 7 MiB the largest. Run 0438's racer was begun with the city half in, and the two
/// met the heap's end 10 s later.
pub const CITY: usize = 8 << 20;
/// A shop's set at its most, parsed and laid out, its files held already:
/// 1.6 to 2.7 MiB over the eight sets (`a_shops_set_takes_the_room_it_asks_for`).
pub const SHOP_SET: usize = 4 << 20;
/// A set's files: 2.8 to 3.9 MiB, and its lender's packs; 2 the largest.
pub const SHOP_FILES: usize = 8 << 20;
/// The pieces both are asked in: a 512 by 512 texture's.
pub const TEXTURE: usize = 1 << 20;

/// Room for `more` items beyond what `list` holds, exactly; `what` they are,
/// for the log, when there is none.
pub fn reserve<T>(list: &mut Vec<T>, more: usize, what: &str) -> Result<(), String> {
    list.try_reserve_exact(more)
        .map_err(|_| no_room(more.saturating_mul(std::mem::size_of::<T>()), what))
}

/// A refusal as the run log says it.
pub fn no_room(bytes: usize, what: &str) -> String {
    format!("no room in memory for {} KiB of {what}", bytes / 1024)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A reservation no heap can give is refused with its size, not
    /// aborted; a small one is given, exactly.
    #[test]
    fn a_reservation_can_be_refused() {
        assert!(spare(64 * 1024));
        assert!(!spare(usize::MAX));
        assert!(!spare(isize::MAX as usize));
        assert!(spare_in(RACER + CITY, TEXTURE));
        assert!((RACER + CITY).div_ceil(TEXTURE) <= PIECES);
        assert!(!spare_in(usize::MAX, isize::MAX as usize));
        let mut list = Vec::<i16>::new();
        assert_eq!(reserve(&mut list, 1000, "samples"), Ok(()));
        assert!((1000..1100).contains(&list.capacity()));
        assert_eq!(
            reserve(&mut list, isize::MAX as usize / 2, "samples"),
            Err(no_room(isize::MAX as usize - 1, "samples"))
        );
        assert_eq!(
            no_room(3 * 1024 * 1024, "a stream's samples"),
            "no room in memory for 3072 KiB of a stream's samples"
        );
    }
}
