//! The original's voice budget (items 91 and 144, research N81,
//! `tools/research-next/N81_BUDGET.md`): one pool of 64 physical voices that
//! every bank voice and every stream takes its channels from, with no quota
//! per kind.
//!
//! - **64** slots: the game sets them at start (`0x47ABE6`: `0x721725(0, 0x40)`,
//!   over the backend's default 32).
//! - A request asks for `count` slots at a `priority`: a bank voice at its
//!   patch's own (the `PT` header's tag 6, default 0; `0x729764` passes the
//!   decoded patch's `+0xC`), a stream at **101** (`0x7232C0`), one slot per
//!   channel. The allocator `0x7250C8` takes free slots first, the lowest
//!   stamp and then the lower index (`0x725110`); short of them it steals
//!   among the slots under 101, the lowest priority, then the oldest stamp,
//!   then the lower index, a slot of the request's own priority included
//!   (`0x8B44D4`, which `0x724406` sets to 1; `0x72517A`). A request it cannot
//!   fill whole returns -9 and stops nothing (an atomic group).
//! - The stamp is the backend's block count (`0x8B4610`, one a mixer block:
//!   `0x725CB9` -> `0x721E14`); the generation `0x8B4738` moves by `0x100` on
//!   every request, filled or not, back to 0 when it turns negative; a group's
//!   handle is its first slot's index or the generation.
//!
//! Checked against the native replay's 319 fixtures
//! (`n81_allocator_spec.json`) and the close's scenarios
//! (`n81_close_spec.json`).

/// The game's voices (`0x47ABE6`).
pub const VOICES: usize = 64;
/// A stream's priority, which no request steals (`0x7232C0`).
pub const STREAM_PRIORITY: i32 = 101;
/// A request the pool cannot fill (`0x7250C8`).
pub const REFUSED: i32 = -9;

/// One physical voice's record (`0x8B466C + 0x90 i`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Slot {
    /// `+0x6D`: a voice is sounding in it.
    pub active: bool,
    /// `+0x2A`, a byte.
    pub priority: u8,
    /// `+0x2C`: the block it was taken in.
    pub stamp: u32,
    /// `+0`: a group's head carries its handle, a child `0xFFFFFFFF`.
    pub handle: u32,
    /// `+0x28`: a child's head index, -1 on a head.
    pub owner: i16,
}

/// The most slots one request picks (a stream asks 2; the pool is 64).
const PICK_MOST: usize = 128;

/// One request's picks, on the stack (MIX G7).
struct Picked {
    selected: [usize; PICK_MOST],
    count: usize,
    stopped: [u32; PICK_MOST],
    stops: usize,
}

impl Default for Picked {
    fn default() -> Self {
        Picked {
            selected: [0; PICK_MOST],
            count: 0,
            stopped: [0; PICK_MOST],
            stops: 0,
        }
    }
}

/// A filled request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Grant {
    /// The group's handle: its first slot's index or the generation.
    pub handle: u32,
    /// Its slots, ascending.
    pub slots: Vec<usize>,
    /// The groups it stopped, by their handles (`0x723E1E`).
    pub stopped: Vec<u32>,
}

#[derive(Clone, Debug)]
pub struct Pool {
    pub slots: Vec<Slot>,
    /// `0x8B4738`.
    pub generation: u32,
    /// `0x8B4610`.
    pub now: u32,
    /// `0x8B44D4`: a slot of the request's priority may be taken.
    pub allow_equal: bool,
    /// Groups stopped for another, and requests refused (ours, for the log).
    pub stolen: u32,
    pub refused: u32,
}

impl Default for Pool {
    fn default() -> Self {
        Pool::new(VOICES)
    }
}

impl Pool {
    /// `count` cleared records (`0x72452F`).
    pub fn new(count: usize) -> Pool {
        Pool {
            slots: vec![Slot::default(); count],
            generation: 0,
            now: 0,
            allow_equal: true,
            stolen: 0,
            refused: 0,
        }
    }

    /// Every record cleared in place (`0x72452F` again), its counts with
    /// them: [`Pool::new`]'s pool in the same slots, nothing allocated (the
    /// sound thread's, the push's group 34).
    pub fn clear(&mut self) {
        let Pool {
            slots,
            generation,
            now,
            allow_equal,
            stolen,
            refused,
        } = self;
        slots.fill(Slot::default());
        *generation = 0;
        *now = 0;
        *allow_equal = true;
        *stolen = 0;
        *refused = 0;
    }

    /// One mixer block (`0x721E14`).
    pub fn tick(&mut self) {
        self.now = self.now.wrapping_add(1);
    }

    /// `count` slots at `priority` over the whole pool.
    pub fn reserve(&mut self, count: usize, priority: i32) -> Result<Grant, i32> {
        let end = self.slots.len();
        self.reserve_in(count, priority, 0, end)
    }

    /// [`Self::reserve`] for the audio threads: the group's handle alone,
    /// nothing allocated (MIX G7); the same choice, steals and counts.
    pub fn take(&mut self, count: usize, priority: i32) -> Result<u32, i32> {
        let end = self.slots.len();
        let mut picked = Picked::default();
        self.reserve_core(count, priority, 0, end, &mut picked)
    }

    /// `0x7250C8` over slots `start..end`.
    pub fn reserve_in(
        &mut self,
        count: usize,
        priority: i32,
        start: usize,
        end: usize,
    ) -> Result<Grant, i32> {
        let mut picked = Picked::default();
        let handle = self.reserve_core(count, priority, start, end, &mut picked)?;
        Ok(Grant {
            handle,
            slots: picked.selected[..picked.count].to_vec(),
            stopped: picked.stopped[..picked.stops].to_vec(),
        })
    }

    /// `0x7250C8`'s work, its slots and stops into `picked`.
    fn reserve_core(
        &mut self,
        count: usize,
        priority: i32,
        start: usize,
        end: usize,
        picked: &mut Picked,
    ) -> Result<u32, i32> {
        let end = end.min(self.slots.len());
        let range = start.min(end)..end;
        let count = count.min(PICK_MOST);
        // Free slots: the lowest stamp, then the lower index; a stamp of
        // 0xFFFFFFFF never beats the search's starting sentinel.
        for _ in 0..count {
            let selected = &picked.selected[..picked.count];
            let pick = range
                .clone()
                .filter(|&k| {
                    let slot = &self.slots[k];
                    !slot.active && !selected.contains(&k) && slot.stamp < u32::MAX
                })
                .min_by_key(|&k| (self.slots[k].stamp, k));
            if let Some(k) = pick {
                picked.selected[picked.count] = k;
                picked.count += 1;
            }
        }
        // Then theft, under 101 and at most the request's priority (one
        // under it when equals are not allowed).
        let threshold = priority - i32::from(!self.allow_equal);
        for _ in picked.count..count {
            let selected = &picked.selected[..picked.count];
            let pick = range
                .clone()
                .filter(|&k| {
                    let slot = &self.slots[k];
                    let p = i32::from(slot.priority);
                    !selected.contains(&k)
                        && p < STREAM_PRIORITY
                        && p <= threshold
                        && (p < threshold || slot.stamp < u32::MAX)
                })
                .min_by_key(|&k| (self.slots[k].priority, self.slots[k].stamp, k));
            if let Some(k) = pick {
                picked.selected[picked.count] = k;
                picked.count += 1;
            }
        }
        self.generation = self.generation.wrapping_add(0x100);
        if self.generation & 0x8000_0000 != 0 {
            self.generation = 0;
        }
        if picked.count < count || count == 0 {
            self.refused = self.refused.wrapping_add(1);
            return Err(REFUSED);
        }
        picked.selected[..picked.count].sort_unstable();
        for n in 0..picked.count {
            let k = picked.selected[n];
            if self.slots[k].active {
                let mut handle = self.slots[k].handle;
                if handle & 0x8000_0000 != 0 {
                    let head = self.slots[k].owner;
                    if let Some(head) = usize::try_from(head).ok().and_then(|h| self.slots.get(h)) {
                        handle = head.handle;
                    }
                }
                self.stop_group(handle);
                picked.stopped[picked.stops] = handle;
                picked.stops += 1;
                self.stolen = self.stolen.wrapping_add(1);
            }
        }
        let first = picked.selected[0];
        let handle = first as u32 | self.generation;
        for n in 0..picked.count {
            let slot = &mut self.slots[picked.selected[n]];
            slot.active = true;
            slot.stamp = self.now;
            slot.priority = priority as u8;
            if n == 0 {
                slot.handle = handle;
                slot.owner = -1;
            } else {
                slot.handle = u32::MAX;
                slot.owner = first as i16;
            }
        }
        Ok(handle)
    }

    /// Every slot of `handle`'s group made free: its head and the children
    /// whose head carries it. The heads are read in place: freeing a slot
    /// changes no handle (MIX G7: nothing allocated).
    fn stop_group(&mut self, handle: u32) {
        for k in 0..self.slots.len() {
            let child_of = usize::try_from(self.slots[k].owner)
                .ok()
                .and_then(|h| self.slots.get(h))
                .map(|head| head.handle);
            let slot = &mut self.slots[k];
            if slot.handle == handle || (slot.handle == u32::MAX && child_of == Some(handle)) {
                slot.active = false;
            }
        }
    }

    /// The group's voice ended: its slots free, their stamps kept.
    pub fn release(&mut self, handle: u32) {
        if self.holds(handle) {
            self.stop_group(handle);
        }
    }

    /// Whether `handle`'s group still sounds in its slots: not stolen, not
    /// released.
    pub fn holds(&self, handle: u32) -> bool {
        self.slots
            .get((handle & 0xFF) as usize)
            .is_some_and(|slot| slot.active && slot.handle == handle)
    }

    /// Slots sounding.
    pub fn active(&self) -> usize {
        self.slots.iter().filter(|slot| slot.active).count()
    }

    /// Every active group's head handle not in `live`, released: the voices
    /// that ended or were dropped since the last block.
    pub fn keep_only(&mut self, live: &[u32]) {
        // Head by head in place: stopping one group changes no other's head
        // (MIX G7: nothing allocated on the audio thread).
        for k in 0..self.slots.len() {
            let slot = self.slots[k];
            if slot.active && slot.owner < 0 && !live.contains(&slot.handle) {
                self.stop_group(slot.handle);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pool_of(rows: &[(bool, u8, u32)]) -> Pool {
        let mut pool = Pool::new(rows.len());
        for (k, &(active, priority, stamp)) in rows.iter().enumerate() {
            pool.slots[k] = Slot {
                active,
                priority,
                stamp,
                handle: 0x1000 + k as u32,
                owner: -1,
            };
        }
        pool.now = 1000;
        pool.generation = 0x1200;
        pool
    }

    /// A cleared pool is a new one in the same slots.
    #[test]
    fn a_cleared_pool_is_a_new_one() {
        let mut pool = pool_of(&[(true, 100, 5), (true, 90, 7), (false, 0, 0)]);
        pool.allow_equal = false;
        pool.stolen = 3;
        pool.refused = 2;
        let slots = pool.slots.as_ptr();
        pool.clear();
        let new = Pool::new(3);
        assert_eq!(pool.slots, new.slots);
        assert_eq!(pool.slots.as_ptr(), slots);
        assert_eq!(
            (
                pool.generation,
                pool.now,
                pool.allow_equal,
                pool.stolen,
                pool.refused
            ),
            (
                new.generation,
                new.now,
                new.allow_equal,
                new.stolen,
                new.refused
            )
        );
    }

    /// N81's seven scenarios over a full race pool (`n81_close_spec.json`).
    #[test]
    fn a_full_pool_steals_the_lowest_and_oldest() {
        let mut race = Vec::new();
        for (priority, n) in [
            (100, 16),
            (90, 6),
            (85, 4),
            (80, 14),
            (75, 4),
            (70, 6),
            (60, 6),
            (0, 8),
        ] {
            race.extend(std::iter::repeat(priority).take(n));
        }
        let full = |prios: &[u8]| -> Vec<(bool, u8, u32)> {
            prios
                .iter()
                .enumerate()
                .map(|(k, &p)| (true, p, 10 + k as u32))
                .collect()
        };
        // Traffic's engine (0) and a skid (80): the oldest traffic voice.
        for priority in [0, 80] {
            let mut pool = pool_of(&full(&race));
            let grant = pool.reserve(1, priority).unwrap();
            assert_eq!(grant.slots, vec![56]);
            assert_eq!(grant.stopped, vec![0x1000 + 56]);
        }
        // A stereo stream: the two oldest of the lowest.
        let mut pool = pool_of(&full(&race));
        assert_eq!(
            pool.reserve(2, STREAM_PRIORITY).unwrap().slots,
            vec![56, 57]
        );
        // An engine voice among engines: equals are taken, the oldest first.
        let mut pool = pool_of(&full(&[100; 64]));
        assert_eq!(pool.reserve(1, 100).unwrap().slots, vec![0]);
        // Streams are never taken, nor anything over the request.
        let mut pool = pool_of(&full(&[101; 64]));
        assert_eq!(pool.reserve(1, STREAM_PRIORITY), Err(REFUSED));
        let mut prios = vec![100u8; 60];
        prios.extend([101; 4]);
        let mut pool = pool_of(&full(&prios));
        assert_eq!(pool.reserve(1, 80), Err(REFUSED));
        assert_eq!(pool.active(), 64);
        // A free slot before any theft.
        let mut rows = vec![(true, 0u8, 5u32); 63];
        rows.push((false, 0, 7));
        let mut pool = pool_of(&rows);
        let grant = pool.reserve(1, 0).unwrap();
        assert_eq!((grant.slots.clone(), grant.stopped.len()), (vec![63], 0));
    }

    #[test]
    fn a_stolen_or_ended_group_is_no_longer_held() {
        let mut pool = Pool::new(4);
        let a = pool.reserve(2, 60).unwrap().handle;
        let b = pool.reserve(2, 60).unwrap().handle;
        assert!(pool.holds(a) && pool.holds(b));
        pool.tick();
        // A third group steals the oldest, `a`, both of its slots.
        let c = pool.reserve(1, 60).unwrap();
        assert_eq!(c.stopped, vec![a]);
        assert!(!pool.holds(a) && pool.holds(b) && pool.holds(c.handle));
        assert_eq!(pool.active(), 3);
        pool.keep_only(&[c.handle]);
        assert!(!pool.holds(b));
        assert_eq!(pool.active(), 1);
        pool.release(c.handle);
        assert_eq!(pool.active(), 0);
    }
}
