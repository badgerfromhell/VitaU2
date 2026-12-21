//! A first-fit allocator over one block reserved once (item 8): the world's
//! vertex buffers are sub-allocated from it, so a record's upload and its
//! retirement make no kernel call.
//!
//! Run 0043 spent 15.7 s of its 3,466 in the vertex buffers' allocations,
//! 9.1 ms a record at the median and 45.4 at worst, one
//! `sceKernelAllocMemBlock` and `sceGxmMapMemory` a record, and unmapped and
//! freed them again on retirement; most of its 106 frame spikes were the
//! upload step. This only hands out offsets: `main.rs` owns the block, and
//! frees a range only once the GPU is done with it (the retire queue's three
//! frames). A request the heap cannot meet goes to the kernel as before.

/// Offsets and sizes are kept to this, the stride GXM's vertex streams need
/// and more.
pub const ALIGN: usize = 16;

fn round_up(value: usize) -> usize {
    value.div_ceil(ALIGN) * ALIGN
}

#[derive(Clone, Debug, Default)]
pub struct Heap {
    capacity: usize,
    /// Free ranges, `(offset, size)`, by offset, never touching.
    free: Vec<(usize, usize)>,
    used: usize,
    peak: usize,
    /// Requests it could not meet.
    pub misses: usize,
}

impl Heap {
    pub fn new(capacity: usize) -> Self {
        let capacity = capacity / ALIGN * ALIGN;
        Self {
            capacity,
            free: if capacity > 0 {
                vec![(0, capacity)]
            } else {
                Vec::new()
            },
            ..Self::default()
        }
    }

    #[cfg(test)]
    pub fn used(&self) -> usize {
        self.used
    }

    #[cfg(test)]
    pub fn peak(&self) -> usize {
        self.peak
    }

    pub fn largest_free(&self) -> usize {
        self.free.iter().map(|&(_, size)| size).max().unwrap_or(0)
    }

    /// `bytes` rounded up to [`ALIGN`], from the lowest range that holds it.
    pub fn alloc(&mut self, bytes: usize) -> Option<usize> {
        if bytes == 0 {
            return None;
        }
        let size = round_up(bytes);
        let Some(index) = self.free.iter().position(|&(_, free)| free >= size) else {
            self.misses += 1;
            return None;
        };
        let (offset, free) = self.free[index];
        if free == size {
            self.free.remove(index);
        } else {
            self.free[index] = (offset + size, free - size);
        }
        self.used += size;
        self.peak = self.peak.max(self.used);
        Some(offset)
    }

    /// Gives back what [`Self::alloc`] handed out for `bytes` at `offset`,
    /// joined to its free neighbours.
    pub fn free(&mut self, offset: usize, bytes: usize) {
        let size = round_up(bytes);
        if size == 0 || offset + size > self.capacity {
            return;
        }
        let at = self.free.partition_point(|&(start, _)| start < offset);
        // Freed twice or overlapping a free range: a caller's bug; refuse it
        // rather than corrupt the list.
        let overlaps_next = self
            .free
            .get(at)
            .is_some_and(|&(start, _)| start < offset + size);
        let overlaps_previous = at > 0 && {
            let (start, length) = self.free[at - 1];
            start + length > offset
        };
        if overlaps_next || overlaps_previous {
            return;
        }
        self.used = self.used.saturating_sub(size);
        let joins_next = self
            .free
            .get(at)
            .is_some_and(|&(start, _)| start == offset + size);
        let joins_previous = at > 0 && {
            let (start, length) = self.free[at - 1];
            start + length == offset
        };
        match (joins_previous, joins_next) {
            (true, true) => {
                let next = self.free.remove(at).1;
                self.free[at - 1].1 += size + next;
            }
            (true, false) => self.free[at - 1].1 += size,
            (false, true) => {
                self.free[at].0 = offset;
                self.free[at].1 += size;
            }
            (false, false) => self.free.insert(at, (offset, size)),
        }
    }

    /// `used_kib peak_kib largest_free_kib misses` for the run log.
    pub fn summary(&self) -> String {
        format!(
            "used_kib {} peak_kib {} of {} largest_free_kib {} misses {}",
            self.used / 1024,
            self.peak / 1024,
            self.capacity / 1024,
            self.largest_free() / 1024,
            self.misses
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_hands_out_aligned_ranges_and_takes_them_back() {
        let mut heap = Heap::new(1024);
        let a = heap.alloc(100).unwrap();
        let b = heap.alloc(20).unwrap();
        assert_eq!((a, b), (0, 112));
        assert_eq!(heap.used(), 144);
        heap.free(a, 100);
        assert_eq!(heap.used(), 32);
        // The hole is reused first.
        assert_eq!(heap.alloc(96), Some(0));
        heap.free(0, 96);
        heap.free(b, 20);
        assert_eq!(heap.used(), 0);
        assert_eq!(heap.largest_free(), 1024);
        assert_eq!(heap.peak(), 144);
    }

    #[test]
    fn neighbours_join_whichever_side_frees_first() {
        let mut heap = Heap::new(4096);
        let blocks: Vec<usize> = (0..8).map(|_| heap.alloc(512).unwrap()).collect();
        assert_eq!(heap.largest_free(), 0);
        for &index in &[3usize, 5, 4, 0, 7, 1, 6, 2] {
            heap.free(blocks[index], 512);
        }
        assert_eq!(heap.largest_free(), 4096);
        assert_eq!(heap.free.len(), 1);
    }

    #[test]
    fn a_request_too_big_misses() {
        let mut heap = Heap::new(1024);
        assert_eq!(heap.alloc(2048), None);
        assert_eq!(heap.misses, 1);
        assert_eq!(heap.alloc(0), None);
        let a = heap.alloc(512).unwrap();
        let _b = heap.alloc(512).unwrap();
        heap.free(a, 512);
        // Fragmented: 512 free, but not 1,024 together.
        assert_eq!(heap.alloc(1024), None);
    }

    #[test]
    fn a_double_free_is_refused() {
        let mut heap = Heap::new(1024);
        let a = heap.alloc(64).unwrap();
        let _b = heap.alloc(64).unwrap();
        heap.free(a, 64);
        heap.free(a, 64);
        assert_eq!(heap.used(), 64);
        assert_eq!(heap.largest_free(), 1024 - 128 + 0);
    }

    /// A churn like a drive's: records of 0.1 to 1.6 MiB coming and going
    /// in a 40 MiB heap, up to 16 resident, never miss; run 0043 peaked at
    /// 19.5 MiB resident.
    #[test]
    fn a_drives_churn_fits() {
        let mut heap = Heap::new(40 << 20);
        let mut resident: Vec<(usize, usize)> = Vec::new();
        let mut seed = 12345u32;
        let mut next = || {
            seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            seed >> 8
        };
        for _ in 0..20_000 {
            if resident.len() >= 16 || (resident.len() > 8 && next() % 2 == 0) {
                let (offset, size) = resident.swap_remove(next() as usize % resident.len());
                heap.free(offset, size);
            } else {
                let size = 100_000 + (next() as usize % 1_500_000);
                let offset = heap.alloc(size).expect("fits");
                resident.push((offset, size));
            }
        }
        assert_eq!(heap.misses, 0);
    }
}
