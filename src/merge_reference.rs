//! The collision merge as it stood until 2026-12-26 (`record_residency` and
//! the grids of `region_geometry`), word for word but for its names and its
//! stage clocks: every resident record's triangles copied end to end into one
//! array a world, three grids of a `Vec` a cell filled a triangle at a time,
//! and the names' table cloned whole. The host tests and `mergereplay` keep
//! it beside the merge the runtime uses, to answer the same queries and to be
//! timed against it. Nothing on the Vita is built with it.

#![allow(dead_code)]

use crate::collision_source::CollisionSourceNames;
use crate::region_geometry::{
    grid_bin, is_original_ground, original_ground, GridBin, PhysicsTri, ORIGINAL_NOT_GROUND,
};
use crate::vecmath::{normalize, triangle_normal};
use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;
use std::time::Instant;

/// The cells of `range`'s triangles each kept to the indices outside
/// `range`, once each; how many of its triangles the grid holds.
fn remove_range_from(
    cells: &mut HashMap<(i32, i32), Vec<usize>>,
    coarse_cells: &mut HashMap<(i32, i32), Vec<usize>>,
    global: &mut Vec<usize>,
    range: std::ops::Range<usize>,
    triangles: &[PhysicsTri],
    accepts: fn(&PhysicsTri) -> bool,
) -> usize {
    let mut fine = std::collections::HashSet::new();
    let mut coarse = std::collections::HashSet::new();
    let mut in_global = false;
    let mut held = 0usize;
    for triangle in triangles.get(range.clone()).unwrap_or(&[]) {
        if !accepts(triangle) {
            continue;
        }
        held += 1;
        match grid_bin(&triangle.p) {
            GridBin::Global => in_global = true,
            bin @ GridBin::Fine { .. } => bin.for_each_cell(|cell| {
                fine.insert(cell);
            }),
            bin @ GridBin::Coarse { .. } => bin.for_each_cell(|cell| {
                coarse.insert(cell);
            }),
        }
    }
    let outside = |entry: &usize| !range.contains(entry);
    for cell in fine {
        if let Some(entries) = cells.get_mut(&cell) {
            entries.retain(outside);
        }
    }
    for cell in coarse {
        if let Some(entries) = coarse_cells.get_mut(&cell) {
            entries.retain(outside);
        }
    }
    if in_global {
        global.retain(outside);
    }
    held
}

#[derive(Debug, Default)]
pub struct CollisionGrid {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
    pub triangle_count: usize,
    /// The original's polygons among them (`original_collision`), binned
    /// again on their own: what a car that meets no drawn wall gathers
    /// (`drawn_walls`, Drawn walls No one), so its query never walks the
    /// drawn walls only to drop them. At the dyno's anchor the chassis box
    /// holds 3,717 of the grid's triangles, 16 of them the original's
    /// (`dynochassis`). The lists above are unchanged and still hold these
    /// too, for Everyone and Racers only and every other reader.
    pub original: CellLists,
}

/// One index of triangles by cell: the fine cells', the coarse cells' and
/// the global list, binned by [`grid_bin`] as every grid here bins.
#[derive(Debug, Default)]
pub struct CellLists {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
}

/// `index` into the lists of the cells `bin` occupies.
fn place(
    bin: GridBin,
    index: usize,
    cells: &mut HashMap<(i32, i32), Vec<usize>>,
    coarse_cells: &mut HashMap<(i32, i32), Vec<usize>>,
    global: &mut Vec<usize>,
) {
    match bin {
        GridBin::Global => global.push(index),
        bin @ GridBin::Fine { .. } => {
            bin.for_each_cell(|cell| cells.entry(cell).or_default().push(index))
        }
        bin @ GridBin::Coarse { .. } => {
            bin.for_each_cell(|cell| coarse_cells.entry(cell).or_default().push(index))
        }
    }
}

impl CellLists {
    pub fn clear(&mut self) {
        self.cells.clear();
        self.coarse_cells.clear();
        self.global_triangles.clear();
    }
}

#[derive(Debug, Default)]
pub struct DriveSurfaceGrid {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
    pub normals: Vec<[f32; 3]>,
    pub triangle_count: usize,
}

impl CollisionGrid {
    /// Whether a triangle belongs in this grid at all.
    pub fn accepts(triangle: &PhysicsTri) -> bool {
        triangle.body_collision
    }

    /// Whether a triangle belongs in [`Self::original`] as well.
    pub fn accepts_original(triangle: &PhysicsTri) -> bool {
        Self::accepts(triangle) && triangle.original_collision
    }

    /// Empty, for a rebuild over other triangles.
    pub fn clear(&mut self) {
        self.cells.clear();
        self.coarse_cells.clear();
        self.global_triangles.clear();
        self.triangle_count = 0;
        self.original.clear();
    }

    /// Adds one triangle's index, already known to be accepted.
    pub fn insert(&mut self, index: usize, triangle: &PhysicsTri) {
        if !Self::accepts(triangle) {
            return;
        }
        let bin = grid_bin(&triangle.p);
        place(
            bin,
            index,
            &mut self.cells,
            &mut self.coarse_cells,
            &mut self.global_triangles,
        );
        if triangle.original_collision {
            place(
                bin,
                index,
                &mut self.original.cells,
                &mut self.original.coarse_cells,
                &mut self.original.global_triangles,
            );
        }
        self.triangle_count += 1;
    }

    /// Removes one triangle's index, visiting only the cells it occupies.
    /// Takes every index in `range` out at once (the merge's eviction of a
    /// record's span, `record_residency`): each cell its triangles occupy
    /// kept to the indices outside `range` in one pass, where one `remove`
    /// a triangle walked a cell once per triangle in it.
    pub fn remove_range(&mut self, range: std::ops::Range<usize>, triangles: &[PhysicsTri]) {
        let held = remove_range_from(
            &mut self.cells,
            &mut self.coarse_cells,
            &mut self.global_triangles,
            range.clone(),
            triangles,
            Self::accepts,
        );
        remove_range_from(
            &mut self.original.cells,
            &mut self.original.coarse_cells,
            &mut self.original.global_triangles,
            range,
            triangles,
            Self::accepts_original,
        );
        self.triangle_count = self.triangle_count.saturating_sub(held);
    }
}

impl DriveSurfaceGrid {
    /// The drawn world's drive surfaces, or with [`original_ground`] the
    /// original's ground.
    pub fn accepts(triangle: &PhysicsTri) -> bool {
        if original_ground() {
            is_original_ground(triangle)
        } else {
            triangle.drive_surface
        }
    }

    /// Empty, for a rebuild over the same triangles.
    pub fn clear(&mut self) {
        self.cells.clear();
        self.coarse_cells.clear();
        self.global_triangles.clear();
        self.triangle_count = 0;
    }

    /// Adds one triangle's index and its normal. `normals` is indexed by
    /// triangle, so the caller must have sized it already.
    pub fn insert(&mut self, index: usize, triangle: &PhysicsTri) {
        if !Self::accepts(triangle) {
            return;
        }
        self.insert_accepted(index, triangle);
    }

    /// [`Self::insert`] without [`Self::accepts`]: for a grid of a ground
    /// chosen by the caller, as [`build_original_ground_grid`].
    fn insert_accepted(&mut self, index: usize, triangle: &PhysicsTri) {
        if index < self.normals.len() {
            self.normals[index] = normalize(triangle_normal(&triangle.p));
        }
        match grid_bin(&triangle.p) {
            GridBin::Global => self.global_triangles.push(index),
            bin @ GridBin::Fine { .. } => {
                bin.for_each_cell(|cell| self.cells.entry(cell).or_default().push(index))
            }
            bin @ GridBin::Coarse { .. } => {
                bin.for_each_cell(|cell| self.coarse_cells.entry(cell).or_default().push(index))
            }
        }
        self.triangle_count += 1;
    }

    /// Takes every index in `range` out at once (the merge's eviction of a
    /// record's span, `record_residency`): each cell its triangles occupy
    /// kept to the indices outside `range` in one pass, where one `remove`
    /// a triangle walked a cell once per triangle in it.
    pub fn remove_range(&mut self, range: std::ops::Range<usize>, triangles: &[PhysicsTri]) {
        let held = remove_range_from(
            &mut self.cells,
            &mut self.coarse_cells,
            &mut self.global_triangles,
            range,
            triangles,
            Self::accepts,
        );
        self.triangle_count = self.triangle_count.saturating_sub(held);
    }
}

/// The original collision's ground, the polygons a wheel reads its surface
/// off (`car_surface`, `0x5E72E0`): the up-facing original triangles, binned
/// as the drive grid bins.
#[derive(Clone, Debug, Default)]
pub struct SurfaceGrid {
    pub cells: HashMap<(i32, i32), Vec<usize>>,
    pub coarse_cells: HashMap<(i32, i32), Vec<usize>>,
    pub global_triangles: Vec<usize>,
}

impl SurfaceGrid {
    pub fn accepts(triangle: &PhysicsTri) -> bool {
        triangle.original_collision
            && !triangle.body_collision
            && (triangle.collision_flags & ORIGINAL_NOT_GROUND == 0
                || normalize(triangle_normal(&triangle.p))[2].abs() >= 0.3)
    }

    pub fn insert(&mut self, index: usize, triangle: &PhysicsTri) {
        if !Self::accepts(triangle) {
            return;
        }
        match grid_bin(&triangle.p) {
            GridBin::Global => self.global_triangles.push(index),
            bin @ GridBin::Fine { .. } => {
                bin.for_each_cell(|cell| self.cells.entry(cell).or_default().push(index))
            }
            bin @ GridBin::Coarse { .. } => {
                bin.for_each_cell(|cell| self.coarse_cells.entry(cell).or_default().push(index))
            }
        }
    }

    /// Takes every index in `range` out at once, as the grids above do.
    pub fn remove_range(&mut self, range: std::ops::Range<usize>, triangles: &[PhysicsTri]) {
        remove_range_from(
            &mut self.cells,
            &mut self.coarse_cells,
            &mut self.global_triangles,
            range,
            triangles,
            Self::accepts,
        );
    }

    pub fn clear(&mut self) {
        self.cells.clear();
        self.coarse_cells.clear();
        self.global_triangles.clear();
    }
}

/// One resident record's contribution to the merged physics.
#[derive(Clone)]
pub struct PhysicsPart {
    pub record: usize,
    pub triangles: Arc<Vec<PhysicsTri>>,
    pub names: Arc<CollisionSourceNames>,
}

/// What a merge's time is counted under.
#[derive(Clone, Copy, Debug)]
pub enum Stage {
    /// Evicted spans taken out of the four sets of cell lists and blanked.
    Remove,
    /// The added records' triangles copied into the array.
    Copy,
    /// The added records' triangles binned into the wheels' ground grid,
    /// each with its normal.
    Drive,
    /// Into the chassis walls' grid and its original's lists.
    Collision,
    /// Into the wheel surface's grid.
    Surface,
    /// The names of every resident record cloned into one table.
    Names,
}
pub const STAGES: usize = 6;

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
    pub surface_grid: SurfaceGrid,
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
    /// Nanoseconds this world's merges took, by [`Stage`].
    pub stages: [u64; STAGES],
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
            let clock = Instant::now();
            self.remove_span(&span);
            self.count(Stage::Remove, clock);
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
        let clock = Instant::now();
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
        self.count(Stage::Names, clock);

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

    fn count(&mut self, stage: Stage, since: Instant) {
        self.stages[stage as usize] += since.elapsed().as_nanos() as u64;
    }

    /// `range`'s triangles into the grids, a grid at a time so each has its
    /// own clock.
    fn index(&mut self, range: std::ops::Range<usize>) {
        let clock = Instant::now();
        for index in range.clone() {
            self.drive_surface_grid
                .insert(index, &self.triangles[index]);
        }
        self.count(Stage::Drive, clock);
        let clock = Instant::now();
        for index in range.clone() {
            self.collision_grid.insert(index, &self.triangles[index]);
        }
        self.count(Stage::Collision, clock);
        let clock = Instant::now();
        for index in range {
            self.surface_grid.insert(index, &self.triangles[index]);
        }
        self.count(Stage::Surface, clock);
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
        let clock = Instant::now();
        for (offset, triangle) in part.triangles.iter().enumerate() {
            self.triangles[start + offset] = triangle.clone();
            if triangle.original_collision {
                self.original_collision_triangles += 1;
            }
        }
        self.count(Stage::Copy, clock);
        self.index(start..start + len);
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
        let reserved = self
            .triangles
            .try_reserve_exact(total)
            .and_then(|()| self.drive_surface_grid.normals.try_reserve_exact(total))
            .map_err(|error| {
                format!(
                    "physics merge reserve failed triangles={} bytes={} error={}",
                    total,
                    total.saturating_mul(std::mem::size_of::<PhysicsTri>()),
                    error
                )
            });
        if let Err(error) = reserved {
            self.clear();
            return Err(error);
        }
        let clock = Instant::now();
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
        self.original_collision_triangles = self
            .triangles
            .iter()
            .filter(|triangle| triangle.original_collision)
            .count();
        self.count(Stage::Copy, clock);
        self.index(0..self.triangles.len());
        self.names = CollisionSourceNames {
            entries: entries.into_iter().collect(),
            ..CollisionSourceNames::default()
        };
        self.names.sort_for_lookup();
        self.records = parts.iter().map(|part| part.record).collect();
        Ok(())
    }
}
