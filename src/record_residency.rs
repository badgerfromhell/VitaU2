//! Bringing cooked records into the resident set: the load, and the merge
//! of every resident record's physics into the one snapshot the contact
//! code reads.
//!
//! A load asks for a record's physics, its visuals, or both. The cooked
//! file is read section by section, so a physics-only load is a couple of
//! hundred kilobytes. If there is no file, or it does not match the source
//! fingerprint, the record is cooked on the spot from the stream, and the
//! result is offered to a writer so the next visit is a read; whether that
//! write happens is the caller's (and the player's) choice.
//!
//! Physics is merged rather than queried per record so that the wheel and
//! chassis contact code, which takes one triangle list and two grids, does
//! not change. The merge is a concatenation and two grid builds, done off
//! the main thread, and the main thread swaps the three values in one go.

use crate::collision_source::CollisionSourceNames;
use crate::record_cook::{self, CookedBy, CookedRecord, Wants};
use crate::region_cook::PrepareInputs;
use crate::region_geometry::{CollisionGrid, DriveSurfaceGrid, PhysicsTri};
use crate::world_texture_decode::DecodedWorldTexture;
use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::time::Instant;

/// Where a load's data came from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadSource {
    /// Read from a cooked file.
    Cooked,
    /// No usable file: cooked from the stream on the spot.
    CookedNow,
}

/// One load: which record, which parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoadRequest {
    pub record: usize,
    pub wants: Wants,
}

/// A record loaded and ready for the main thread.
pub struct LoadedRecord {
    pub cooked: CookedRecord,
    /// One per texture slot when visuals were wanted, resolved from the
    /// resident packs or the file; empty otherwise.
    pub textures: Vec<Option<DecodedWorldTexture>>,
    pub wants: Wants,
    pub source: LoadSource,
    pub read_millis: u64,
    pub cook_millis: u64,
    pub total_millis: u64,
    /// Whether the writer accepted the freshly cooked bytes.
    pub written: bool,
    /// Size of the file read, or of the bytes cooked.
    pub file_bytes: usize,
    /// The race barriers' batches and physics triangles it kept (item 90).
    pub barriers: (usize, usize),
}

/// The cooked read buffer the record worker keeps between loads (item 193),
/// reserved once at its start while the heap is whole. Runs 0246 and 0250
/// refused 113 loads with 34 to 37 MiB free in 1,586 to 2,312 pieces: each
/// read asked for a fresh block of the whole file (Bayview's 349 files: 1.1
/// MB at the median, 5.7 at the 99th percentile, 6.8 at most) and gave it
/// back after the decode, the largest block a load asked for. A file past
/// it (the test tracks' regions, up to 40 MB) is read into a block of its
/// own, as before.
pub const KEPT_READ_BYTES: usize = 8 * 1024 * 1024;

/// A read buffer of [`KEPT_READ_BYTES`], or less when the heap refused it.
pub fn kept_read_buffer() -> Vec<u8> {
    let mut bytes = Vec::new();
    let _ = bytes.try_reserve_exact(KEPT_READ_BYTES);
    bytes
}

/// A cooked file into `kept` when it fits [`KEPT_READ_BYTES`] (grown to it
/// if the start could not reserve it all), else into a block of its own; a
/// block the heap refuses is `ErrorKind::OutOfMemory`, as `fs::read`'s.
fn read_cooked<'b>(
    path: &str,
    kept: &'b mut Vec<u8>,
    own: &'b mut Vec<u8>,
) -> std::io::Result<&'b [u8]> {
    use std::io::Read;
    let mut file = fs::File::open(path)?;
    let length = file.metadata()?.len() as usize;
    let out_of_memory = |_| std::io::Error::from(std::io::ErrorKind::OutOfMemory);
    let (buffer, wanted) = if length <= KEPT_READ_BYTES {
        (kept, KEPT_READ_BYTES)
    } else {
        (own, length)
    };
    buffer.clear();
    if length > buffer.capacity() {
        buffer.try_reserve_exact(wanted).map_err(out_of_memory)?;
    }
    file.read_to_end(buffer)?;
    Ok(buffer.as_slice())
}

/// Everything a load needs beyond the request.
pub struct Loader<'a> {
    pub inputs: PrepareInputs<'a>,
    pub fingerprint: u64,
    pub cache_directory: &'a str,
    pub cooked_by: CookedBy,
    /// The race barriers' tags the run's track stands
    /// (`race_barriers::RaceBarriers::on`): a record keeps those and the
    /// static world.
    pub barriers_on: crate::race_barriers::On,
}

impl Loader<'_> {
    pub fn path(&self, record: usize) -> String {
        record_cook::record_path(self.cache_directory, record, self.fingerprint)
    }

    /// Loads one record. `writer` is offered the encoded bytes of a record
    /// cooked on the spot and says whether it took them.
    pub fn load(
        &self,
        request: LoadRequest,
        writer: &mut dyn FnMut(&str, Vec<u8>) -> bool,
    ) -> Result<LoadedRecord, String> {
        self.load_with(request, writer, &mut Vec::new())
    }

    /// [`Self::load`] reading into the caller's kept buffer
    /// ([`kept_read_buffer`]), which keeps its block for the next load.
    pub fn load_with(
        &self,
        request: LoadRequest,
        writer: &mut dyn FnMut(&str, Vec<u8>) -> bool,
        kept: &mut Vec<u8>,
    ) -> Result<LoadedRecord, String> {
        let started = Instant::now();
        let path = self.path(request.record);
        let read_started = Instant::now();
        // A cooked file the heap could not take is the heap's fault, not the
        // file's: the load fails as an allocation failure, which the main
        // thread answers by making room and asking again. Run 0244 took a
        // refused 4 MiB read of record 155 for a stale file and cooked it on
        // the device, which held every load for 6.5 s and then aborted out
        // of memory (item 193).
        let mut own = Vec::new();
        let from_file = match read_cooked(&path, kept, &mut own) {
            Ok(bytes) if bytes.len() <= record_cook::COOKED_RECORD_MAXIMUM_BYTES => {
                match record_cook::decode_record_wants(bytes, self.fingerprint, request.wants) {
                    Ok(cooked) => Some((cooked, bytes.len())),
                    Err(error) if crate::stream_errors::is_allocation_failure(&error) => {
                        return Err(format!(
                            "record {} cooked file decode: {error}",
                            request.record
                        ));
                    }
                    // A stale or corrupt file is recooked, not trusted.
                    Err(_) => None,
                }
            }
            Err(error) if error.kind() == std::io::ErrorKind::OutOfMemory => {
                return Err(format!(
                    "record {} cooked file read reserve failed: {error}",
                    request.record
                ));
            }
            _ => None,
        };
        let read_millis = read_started.elapsed().as_millis() as u64;

        let (mut cooked, source, cook_millis, written, file_bytes) = match from_file {
            Some((cooked, bytes)) => (cooked, LoadSource::Cooked, 0, false, bytes),
            None => {
                let cook_started = Instant::now();
                let cooked = record_cook::cook_any(&self.inputs, request.record, self.cooked_by)?;
                let cook_millis = cook_started.elapsed().as_millis() as u64;
                let bytes = record_cook::encode_record(&cooked, self.fingerprint)?;
                let file_bytes = bytes.len();
                let written = writer(&path, bytes);
                (
                    cooked,
                    LoadSource::CookedNow,
                    cook_millis,
                    written,
                    file_bytes,
                )
            }
        };

        // A race's barriers stand only in the run its track switches them on
        // in (item 90).
        let barriers = record_cook::keep_barriers(&mut cooked, &self.barriers_on);

        let textures = if request.wants.visual {
            record_cook::resolve_textures(
                &cooked,
                self.inputs.y0_bytes,
                self.inputs.auxiliary_tpk_bytes,
                self.inputs.global_tpk_bytes,
            )?
        } else {
            Vec::new()
        };

        Ok(LoadedRecord {
            cooked,
            textures,
            wants: request.wants,
            source,
            read_millis,
            cook_millis,
            total_millis: started.elapsed().as_millis() as u64,
            written,
            file_bytes,
            barriers,
        })
    }
}

/// One resident record's contribution to the merged physics.
#[derive(Clone)]
pub struct PhysicsPart {
    pub record: usize,
    pub triangles: Arc<Vec<PhysicsTri>>,
    pub names: Arc<CollisionSourceNames>,
}

/// Triangle slots each of the two merge buffers is given when it is made.
///
/// The merged array is the largest single block the runtime asks the heap
/// for, and run 0039 lost 21 merges in a row at 140 to 170 km/h because a
/// block that size could not be found: 392 KB more on an array of 102,000
/// triangles meant a fresh 6.5 MB contiguous block, and the rebuild behind it
/// freed the array and asked for 6.1 MB. Both buffers are made at this size
/// while the heap is still unbroken, and rebuilds reuse the block they have.
/// Run 0039's merged arrays ran 95,000 to 128,000 triangles through the
/// failures and peaked at 202,295; above this they still grow, exactly.
///
/// *Raised 2026-09-29*: runs 0051 to 0059 peaked at 149,000 to 182,000
/// triangles, holes included, so the arrays outgrew 128,000 in every long
/// run, and each growth asked for a fresh block of the whole array and
/// freed the old one into the heap's middle. Run 0058 lost five merges at
/// 1,800 s asking for 8.3 MB with 23 MB free in 5,246 pieces, and every car
/// switch after them. At this size the arrays do not grow in any run
/// logged; each buffer is 13.6 MB, made at boot.
///
/// *Raised 2026-10-31*: v74's and v75's runs peaked at 210,256 to 226,620
/// triangles (runs 0204, 0212, 0220, 0224), past 200,000, and run 0224 lost
/// three merges at 155 s asking for 11.9 MB with 22 MB free in 4,702
/// pieces, then ran out of memory entering a shop at 544 s (its core dump:
/// `rust_oom` under `ShopSet::parse`). At 240,000 each buffer is 16.3 MB
/// with its normals, made at boot.
pub const MERGE_CAPACITY: usize = 240_000;

/// The snapshot the contact code reads.
///
/// Built whole by [`merge_physics`] and then brought forward by
/// [`MergedPhysics::update`], which touches only the records that changed.
#[derive(Default)]
pub struct MergedPhysics {
    pub records: Vec<usize>,
    pub triangles: Vec<PhysicsTri>,
    pub names: CollisionSourceNames,
    pub drive_surface_grid: DriveSurfaceGrid,
    pub collision_grid: CollisionGrid,
    /// The original collision's ground, where a wheel reads its surface
    /// (`car_surface`, item 66).
    pub surface_grid: crate::region_geometry::SurfaceGrid,
    pub original_collision_triangles: usize,
    pub merge_millis: u64,
    /// How many records were added or evicted by the last `update`. Zero after
    /// a full build, and what the run log reports so a merge that did nothing
    /// is distinguishable from one that rebuilt the world.
    pub changed_records: usize,
    /// How many times the array has been compacted, cumulative.
    pub compactions: usize,
    /// How many of those compactions were forced by a failed reserve rather
    /// than by waste, cumulative. Each is a merge run 0035 would have lost.
    pub reserve_fallbacks: usize,
    /// Which record owns which slice of `triangles`, and the holes between.
    /// Holes are kept coalesced and never touch the end of the array.
    spans: Vec<Span>,
    holes: Vec<Hole>,
    /// Makes the next append fail as a real reserve would, so the fallback
    /// can be tested without exhausting the host's memory.
    #[cfg(test)]
    fail_appends: bool,
    /// Makes a full build fail the same way.
    #[cfg(test)]
    fail_builds: bool,
}

/// One resident record's slice of the merged triangle array.
///
/// The slice is **stable**: a record keeps its span for as long as it is
/// resident, so every index in both grids stays valid while its neighbours
/// come and go. That is the whole of what makes the merge incremental.
#[derive(Clone)]
struct Span {
    record: usize,
    start: usize,
    len: usize,
    /// The exact allocation this span was filled from. A record reloaded with
    /// fresh triangles is a different `Arc`, and comparing pointers catches
    /// that without comparing 7,000 triangles.
    source: Arc<Vec<PhysicsTri>>,
}

/// A hole left by an evicted record, available to the next one that fits.
#[derive(Clone, Copy)]
struct Hole {
    start: usize,
    len: usize,
}

impl MergedPhysics {
    /// Brings the world up to date with `parts`, touching only the records
    /// that changed.
    ///
    /// The diff is taken against the world's own `spans`, so a world that is
    /// several updates stale simply has more to do, and an empty one does a
    /// full build. That is what lets the main thread and the worker pass two
    /// buffers back and forth without either keeping a change log.
    pub fn update(&mut self, parts: &[PhysicsPart]) -> Result<(), String> {
        let started = Instant::now();

        // An empty world, new or cleared after a failure, is a full build:
        // one reserve for the whole set, inside the block it already has,
        // rather than a record at a time with the array growing under each.
        if self.spans.is_empty() {
            self.clear();
            self.build_into(parts)?;
            self.merge_millis = started.elapsed().as_millis() as u64;
            self.changed_records = parts.len();
            return Ok(());
        }

        // Evict first, so the holes are available to the inserts below.
        let mut evicted = 0usize;
        let mut kept = Vec::<Span>::with_capacity(self.spans.len());
        for span in std::mem::take(&mut self.spans) {
            let still_wanted = parts.iter().any(|part| {
                part.record == span.record && Arc::ptr_eq(&part.triangles, &span.source)
            });
            if still_wanted {
                kept.push(span);
                continue;
            }
            self.remove_span(&span);
            self.release(span.start, span.len);
            evicted += 1;
        }
        self.spans = kept;

        let mut added = 0usize;
        for part in parts {
            if self.spans.iter().any(|span| {
                span.record == part.record && Arc::ptr_eq(&part.triangles, &span.source)
            }) {
                continue;
            }
            if let Err(error) = self.insert_part(part) {
                // Growing the array wants one contiguous block the size of
                // the whole array, holes included: run 0035's failure asked
                // for 14,410 more triangles on top of 148,802, with 34,954 of
                // those holes. A rebuild wants only the live triangles, and
                // it rebuilds inside the block this world already holds, so
                // it asks the heap for nothing when the holes were what the
                // growth was for. Until 2026-09-24 it freed that block first
                // and asked for a new one, which is what failed 21 times in
                // run 0039. Only if the live set outgrows the block is the
                // merge lost.
                self.compact(parts)
                    .map_err(|rebuild| format!("{error}; rebuild after it: {rebuild}"))?;
                self.merge_millis = started.elapsed().as_millis() as u64;
                // A rebuild touched every record.
                self.changed_records = parts.len();
                self.reserve_fallbacks += 1;
                return Ok(());
            }
            added += 1;
        }

        // The name table is a few hundred entries and rebuilding it is cheap
        // beside either grid, so it is not worth an incremental path.
        let mut entries = BTreeMap::<u32, String>::new();
        for part in parts {
            for (hash, name) in &part.names.entries {
                entries.entry(*hash).or_insert_with(|| name.clone());
            }
        }
        self.names = CollisionSourceNames {
            entries: entries.into_iter().collect(),
            ..CollisionSourceNames::default()
        };
        self.names.sort_for_lookup();

        self.records = parts.iter().map(|part| part.record).collect();
        self.merge_millis = started.elapsed().as_millis() as u64;
        self.changed_records = added + evicted;

        // Holes are only reused by a record that fits, so a long session of
        // shrinking records would leave the array mostly empty. Compacting
        // past half waste keeps that bounded; it is a full rebuild, and at
        // roughly one in a hundred updates it costs nothing on average.
        if self.wasted() * 2 > self.triangles.len() {
            self.compact(parts)?;
        }
        Ok(())
    }

    /// The slice of `triangles` a resident record owns; `None` when it is not
    /// resident (item 153: a wheel's ground is searched in one section's).
    pub fn span_of(&self, record: usize) -> Option<std::ops::Range<usize>> {
        self.spans
            .iter()
            .find(|span| span.record == record)
            .map(|span| span.start..span.start + span.len)
    }

    /// Triangle slots held by evicted records and not yet reused. Reported so
    /// a run log can say whether the array is fragmenting.
    pub fn hole_triangles(&self) -> usize {
        self.holes.iter().map(|hole| hole.len).sum()
    }

    fn wasted(&self) -> usize {
        self.hole_triangles()
    }

    /// Returns `len` slots at `start` to the free list.
    ///
    /// A freed span that touches a hole joins it, so two small evictions side
    /// by side can take a record neither could alone; and a hole that reaches
    /// the end of the array is cut off rather than kept, so the array only
    /// ever holds what something still owns up to its last live slot. Without
    /// either, run 0035's arrays ran at up to twice their live triangles.
    fn release(&mut self, start: usize, len: usize) {
        if len == 0 {
            return;
        }
        let mut hole = Hole { start, len };
        self.holes.retain(|other| {
            if other.start + other.len == hole.start {
                hole = Hole {
                    start: other.start,
                    len: other.len + hole.len,
                };
                false
            } else if hole.start + hole.len == other.start {
                hole.len += other.len;
                false
            } else {
                true
            }
        });
        if hole.start + hole.len == self.triangles.len() {
            // Only this buffer's contact code could name these slots, and it
            // is not the one being read: the main thread reads the other
            // buffer and forgets its contact history on every swap.
            self.triangles.truncate(hole.start);
            self.drive_surface_grid.normals.truncate(hole.start);
        } else {
            self.holes.push(hole);
        }
    }

    /// The drive grid again over the triangles held, after the ground's
    /// source changed (`region_geometry::set_original_ground`, item 132).
    pub fn rebuild_drive_grid(&mut self) {
        self.drive_surface_grid.clear();
        self.drive_surface_grid
            .normals
            .resize(self.triangles.len(), [0.0, 0.0, 1.0]);
        for (index, triangle) in self.triangles.iter().enumerate() {
            self.drive_surface_grid.insert(index, triangle);
        }
    }

    /// Takes every index of `span` out of both grids and blanks its slots.
    ///
    /// Blanking matters: a wheel-contact history entry can still name a
    /// triangle in a freed span, and an inert triangle is ignored where a
    /// stale one would be contacted.
    fn remove_span(&mut self, span: &Span) {
        let end = (span.start + span.len).min(self.triangles.len());
        let range = span.start.min(end)..end;
        self.drive_surface_grid
            .remove_range(range.clone(), &self.triangles);
        self.collision_grid
            .remove_range(range.clone(), &self.triangles);
        self.surface_grid
            .remove_range(range.clone(), &self.triangles);
        for index in range {
            if self.triangles[index].original_collision {
                self.original_collision_triangles =
                    self.original_collision_triangles.saturating_sub(1);
            }
            self.triangles[index] = PhysicsTri::inert();
        }
    }

    fn insert_part(&mut self, part: &PhysicsPart) -> Result<(), String> {
        let len = part.triangles.len();
        let start = match self
            .holes
            .iter()
            .enumerate()
            .filter(|(_, hole)| hole.len >= len)
            .min_by_key(|(_, hole)| hole.len)
        {
            Some((at, hole)) => {
                let start = hole.start;
                let remainder = hole.len - len;
                if remainder == 0 {
                    self.holes.remove(at);
                } else {
                    self.holes[at] = Hole {
                        start: start + len,
                        len: remainder,
                    };
                }
                start
            }
            None => {
                let start = self.triangles.len();
                #[cfg(test)]
                if self.fail_appends {
                    return Err("physics merge reserve failed (injected)".to_string());
                }
                // Exact, not amortised: doubling a 150,000-triangle array asks
                // the heap for 16 MB in one piece to add 800 KB, and on the
                // Vita's fixed heap (160 MB then) that is the request that fails.
                self.triangles.try_reserve_exact(len).map_err(|error| {
                    format!(
                        "physics merge reserve failed triangles={} bytes={} error={}",
                        len,
                        len.saturating_mul(std::mem::size_of::<PhysicsTri>()),
                        error
                    )
                })?;
                self.triangles.resize_with(start + len, PhysicsTri::inert);
                self.drive_surface_grid
                    .normals
                    .resize(self.triangles.len(), [0.0, 0.0, 1.0]);
                start
            }
        };
        for (offset, triangle) in part.triangles.iter().enumerate() {
            let index = start + offset;
            self.triangles[index] = triangle.clone();
            self.drive_surface_grid.insert(index, triangle);
            self.collision_grid.insert(index, triangle);
            self.surface_grid.insert(index, triangle);
            if triangle.original_collision {
                self.original_collision_triangles += 1;
            }
        }
        self.spans.push(Span {
            record: part.record,
            start,
            len,
            source: Arc::clone(&part.triangles),
        });
        Ok(())
    }

    /// Rebuilds from scratch, discarding the holes, inside the arrays this
    /// world already holds.
    ///
    /// If the live set does not fit and the growth fails, the world is left
    /// empty and the caller loses the merge; the empty world keeps its block
    /// for the next one.
    fn compact(&mut self, parts: &[PhysicsPart]) -> Result<(), String> {
        let millis = self.merge_millis;
        let changed = self.changed_records;
        self.clear();
        self.build_into(parts)?;
        self.merge_millis = millis;
        self.changed_records = changed;
        self.compactions += 1;
        Ok(())
    }

    /// An empty world whose arrays already hold `triangles` slots.
    pub fn with_capacity(triangles: usize) -> Result<Self, String> {
        let mut world = Self::default();
        world
            .triangles
            .try_reserve_exact(triangles)
            .map_err(|error| {
                format!(
                    "physics merge capacity reserve failed triangles={} bytes={} error={}",
                    triangles,
                    triangles.saturating_mul(std::mem::size_of::<PhysicsTri>()),
                    error
                )
            })?;
        world
            .drive_surface_grid
            .normals
            .try_reserve_exact(triangles)
            .map_err(|error| {
                format!("physics merge capacity reserve failed normals={triangles} error={error}")
            })?;
        Ok(world)
    }

    /// Empties the world and keeps what its arrays have allocated. The
    /// cumulative counters are the buffer's history and are kept too.
    pub fn clear(&mut self) {
        self.records.clear();
        self.triangles.clear();
        self.names = CollisionSourceNames::default();
        self.drive_surface_grid.cells.clear();
        self.drive_surface_grid.coarse_cells.clear();
        self.drive_surface_grid.global_triangles.clear();
        self.drive_surface_grid.normals.clear();
        self.drive_surface_grid.triangle_count = 0;
        self.collision_grid.clear();
        self.surface_grid.clear();
        self.original_collision_triangles = 0;
        self.spans.clear();
        self.holes.clear();
    }

    /// Fills an empty world with `parts`, end to end: one reserve for the
    /// whole set, which the block it already has usually covers. On failure
    /// the world is left empty.
    fn build_into(&mut self, parts: &[PhysicsPart]) -> Result<(), String> {
        let total = parts.iter().map(|part| part.triangles.len()).sum::<usize>();
        #[cfg(test)]
        let injected = self.fail_builds;
        #[cfg(not(test))]
        let injected = false;
        let reserved = if injected {
            Err("physics merge reserve failed (injected)".to_string())
        } else {
            self.triangles
                .try_reserve_exact(total)
                .and_then(|()| self.drive_surface_grid.normals.try_reserve_exact(total))
                .map_err(|error| {
                    format!(
                        "physics merge reserve failed triangles={} bytes={} error={}",
                        total,
                        total.saturating_mul(std::mem::size_of::<PhysicsTri>()),
                        error
                    )
                })
        };
        if let Err(error) = reserved {
            self.clear();
            return Err(error);
        }
        let mut entries = BTreeMap::<u32, String>::new();
        for part in parts {
            let start = self.triangles.len();
            self.triangles.extend_from_slice(&part.triangles);
            self.spans.push(Span {
                record: part.record,
                start,
                len: part.triangles.len(),
                source: Arc::clone(&part.triangles),
            });
            for (hash, name) in &part.names.entries {
                entries.entry(*hash).or_insert_with(|| name.clone());
            }
        }
        self.drive_surface_grid
            .normals
            .resize(self.triangles.len(), [0.0, 0.0, 1.0]);
        for index in 0..self.triangles.len() {
            let triangle = &self.triangles[index];
            self.drive_surface_grid.insert(index, triangle);
            self.collision_grid.insert(index, triangle);
            self.surface_grid.insert(index, triangle);
            if triangle.original_collision {
                self.original_collision_triangles += 1;
            }
        }
        self.names = CollisionSourceNames {
            entries: entries.into_iter().collect(),
            ..CollisionSourceNames::default()
        };
        self.names.sort_for_lookup();
        self.records = parts.iter().map(|part| part.record).collect();
        Ok(())
    }
}

/// Concatenates the parts and rebuilds the two grids over the result.
pub fn merge_physics(parts: &[PhysicsPart]) -> Result<MergedPhysics, String> {
    let started = Instant::now();
    let mut world = MergedPhysics::default();
    world.build_into(parts)?;
    world.merge_millis = started.elapsed().as_millis() as u64;
    world.changed_records = parts.len();
    Ok(world)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file within the kept size reads into the kept block, which keeps
    /// its address from one load to the next; a bigger one reads apart.
    #[test]
    fn a_cooked_read_reuses_its_kept_block() {
        let dir = std::env::temp_dir().join(format!("kept-read-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let small = dir.join("small.vrec");
        let big = dir.join("big.vrec");
        fs::write(&small, vec![7u8; 1000]).unwrap();
        fs::write(&big, vec![9u8; KEPT_READ_BYTES + 1]).unwrap();
        let mut kept = kept_read_buffer();
        assert_eq!(kept.capacity(), KEPT_READ_BYTES);
        let at = kept.as_ptr();
        let mut own = Vec::new();
        let read = read_cooked(small.to_str().unwrap(), &mut kept, &mut own).unwrap();
        assert_eq!(read, &[7u8; 1000][..]);
        assert_eq!((kept.as_ptr(), kept.capacity()), (at, KEPT_READ_BYTES));
        let mut own = Vec::new();
        let read = read_cooked(big.to_str().unwrap(), &mut kept, &mut own).unwrap();
        assert_eq!(read.len(), KEPT_READ_BYTES + 1);
        assert_eq!(kept.as_ptr(), at, "the kept block untouched");
        // A buffer the start could not reserve grows to the kept size once.
        let mut short = Vec::new();
        let mut own = Vec::new();
        read_cooked(small.to_str().unwrap(), &mut short, &mut own).unwrap();
        assert_eq!(short.capacity(), KEPT_READ_BYTES);
        fs::remove_dir_all(&dir).unwrap();
    }
    use crate::region_cook;
    use crate::track_streamer;
    use crate::vita_residency;
    use crate::vita_supplements;

    const L4RA: &str = "../nfsu2/TRACKS/L4RA.BUN";
    const STREAM: &str = "../nfsu2/TRACKS/STREAML4RA.BUN";

    fn triangle(x: f32) -> PhysicsTri {
        PhysicsTri {
            p: [[x, 0.0, 0.0], [x + 1.0, 0.0, 0.0], [x, 1.0, 0.0]],
            drive_surface: true,
            drive_surface_priority: 2,
            body_collision: false,
            body_one_sided: false,
            body_ledge_departure: false,
            collision_source: x as u32,
            original_collision: x > 5.0,
            collision_surface: 0,
            collision_flags: 0,
            collision_material: 0,
            collision_reference_flags: 0,
            barrier: 0,
        }
    }

    /// Two records' physics become one list, one name table and two grids.
    #[test]
    fn a_merge_concatenates_and_rebuilds_the_grids() {
        let mut names_a = CollisionSourceNames::default();
        names_a.record(1, "ROAD", "A");
        let mut names_b = CollisionSourceNames::default();
        names_b.record(9, "WALL", "B");
        names_b.record(1, "ROAD", "DUPLICATE");
        let parts = [
            PhysicsPart {
                record: 30,
                triangles: Arc::new(vec![triangle(1.0), triangle(2.0)]),
                names: Arc::new(names_a),
            },
            PhysicsPart {
                record: 31,
                triangles: Arc::new(vec![triangle(9.0)]),
                names: Arc::new(names_b),
            },
        ];
        let merged = merge_physics(&parts).expect("merge");
        assert_eq!(merged.records, vec![30, 31]);
        assert_eq!(merged.triangles.len(), 3);
        assert_eq!(merged.original_collision_triangles, 1);
        assert_eq!(merged.names.lookup(1), "ROAD/A");
        assert_eq!(merged.names.lookup(9), "WALL/B");
        assert!(
            merged.drive_surface_grid.cells.len()
                + merged.drive_surface_grid.global_triangles.len()
                > 0
        );
        assert!(merged.collision_grid.triangle_count > 0 || merged.collision_grid.cells.is_empty());
    }

    struct Fixture {
        directory: track_streamer::TrackStreamer,
        residency_index: vita_residency::VitaResidencyIndex,
        supplemental_index: vita_supplements::VitaSupplementIndex,
        y0_bytes: Vec<u8>,
        auxiliary: Vec<Vec<u8>>,
    }

    fn fixture() -> Option<Fixture> {
        let l4ra = fs::read(L4RA).ok()?;
        let directory = track_streamer::parse_track_streamer(&l4ra).expect("directory");
        let residency_index =
            vita_residency::VitaResidencyIndex::build(&directory, STREAM).expect("residency");
        let supplemental_index =
            vita_supplements::VitaSupplementIndex::build(&directory, STREAM).expect("supplements");
        let y0_bytes = region_cook::read_y0(&directory, STREAM).expect("Y0");
        let auxiliary = region_cook::read_auxiliary_banks(&directory, STREAM).expect("banks");
        Some(Fixture {
            directory,
            residency_index,
            supplemental_index,
            y0_bytes,
            auxiliary,
        })
    }

    /// First load cooks and offers the bytes; the second reads them back and
    /// a physics-only read leaves the visual sections empty.
    #[test]
    fn a_load_cooks_once_and_then_reads() {
        let Some(fixture) = fixture() else {
            return;
        };
        let auxiliary = fixture
            .auxiliary
            .iter()
            .map(|b| b.as_slice())
            .collect::<Vec<_>>();
        let inputs = PrepareInputs {
            directory: &fixture.directory,
            residency_index: &fixture.residency_index,
            supplemental_index: &fixture.supplemental_index,
            stream_path: STREAM,
            y0_bytes: &fixture.y0_bytes,
            auxiliary_tpk_bytes: &auxiliary,
            global_tpk_bytes: &[],
            routes: None,
            scenery: None,
            animation: None,
            barriers: None,
            visible: None,
        };
        let fingerprint =
            region_cook::cooked_fingerprint(&fixture.directory, &fixture.y0_bytes, &auxiliary, &[]);
        let directory = std::env::temp_dir()
            .join(format!("nfsu2-record-residency-{}", std::process::id()))
            .to_string_lossy()
            .into_owned();
        let _ = fs::remove_dir_all(&directory);
        fs::create_dir_all(&directory).expect("temp dir");
        let loader = Loader {
            inputs,
            fingerprint,
            cache_directory: &directory,
            cooked_by: CookedBy::Pc,
            barriers_on: crate::race_barriers::On::none(),
        };
        let mut writes = 0usize;
        let mut writer = |path: &str, bytes: Vec<u8>| {
            writes += 1;
            fs::write(path, bytes).is_ok()
        };
        let first = loader
            .load(
                LoadRequest {
                    record: 243,
                    wants: Wants::ALL,
                },
                &mut writer,
            )
            .expect("first load");
        assert_eq!(first.source, LoadSource::CookedNow);
        assert!(first.written);
        assert!(first.cook_millis > 0 || first.total_millis >= first.cook_millis);
        assert!(!first.cooked.physics.is_empty());
        assert!(!first.textures.is_empty());
        let second = loader
            .load(
                LoadRequest {
                    record: 243,
                    wants: Wants::PHYSICS,
                },
                &mut writer,
            )
            .expect("second load");
        assert_eq!(second.source, LoadSource::Cooked);
        assert!(!second.written);
        assert_eq!(second.cooked.physics.len(), first.cooked.physics.len());
        assert!(second.cooked.retained.textured_vertices.is_empty());
        assert!(second.textures.is_empty());
        assert_eq!(second.file_bytes, first.file_bytes);
        assert_eq!(writes, 1);
        let _ = fs::remove_dir_all(&directory);
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;
    use std::collections::BTreeSet;

    /// A record's worth of triangles, deterministic from its number so two
    /// builds of the same record agree and two different records do not. One
    /// in seventeen is huge, so the coarse and global layers are exercised
    /// rather than only the fine cells.
    fn part(record: usize, count: usize) -> PhysicsPart {
        let mut triangles = Vec::with_capacity(count);
        for i in 0..count {
            let x = (record * 37 + i * 3) as f32 * 0.7;
            let y = (record * 11 + i * 5) as f32 * 0.9;
            let reach = if i % 17 == 0 { 400.0 } else { 3.0 };
            let mut triangle = PhysicsTri::inert();
            triangle.p = [
                [x, y, 1.0],
                [x + reach, y + 0.5, 1.0],
                [x + 0.5, y + reach, 1.0],
            ];
            triangle.drive_surface = i % 2 == 0;
            triangle.body_collision = i % 3 == 0;
            triangle.original_collision = i % 5 == 0;
            triangle.collision_source = record as u32;
            triangles.push(triangle);
        }
        let mut names = CollisionSourceNames::default();
        names.entries = vec![(record as u32, format!("record {record}"))];
        PhysicsPart {
            record,
            triangles: Arc::new(triangles),
            names: Arc::new(names),
        }
    }

    /// What a grid indexes, as a set of *triangles* rather than of indices.
    ///
    /// The incremental world places a record wherever there is room, so its
    /// indices differ from a full rebuild's by design. Only the geometry those
    /// indices point at has to agree, and that is what this compares.
    fn contents(
        world: &MergedPhysics,
        cells: &std::collections::HashMap<(i32, i32), Vec<usize>>,
        coarse: &std::collections::HashMap<(i32, i32), Vec<usize>>,
        global: &[usize],
    ) -> BTreeSet<(i64, i64, u32, i64)> {
        let mut out = BTreeSet::new();
        let key = |cell: (i32, i32), index: usize, layer: i64| {
            let triangle = &world.triangles[index];
            (
                cell.0 as i64 * 100_000 + cell.1 as i64,
                (triangle.p[0][0] * 100.0) as i64,
                triangle.collision_source,
                layer,
            )
        };
        for (cell, held) in cells {
            for index in held {
                out.insert(key(*cell, *index, 0));
            }
        }
        for (cell, held) in coarse {
            for index in held {
                out.insert(key(*cell, *index, 1));
            }
        }
        for index in global {
            out.insert(key((0, 0), *index, 2));
        }
        out
    }

    fn drive_contents(world: &MergedPhysics) -> BTreeSet<(i64, i64, u32, i64)> {
        contents(
            world,
            &world.drive_surface_grid.cells,
            &world.drive_surface_grid.coarse_cells,
            &world.drive_surface_grid.global_triangles,
        )
    }

    fn surface_contents(world: &MergedPhysics) -> BTreeSet<(i64, i64, u32, i64)> {
        contents(
            world,
            &world.surface_grid.cells,
            &world.surface_grid.coarse_cells,
            &world.surface_grid.global_triangles,
        )
    }

    fn body_contents(world: &MergedPhysics) -> BTreeSet<(i64, i64, u32, i64)> {
        contents(
            world,
            &world.collision_grid.cells,
            &world.collision_grid.coarse_cells,
            &world.collision_grid.global_triangles,
        )
    }

    fn original_wall_contents(world: &MergedPhysics) -> BTreeSet<(i64, i64, u32, i64)> {
        contents(
            world,
            &world.collision_grid.original.cells,
            &world.collision_grid.original.coarse_cells,
            &world.collision_grid.original.global_triangles,
        )
    }

    /// The property the whole change rests on: however a world was reached, it
    /// indexes exactly what a build from scratch would.
    fn assert_matches_full_build(world: &MergedPhysics, parts: &[PhysicsPart]) {
        let full = merge_physics(parts).expect("full build");
        assert_eq!(
            drive_contents(world),
            drive_contents(&full),
            "drive grid differs from a full build"
        );
        assert_eq!(
            body_contents(world),
            body_contents(&full),
            "collision grid differs from a full build"
        );
        assert_eq!(
            original_wall_contents(world),
            original_wall_contents(&full),
            "the collision grid's original walls differ from a full build"
        );
        assert_eq!(
            surface_contents(world),
            surface_contents(&full),
            "surface grid differs from a full build"
        );
        assert_eq!(
            world.original_collision_triangles, full.original_collision_triangles,
            "original-collision count drifted"
        );
        assert_eq!(world.records, full.records);
        assert_eq!(world.names.entries.len(), full.names.entries.len());
    }

    /// One record in, one out, which is the ordinary streaming case.
    #[test]
    fn adding_and_evicting_records_matches_a_full_build() {
        let a = part(3, 140);
        let b = part(4, 90);
        let c = part(5, 210);
        let mut world = MergedPhysics::default();
        for set in [
            vec![a.clone(), b.clone()],
            vec![a.clone(), b.clone(), c.clone()],
            vec![b.clone(), c.clone()],
            vec![c.clone()],
            vec![a.clone(), c.clone()],
        ] {
            world.update(&set).expect("update");
            assert_matches_full_build(&world, &set);
        }
    }

    /// A world several updates stale still lands in the right place, which is
    /// what makes the two-buffer ping-pong safe: the spare the worker is handed
    /// is always one update behind, and after a failure it can be many.
    #[test]
    fn a_stale_buffer_catches_up_in_one_update() {
        let parts: Vec<PhysicsPart> = (1..=6).map(|r| part(r, 70 + r * 13)).collect();
        let mut world = MergedPhysics::default();
        world.update(&parts[..3]).expect("first");
        let wanted = vec![parts[4].clone(), parts[5].clone(), parts[0].clone()];
        world.update(&wanted).expect("catch up");
        assert_matches_full_build(&world, &wanted);
        assert_eq!(world.changed_records, 4, "two evicted and two added");
    }

    /// An evicted record's slots are reused by one that fits, and nothing is
    /// left indexing them in between.
    ///
    /// A record stays resident throughout so the waste never passes half the
    /// array and the compaction path is not the thing under test.
    #[test]
    fn a_hole_is_reused_and_never_indexed_while_empty() {
        let staying = part(6, 400);
        let big = part(7, 300);
        let tail = part(9, 250);
        let small = part(8, 120);
        let mut world = MergedPhysics::default();
        world
            .update(&[staying.clone(), big.clone(), tail.clone()])
            .expect("first");
        let before = world.triangles.len();
        let occupied = drive_contents(&world).len();

        world
            .update(&[staying.clone(), tail.clone()])
            .expect("evict");
        assert_eq!(world.hole_triangles(), big.triangles.len());
        assert_eq!(world.compactions, 0, "this case should not have compacted");
        assert!(
            drive_contents(&world).len() < occupied,
            "the evicted record is still indexed"
        );
        let hole = staying.triangles.len()..staying.triangles.len() + big.triangles.len();
        assert!(
            world.triangles[hole]
                .iter()
                .all(|t| !t.drive_surface && !t.body_collision),
            "the hole still holds live geometry"
        );
        assert_matches_full_build(&world, &[staying.clone(), tail.clone()]);

        world
            .update(&[staying.clone(), tail.clone(), small.clone()])
            .expect("reuse");
        assert_eq!(
            world.triangles.len(),
            before,
            "a record that fits should not have grown the array"
        );
        assert_matches_full_build(&world, &[staying, tail, small]);
    }

    /// The v50 fault, pinned at the query rather than at the cells: a world
    /// that started as `Default` - the spare buffer, and every buffer after a
    /// failed merge - must answer a point lookup exactly as a full build does.
    ///
    /// It did not. Its grids carried a cell size of zero, every lookup divided
    /// by it, and the car fell through the map on every other merge.
    #[test]
    fn a_world_grown_from_empty_answers_a_lookup_like_a_full_build() {
        let parts: Vec<PhysicsPart> = (1..=4).map(|r| part(r, 60 + r * 25)).collect();
        let mut world = MergedPhysics::default();
        world.update(&parts).expect("grow from empty");
        let full = merge_physics(&parts).expect("full build");
        let under = |world: &MergedPhysics, point: [f32; 2]| {
            let mut found = world
                .drive_surface_grid
                .cells
                .get(&crate::region_geometry::fine_cell(point))
                .map(|held| {
                    held.iter()
                        .map(|&index| {
                            let t = &world.triangles[index];
                            ((t.p[0][0] * 100.0) as i64, t.collision_source)
                        })
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
            found.sort_unstable();
            found
        };
        let mut looked = 0usize;
        for triangle in full.triangles.iter().filter(|t| t.drive_surface) {
            let point = [
                (triangle.p[0][0] + triangle.p[1][0] + triangle.p[2][0]) / 3.0,
                (triangle.p[0][1] + triangle.p[1][1] + triangle.p[2][1]) / 3.0,
            ];
            let expected = under(&full, point);
            if expected.is_empty() {
                // A huge triangle lives in the coarse layer, not the fine one.
                continue;
            }
            assert_eq!(under(&world, point), expected, "lookup at {point:?}");
            looked += 1;
        }
        assert!(looked > 100, "only {looked} lookups compared");
    }

    /// Two evictions side by side make one hole, and a record neither could
    /// take alone fits it without growing the array.
    #[test]
    fn neighbouring_holes_join_and_take_a_bigger_record() {
        let first = part(30, 400);
        let a = part(31, 100);
        let b = part(32, 100);
        let last = part(33, 400);
        let mid = part(34, 180);
        let mut world = MergedPhysics::default();
        world
            .update(&[first.clone(), a.clone(), b.clone(), last.clone()])
            .expect("seed");
        let before = world.triangles.len();
        world
            .update(&[first.clone(), b.clone(), last.clone()])
            .expect("evict a");
        world
            .update(&[first.clone(), last.clone()])
            .expect("evict b");
        assert_eq!(world.hole_triangles(), 200, "the two holes did not join");
        world
            .update(&[first.clone(), last.clone(), mid.clone()])
            .expect("fit");
        assert_eq!(
            world.triangles.len(),
            before,
            "the joined hole was not used"
        );
        assert_matches_full_build(&world, &[first, last, mid]);
    }

    /// Evicting the record at the end shortens the array instead of leaving a
    /// hole there, so the next append lands where it was.
    #[test]
    fn a_hole_at_the_end_is_cut_off() {
        let first = part(40, 300);
        let last = part(41, 200);
        let mut world = MergedPhysics::default();
        world.update(&[first.clone(), last.clone()]).expect("seed");
        world.update(std::slice::from_ref(&first)).expect("evict");
        assert_eq!(world.hole_triangles(), 0);
        assert_eq!(world.triangles.len(), first.triangles.len());
        assert_eq!(
            world.drive_surface_grid.normals.len(),
            world.triangles.len()
        );
        assert_matches_full_build(&world, &[first]);
    }

    /// A reserve that fails rebuilds from the live triangles instead of losing
    /// the merge, which is what run 0035's failure at t=1321 should have done.
    #[test]
    fn a_failed_reserve_falls_back_to_a_rebuild() {
        let first = part(50, 300);
        let second = part(51, 200);
        let mut world = MergedPhysics::default();
        world.update(std::slice::from_ref(&first)).expect("seed");
        world.fail_appends = true;
        world
            .update(&[first.clone(), second.clone()])
            .expect("the fallback should have rebuilt");
        assert_eq!(world.reserve_fallbacks, 1);
        assert_eq!(world.compactions, 1);
        assert_matches_full_build(&world, &[first, second]);
    }

    /// A record reloaded with fresh triangles is replaced, not kept, even
    /// though its number did not change.
    #[test]
    fn a_reloaded_record_replaces_its_span() {
        let first = part(9, 100);
        let moved = PhysicsPart {
            record: 9,
            triangles: Arc::new(
                first
                    .triangles
                    .iter()
                    .map(|triangle| {
                        let mut triangle = triangle.clone();
                        triangle.p[0][0] += 500.0;
                        triangle.p[1][0] += 500.0;
                        triangle.p[2][0] += 500.0;
                        triangle
                    })
                    .collect(),
            ),
            names: Arc::clone(&first.names),
        };
        let mut world = MergedPhysics::default();
        world.update(&[first]).expect("first");
        world.update(std::slice::from_ref(&moved)).expect("reload");
        assert_eq!(world.changed_records, 2, "one evicted and one added");
        assert_matches_full_build(&world, &[moved]);
    }

    /// Repeated churn compacts rather than growing without bound. Forty
    /// visitors through a 400-triangle resident set is a few minutes of
    /// driving.
    #[test]
    fn churn_compacts_instead_of_growing_for_ever() {
        let mut world = MergedPhysics::default();
        let resident = part(20, 400);
        world.update(std::slice::from_ref(&resident)).expect("seed");
        for round in 0..40 {
            let visitor = part(100 + round, 30);
            world.update(&[resident.clone(), visitor]).expect("add");
            world.update(std::slice::from_ref(&resident)).expect("drop");
        }
        assert!(
            world.triangles.len() < 2_000,
            "array grew to {} for a 400-triangle resident set",
            world.triangles.len()
        );
        assert_matches_full_build(&world, &[resident]);
    }

    /// A rebuild forced by a failed append reuses the array it had rather
    /// than freeing it and asking the heap for another: run 0039's 21 lost
    /// merges were that request failing.
    #[test]
    fn a_rebuild_keeps_the_block_it_had() {
        let first = part(60, 300);
        let second = part(61, 200);
        let mut world = MergedPhysics::with_capacity(2_000).expect("capacity");
        world.update(std::slice::from_ref(&first)).expect("seed");
        let block = world.triangles.as_ptr();
        world.fail_appends = true;
        world
            .update(&[first.clone(), second.clone()])
            .expect("rebuild inside the block");
        assert_eq!(world.triangles.as_ptr(), block, "the rebuild reallocated");
        assert!(world.triangles.capacity() >= 2_000);
        assert_matches_full_build(&world, &[first, second]);
    }

    /// A world made at capacity builds a set that fits without growing.
    #[test]
    fn a_world_at_capacity_builds_without_growing() {
        let parts: Vec<PhysicsPart> = (1..=5).map(|r| part(r, 100 + r * 10)).collect();
        let mut world = MergedPhysics::with_capacity(1_000).expect("capacity");
        let block = world.triangles.as_ptr();
        world.update(&parts).expect("build");
        assert_eq!(world.triangles.as_ptr(), block);
        assert_matches_full_build(&world, &parts);
    }

    /// A merge that fails outright leaves an empty world that still builds
    /// the next set, in the same block: the Vita hands it back for reuse
    /// instead of dropping it.
    #[test]
    fn a_failed_world_is_empty_and_builds_again() {
        let first = part(70, 300);
        let second = part(71, 200);
        let mut world = MergedPhysics::with_capacity(2_000).expect("capacity");
        world.update(std::slice::from_ref(&first)).expect("seed");
        let block = world.triangles.as_ptr();
        world.fail_appends = true;
        world.fail_builds = true;
        assert!(world.update(&[first.clone(), second.clone()]).is_err());
        assert!(world.records.is_empty() && world.triangles.is_empty());
        world.fail_appends = false;
        world.fail_builds = false;
        world
            .update(&[first.clone(), second.clone()])
            .expect("again");
        assert_eq!(world.triangles.as_ptr(), block);
        assert_matches_full_build(&world, &[first, second]);
    }

    /// Nothing resident is an empty world rather than a panic.
    #[test]
    fn an_empty_part_list_is_an_empty_world() {
        let mut world = MergedPhysics::default();
        world.update(&[]).expect("empty");
        assert!(world.records.is_empty());
        assert_eq!(world.original_collision_triangles, 0);
        assert_matches_full_build(&world, &[]);
    }
}
