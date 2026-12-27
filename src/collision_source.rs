//! Identity for the world faces the chassis collides with.
//!
//! The Vita runtime stores only a 32-bit hash on each physics triangle,
//! because a resident neighbourhood holds tens of thousands of them and a
//! per-triangle name would cost several MiB of the console's budget. That made
//! the v25 hardware log unreadable on its own: naming the two blockers in that
//! run meant brute-forcing hashes back through a generated multi-megabyte HTML
//! scene of the same region.
//!
//! [`CollisionSourceNames`] restores the identity at a cost proportional to
//! the number of *distinct* sources rather than the number of triangles.

/// Upper bound on retained names. A resident neighbourhood has a few hundred
/// distinct sources; this only exists so a pathological region cannot grow the
/// table without limit on a 512 MiB console.
pub const COLLISION_SOURCE_NAME_LIMIT: usize = 4096;

/// FNV-1a over `object_name`, a `0xFF` separator, `mesh_name` and the
/// little-endian texture hash.
///
/// The separator matters: without it `("ab", "c")` and `("a", "bc")` would
/// collide, and scenery/mesh names share many prefixes.
pub fn collision_source_hash(object_name: &str, mesh_name: &str, texture_hash: u32) -> u32 {
    let mut hash = 0x811c_9dc5u32;
    for byte in object_name
        .bytes()
        .chain([0xff])
        .chain(mesh_name.bytes())
        .chain(texture_hash.to_le_bytes())
    {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(0x0100_0193);
    }
    hash
}

/// Diagnostic names for collision-source hashes, kept sorted by hash so a
/// lookup on a contact frame is a binary search rather than a full scan.
#[derive(Clone, Default, Debug)]
pub struct CollisionSourceNames {
    pub entries: Vec<(u32, String)>,
}

impl CollisionSourceNames {
    /// Records `object_name/mesh_name` under `hash`. Repeated calls for the
    /// same hash are ignored, so callers may call this per triangle.
    pub fn record(&mut self, hash: u32, object_name: &str, mesh_name: &str) {
        if self.entries.len() >= COLLISION_SOURCE_NAME_LIMIT {
            return;
        }
        if let Err(slot) = self.entries.binary_search_by_key(&hash, |entry| entry.0) {
            self.entries
                .insert(slot, (hash, format!("{object_name}/{mesh_name}")));
        }
    }

    /// The name for `hash`, or `"unnamed"` when the source was never recorded
    /// (an original-collision face, or one from a region cooked before the
    /// table existed).
    pub fn lookup(&self, hash: u32) -> &str {
        self.find(hash).unwrap_or(Self::UNNAMED)
    }

    /// What [`Self::lookup`] calls a source it has no name for.
    pub const UNNAMED: &'static str = "unnamed";

    /// The name for `hash`, if this table has it.
    pub fn find(&self, hash: u32) -> Option<&str> {
        let slot = self
            .entries
            .binary_search_by_key(&hash, |entry| entry.0)
            .ok()?;
        Some(self.entries[slot].1.as_str())
    }

    /// Restores the sorted invariant after decoding an untrusted cooked file.
    pub fn sort_for_lookup(&mut self) {
        if !self.entries.is_sorted_by_key(|entry| entry.0) {
            self.entries.sort_by_key(|entry| entry.0);
        }
    }

    pub fn estimated_bytes(&self) -> usize {
        self.entries
            .capacity()
            .saturating_mul(std::mem::size_of::<(u32, String)>())
            .saturating_add(self.entries.iter().map(|entry| entry.1.capacity()).sum())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_separator_keeps_shifted_name_pairs_distinct() {
        assert_ne!(
            collision_source_hash("ab", "c", 7),
            collision_source_hash("a", "bc", 7)
        );
    }

    #[test]
    fn the_texture_hash_participates() {
        assert_ne!(
            collision_source_hash("TRN_CN_TerrainA", "mesh0", 1),
            collision_source_hash("TRN_CN_TerrainA", "mesh0", 2)
        );
    }

    #[test]
    fn a_recorded_source_resolves_to_its_name() {
        let mut names = CollisionSourceNames::default();
        let hash = collision_source_hash("XO_TrainFlatBedA_1a_BS_00", "deck", 0x1234);
        names.record(hash, "XO_TrainFlatBedA_1a_BS_00", "deck");
        assert_eq!(names.lookup(hash), "XO_TrainFlatBedA_1a_BS_00/deck");
    }

    #[test]
    fn an_unrecorded_source_is_reported_rather_than_panicking() {
        let names = CollisionSourceNames::default();
        assert_eq!(names.lookup(0xDEAD_BEEF), "unnamed");
    }

    #[test]
    fn repeated_records_do_not_duplicate_and_stay_sorted() {
        let mut names = CollisionSourceNames::default();
        for hash in [900u32, 40, 700, 40, 1, 900] {
            names.record(hash, "object", "mesh");
        }
        let hashes: Vec<u32> = names.entries.iter().map(|entry| entry.0).collect();
        assert_eq!(hashes, vec![1, 40, 700, 900]);
    }

    #[test]
    fn every_recorded_hash_is_still_findable_after_many_inserts() {
        let mut names = CollisionSourceNames::default();
        let recorded: Vec<u32> = (0..500u32)
            .map(|index| {
                let object = format!("object{index}");
                let hash = collision_source_hash(&object, "mesh", index);
                names.record(hash, &object, "mesh");
                hash
            })
            .collect();
        for (index, hash) in recorded.iter().enumerate() {
            assert_eq!(names.lookup(*hash), format!("object{index}/mesh"));
        }
    }

    #[test]
    fn the_table_stops_growing_at_the_limit() {
        let mut names = CollisionSourceNames::default();
        for index in 0..(COLLISION_SOURCE_NAME_LIMIT as u32 + 64) {
            names.record(index, "object", "mesh");
        }
        assert_eq!(names.entries.len(), COLLISION_SOURCE_NAME_LIMIT);
    }

    #[test]
    fn decoding_an_unsorted_table_is_repaired_before_lookup() {
        let mut names = CollisionSourceNames {
            entries: vec![
                (900, "c".to_string()),
                (1, "a".to_string()),
                (40, "b".to_string()),
            ],
        };
        names.sort_for_lookup();
        assert_eq!(names.lookup(1), "a");
        assert_eq!(names.lookup(40), "b");
        assert_eq!(names.lookup(900), "c");
    }
}
