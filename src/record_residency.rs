//! Bringing cooked records into the resident set: the load, and the world
//! the contact code reads, a list of the resident records' own physics.
//!
//! A load asks for a record's physics, its visuals, or both. The cooked
//! file is read section by section, so a physics-only load is a couple of
//! hundred kilobytes. If there is no file, or it does not match the source
//! fingerprint, the record is cooked on the spot from the stream, and the
//! result is offered to a writer so the next visit is a read; whether that
//! write happens is the caller's (and the player's) choice.
//!
//! The wheel and chassis contact code takes one triangle list and three
//! grids; the merged world answers as those over the resident records'
//! own ([`MergedPhysics`]).

use crate::collision_source::CollisionSourceNames;
use crate::record_cook::{self, CookedBy, CookedRecord, Wants};
use crate::region_cook::{self, PrepareInputs};
use crate::region_geometry::{
    CollisionGrid, DriveSurfaceGrid, List, PhysicsTri, RecordIndex, SurfaceGrid, Triangles,
};
use crate::world_texture_decode::DecodedWorldTexture;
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
    /// The record but for its physics, which is in `physics`.
    pub cooked: CookedRecord,
    /// Its collision, indexed, when physics was wanted.
    pub physics: Option<Arc<RecordPhysics>>,
    /// One per texture slot when visuals were wanted, resolved from the
    /// resident packs or the file; empty otherwise.
    pub textures: Vec<Option<DecodedWorldTexture>>,
    pub wants: Wants,
    pub source: LoadSource,
    pub read_millis: u64,
    pub cook_millis: u64,
    /// Its physics' index (`RecordPhysics::new`).
    pub index_millis: u64,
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
    /// `auxiliary_tpk_bytes` whole, or, with `banks_whole` false, the
    /// texture banks alone (`region_cook::AuxiliaryBanks`): a cooked
    /// record's load reads no other.
    pub inputs: PrepareInputs<'a>,
    /// False, a record that has to be cooked after all (its file gone or
    /// stale) reads the banks for its cook and lets them go.
    pub banks_whole: bool,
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
                let whole = if self.banks_whole {
                    Vec::new()
                } else {
                    region_cook::read_auxiliary_banks(
                        self.inputs.directory,
                        self.inputs.stream_path,
                    )?
                };
                let banks = whole.iter().map(Vec::as_slice).collect::<Vec<_>>();
                let mut inputs = self.inputs;
                if !self.banks_whole {
                    inputs.auxiliary_tpk_bytes = &banks;
                }
                let cooked = record_cook::cook_any(&inputs, request.record, self.cooked_by)?;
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

        let index_started = Instant::now();
        let physics = if request.wants.physics {
            Some(Arc::new(
                RecordPhysics::new(
                    std::mem::take(&mut cooked.physics),
                    std::mem::take(&mut cooked.names),
                )
                .map_err(|error| format!("record {}: {error}", request.record))?,
            ))
        } else {
            None
        };
        let index_millis = index_started.elapsed().as_millis() as u64;

        Ok(LoadedRecord {
            cooked,
            physics,
            textures,
            wants: request.wants,
            source,
            read_millis,
            cook_millis,
            index_millis,
            total_millis: started.elapsed().as_millis() as u64,
            written,
            file_bytes,
            barriers,
        })
    }
}

/// One record's collision as it stays resident: its triangles, their names
/// and where they are ([`RecordIndex`]), made once on the loader's thread
/// and only read after. The world the contact code reads
/// ([`MergedPhysics`]) holds these and no copy of them.
pub struct RecordPhysics {
    pub triangles: Vec<PhysicsTri>,
    pub names: CollisionSourceNames,
    pub index: Arc<RecordIndex>,
    /// How many of its triangles are the original's collision.
    pub original: usize,
}

impl RecordPhysics {
    /// `triangles` indexed, or why the heap refused the index.
    pub fn new(
        mut triangles: Vec<PhysicsTri>,
        names: CollisionSourceNames,
    ) -> Result<Self, String> {
        if triangles.len() > RECORD_TRIANGLES {
            return Err(format!(
                "a record of {} physics triangles, {RECORD_TRIANGLES} at most",
                triangles.len()
            ));
        }
        // The barriers of the races not run are out of the list by now
        // (`record_cook::keep_barriers`); their room goes back too.
        triangles.shrink_to_fit();
        Ok(Self {
            index: Arc::new(RecordIndex::build(&triangles)?),
            original: triangles
                .iter()
                .filter(|triangle| triangle.original_collision)
                .count(),
            triangles,
            names,
        })
    }

    /// The heap its triangles and their index hold.
    pub fn bytes(&self) -> usize {
        self.triangles.capacity() * std::mem::size_of::<PhysicsTri>() + self.index.bytes()
    }
}

/// One resident record's contribution to the merged physics.
#[derive(Clone)]
pub struct PhysicsPart {
    pub record: usize,
    pub physics: Arc<RecordPhysics>,
}

/// The triangles one record may hold: the world numbers a record's from a
/// multiple of this on, so a triangle's number is its record's place and its
/// own within it. The Vita's 32-bit numbers leave 4,096 places; Bayview's
/// records run to some 20,000 triangles, two dozen of them resident.
pub const RECORD_TRIANGLES: usize = 1 << 20;

/// A triangle that is part of nothing, for a number no resident record has.
static INERT: PhysicsTri = PhysicsTri::inert();

/// The resident records' triangles by the numbers the grids give them: each
/// record's own list, at a place it keeps for as long as it is resident.
///
/// Until 2026-12-26 they were copied end to end into one array, twice, in
/// two blocks of 14 MB made at the start and as large again whenever a run
/// outgrew them (item 193).
#[derive(Default)]
pub struct ResidentTriangles {
    places: Vec<Option<Place>>,
}

struct Place {
    record: usize,
    physics: Arc<RecordPhysics>,
    /// `physics.index`, or one made after it over the ground
    /// `region_geometry::set_original_ground` chose since.
    index: Arc<RecordIndex>,
}

impl ResidentTriangles {
    /// How many triangles are resident.
    pub fn len(&self) -> usize {
        self.places()
            .map(|(_, place)| place.triangles().len())
            .sum()
    }

    /// Every resident triangle.
    pub fn iter(&self) -> impl Iterator<Item = &PhysicsTri> {
        self.places().flat_map(|(_, place)| place.triangles())
    }

    /// Every resident record's place with its first triangle's number.
    fn places(&self) -> impl Iterator<Item = (usize, &Place)> {
        self.places
            .iter()
            .enumerate()
            .filter_map(|(at, place)| Some((at * RECORD_TRIANGLES, place.as_ref()?)))
    }
}

impl Place {
    fn triangles(&self) -> &[PhysicsTri] {
        &self.physics.triangles
    }
}

impl Triangles for ResidentTriangles {
    fn get(&self, index: usize) -> Option<&PhysicsTri> {
        self.places
            .get(index / RECORD_TRIANGLES)?
            .as_ref()?
            .physics
            .triangles
            .get(index % RECORD_TRIANGLES)
    }
}

impl std::ops::Index<usize> for ResidentTriangles {
    type Output = PhysicsTri;

    /// A number whose record has left, which a contact's history can still
    /// hold for a step, is a triangle nothing touches, never a panic.
    fn index(&self, index: usize) -> &PhysicsTri {
        Triangles::get(self, index).unwrap_or(&INERT)
    }
}

/// The names of the resident records' collision sources, each record's own
/// table asked in turn.
#[derive(Default)]
pub struct ResidentNames {
    records: Vec<Arc<RecordPhysics>>,
}

impl ResidentNames {
    /// The name for `hash` as the first record that has it gives it, or
    /// `"unnamed"` ([`CollisionSourceNames::lookup`]).
    pub fn lookup(&self, hash: u32) -> &str {
        self.records
            .iter()
            .find_map(|record| record.names.find(hash))
            .unwrap_or(CollisionSourceNames::UNNAMED)
    }
}

/// The world the contact code reads: every resident record's collision.
///
/// [`MergedPhysics::update`] brings it to the resident set. It copies no
/// triangle and visits no cell: a record's triangles and their index are
/// made with it when it is loaded, and the world is the list of them, so a
/// record is under the wheels on the frame it arrives and out of the heap on
/// the frame it leaves. Until 2026-12-26 the world was one array and three
/// grids built from the records on the loader's thread, two of each in turn:
/// 90 to 110 ms a record in or out on the device, 10 to 18% of a drive (runs
/// 0434 to 0449), and 38 MB of the heap.
#[derive(Default)]
pub struct MergedPhysics {
    pub records: Vec<usize>,
    pub triangles: ResidentTriangles,
    pub names: ResidentNames,
    pub drive_surface_grid: DriveSurfaceGrid,
    pub collision_grid: CollisionGrid,
    /// The original collision's ground, where a wheel reads its surface
    /// (`car_surface`, item 66).
    pub surface_grid: SurfaceGrid,
    pub original_collision_triangles: usize,
    /// How many records were added or evicted by the last `update`.
    pub changed_records: usize,
    /// The evicted of them: with none, every number a caller keeps from
    /// before is the same triangle still.
    pub evicted_records: usize,
}

impl MergedPhysics {
    /// Brings the world to `parts`. A record that stays keeps its place, so
    /// its triangles keep their numbers; one loaded again is another
    /// `Arc`, and takes a new place's.
    ///
    /// It fails, changing nothing, only where a record's ground has to be
    /// indexed again ([`RecordIndex::is_current`]) and the heap refuses it.
    pub fn update(&mut self, parts: &[PhysicsPart]) -> Result<(), String> {
        let same = |place: &Place, part: &PhysicsPart| {
            place.record == part.record && Arc::ptr_eq(&place.physics, &part.physics)
        };
        let mut added = Vec::with_capacity(parts.len());
        for part in parts {
            if !self.triangles.places().any(|(_, place)| same(place, part)) {
                added.push(Place {
                    record: part.record,
                    index: current(&part.physics.index, &part.physics.triangles)?,
                    physics: Arc::clone(&part.physics),
                });
            }
        }
        self.evicted_records = 0;
        for held in &mut self.triangles.places {
            if held
                .as_ref()
                .is_some_and(|place| !parts.iter().any(|part| same(place, part)))
            {
                *held = None;
                self.evicted_records += 1;
            }
        }
        self.changed_records = added.len() + self.evicted_records;
        for place in added {
            match self.triangles.places.iter_mut().find(|held| held.is_none()) {
                Some(free) => *free = Some(place),
                None => self.triangles.places.push(Some(place)),
            }
        }
        self.records.clear();
        self.records.extend(parts.iter().map(|part| part.record));
        self.names.records.clear();
        self.names
            .records
            .extend(parts.iter().map(|part| Arc::clone(&part.physics)));
        self.original_collision_triangles = parts.iter().map(|part| part.physics.original).sum();
        self.list();
        Ok(())
    }

    /// The grids over the places held, in their order: a query's triangles
    /// come sorted by their numbers.
    fn list(&mut self) {
        let Self {
            triangles,
            drive_surface_grid: drive,
            collision_grid: walls,
            surface_grid: surface,
            ..
        } = self;
        for (cells, list) in [
            (&mut drive.records, List::Ground),
            (&mut walls.records, List::Walls),
            (&mut walls.original.records, List::OriginalWalls),
            (&mut surface.records, List::Surface),
        ] {
            cells.clear();
            for (base, place) in triangles.places() {
                cells.push(base, &place.index, list);
            }
        }
        drive.triangle_count = drive.records.count();
        walls.triangle_count = walls.records.count();
    }

    /// The numbers of a resident record's triangles; `None` when it is not
    /// resident (item 153: a wheel's ground is searched in one section's).
    pub fn span_of(&self, record: usize) -> Option<std::ops::Range<usize>> {
        self.triangles
            .places()
            .find(|(_, place)| place.record == record)
            .map(|(base, place)| base..base + place.triangles().len())
    }

    /// The drive grid again over the triangles held, after the ground's
    /// source changed (`region_geometry::set_original_ground`, item 132).
    pub fn rebuild_drive_grid(&mut self) -> Result<(), String> {
        for place in self.triangles.places.iter_mut().flatten() {
            place.index = current(&place.index, &place.physics.triangles)?;
        }
        self.list();
        Ok(())
    }

    /// The heap the resident collision holds.
    pub fn bytes(&self) -> usize {
        self.names.records.iter().map(|record| record.bytes()).sum()
    }
}

/// `index`, or one made over `triangles` again where the ground's source has
/// changed since: only a record loaded before the runtime chose it.
fn current(index: &Arc<RecordIndex>, triangles: &[PhysicsTri]) -> Result<Arc<RecordIndex>, String> {
    if index.is_current() {
        Ok(Arc::clone(index))
    } else {
        RecordIndex::build(triangles).map(Arc::new)
    }
}

/// The world over `parts`.
pub fn merge_physics(parts: &[PhysicsPart]) -> Result<MergedPhysics, String> {
    let mut world = MergedPhysics::default();
    world.update(parts)?;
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

    /// Two records' physics answer as one list, one name table and the grids.
    #[test]
    fn a_merge_reads_its_records_as_one_world() {
        let mut names_a = CollisionSourceNames::default();
        names_a.record(1, "ROAD", "A");
        let mut names_b = CollisionSourceNames::default();
        names_b.record(9, "WALL", "B");
        names_b.record(1, "ROAD", "DUPLICATE");
        let part = |record, triangles, names| PhysicsPart {
            record,
            physics: Arc::new(RecordPhysics::new(triangles, names).expect("indexed")),
        };
        let parts = [
            part(30, vec![triangle(1.0), triangle(2.0)], names_a),
            part(31, vec![triangle(9.0)], names_b),
        ];
        let merged = merge_physics(&parts).expect("merge");
        assert_eq!(merged.records, vec![30, 31]);
        assert_eq!(merged.triangles.len(), 3);
        assert_eq!(merged.original_collision_triangles, 1);
        assert_eq!(merged.names.lookup(1), "ROAD/A");
        assert_eq!(merged.names.lookup(9), "WALL/B");
        assert_eq!(merged.names.lookup(2), "unnamed");
        assert_eq!(merged.drive_surface_grid.triangle_count, 3);
        assert_eq!(merged.collision_grid.triangle_count, 0);
        // Each at its own number: a record's from its place on.
        assert_eq!(merged.span_of(30), Some(0..2));
        assert_eq!(
            merged.span_of(31),
            Some(RECORD_TRIANGLES..RECORD_TRIANGLES + 1)
        );
        let under = |x: f32| merged.drive_surface_grid.at([x, 0.2]).collect::<Vec<_>>();
        assert_eq!(under(9.1), vec![0, 1, RECORD_TRIANGLES]);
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
            banks_whole: true,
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
        let mut first = loader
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
        let physics = first.physics.clone().expect("physics was wanted");
        assert!(!physics.triangles.is_empty());
        assert!(first.cooked.physics.is_empty(), "moved, not copied");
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
        let again = second.physics.expect("physics was wanted");
        assert_eq!(again.triangles.len(), physics.triangles.len());
        assert!(second.cooked.retained.textured_vertices.is_empty());
        assert!(second.textures.is_empty());
        assert_eq!(second.file_bytes, first.file_bytes);
        assert_eq!(writes, 1);

        // A start that found every record cooked holds the texture banks
        // alone: its cooked load's textures are the same, and with the file
        // gone its cook reads the banks and makes the same file.
        let texture_banks = region_cook::AuxiliaryBanks::read(&fixture.directory, STREAM)
            .expect("the banks")
            .textures();
        assert!(texture_banks.len() < auxiliary.len());
        let texture_banks = texture_banks.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let mut lean = Loader {
            inputs,
            banks_whole: false,
            fingerprint,
            cache_directory: &directory,
            cooked_by: CookedBy::Pc,
            barriers_on: crate::race_barriers::On::none(),
        };
        lean.inputs.auxiliary_tpk_bytes = &texture_banks;
        let request = LoadRequest {
            record: 243,
            wants: Wants::ALL,
        };
        let read = lean
            .load(request, &mut |_, _| panic!("read, not cooked"))
            .expect("the lean load");
        assert_eq!(read.source, LoadSource::Cooked);
        let _ = fs::remove_dir_all(&directory);
        let mut cooked = lean.load(request, &mut |_, _| false).expect("the cook");
        assert_eq!(cooked.source, LoadSource::CookedNow);
        let file = |loaded: &mut LoadedRecord| {
            loaded.cooked.cook_millis = 0;
            record_cook::encode_record(&loaded.cooked, fingerprint).expect("the file")
        };
        assert!(file(&mut cooked) == file(&mut first), "the same file");
        // But for its physics, which the load took out of it.
        let solid = |physics: &RecordPhysics| {
            physics
                .triangles
                .iter()
                .map(|t| {
                    (
                        t.p.map(|point| point.map(f32::to_bits)),
                        t.collision_source,
                        t.collision_flags,
                    )
                })
                .collect::<Vec<_>>()
        };
        assert!(solid(&cooked.physics.take().expect("physics")) == solid(&physics));
        let texels = |loaded: &LoadedRecord| {
            loaded
                .textures
                .iter()
                .map(|texture| {
                    texture
                        .as_ref()
                        .map(|t| (t.width, t.height, t.rgba.clone()))
                })
                .collect::<Vec<_>>()
        };
        assert!(texels(&read) == texels(&first));
        assert!(texels(&cooked) == texels(&first));
    }
}

#[cfg(test)]
mod merge_tests {
    use super::*;
    use crate::merge_reference;
    use crate::region_geometry::{extend_over, gather_contact};

    /// A record's worth of triangles, deterministic from its number so two
    /// builds of the same record agree and two different records do not:
    /// small faces mostly, one in seventeen over the coarse cells, one in a
    /// hundred over the global list.
    fn triangles(record: usize, count: usize) -> Vec<PhysicsTri> {
        (0..count)
            .map(|i| {
                let x = ((record * 137 + i * 31) % 900) as f32 * 0.7 - 200.0;
                let y = ((record * 211 + i * 53) % 900) as f32 * 0.9 - 300.0;
                let reach = match i % 100 {
                    0 => 4_000.0,
                    n if n % 17 == 0 => 400.0,
                    _ => 3.0 + (i % 7) as f32 * 2.0,
                };
                let mut triangle = PhysicsTri::inert();
                triangle.p = [
                    [x, y, 1.0],
                    [x + reach, y + 0.5, 1.0 + (record % 3) as f32],
                    [x + 0.5, y + reach, 1.0],
                ];
                triangle.drive_surface = i % 2 == 0;
                triangle.body_collision = i % 3 == 0;
                triangle.original_collision = i % 5 < 2;
                triangle.collision_flags = i as u16;
                triangle.collision_source = (record * 100_000 + i) as u32;
                triangle
            })
            .collect()
    }

    /// One record as both merges take it.
    #[derive(Clone)]
    struct Both {
        now: PhysicsPart,
        before: merge_reference::PhysicsPart,
    }

    fn record(number: usize, count: usize) -> Both {
        let triangles = triangles(number, count);
        let mut names = CollisionSourceNames::default();
        // One name of its own and one its neighbours give another.
        names.record(number as u32 + 10, "OWN", &number.to_string());
        names.record((number / 4) as u32, "SHARED", &number.to_string());
        Both {
            before: merge_reference::PhysicsPart {
                record: number,
                triangles: Arc::new(triangles.clone()),
                names: Arc::new(names.clone()),
            },
            now: PhysicsPart {
                record: number,
                physics: Arc::new(RecordPhysics::new(triangles, names).expect("indexed")),
            },
        }
    }

    fn now(set: &[Both]) -> Vec<PhysicsPart> {
        set.iter().map(|both| both.now.clone()).collect()
    }

    /// The reference's grid lists over a box, as its queries walked them.
    fn before_over(
        world: &merge_reference::MergedPhysics,
        list: List,
        low: [f32; 2],
        high: [f32; 2],
    ) -> Vec<usize> {
        let mut out = Vec::new();
        let (cells, coarse, global) = match list {
            List::Ground => (
                &world.drive_surface_grid.cells,
                &world.drive_surface_grid.coarse_cells,
                &world.drive_surface_grid.global_triangles,
            ),
            List::Walls => (
                &world.collision_grid.cells,
                &world.collision_grid.coarse_cells,
                &world.collision_grid.global_triangles,
            ),
            List::OriginalWalls => (
                &world.collision_grid.original.cells,
                &world.collision_grid.original.coarse_cells,
                &world.collision_grid.original.global_triangles,
            ),
            List::Surface => (
                &world.surface_grid.cells,
                &world.surface_grid.coarse_cells,
                &world.surface_grid.global_triangles,
            ),
        };
        extend_over(cells, coarse, global, low, high, &mut out);
        out
    }

    fn now_over(world: &MergedPhysics, list: List, low: [f32; 2], high: [f32; 2]) -> Vec<usize> {
        let mut out = Vec::new();
        match list {
            List::Ground => world.drive_surface_grid.extend_over(low, high, &mut out),
            List::Walls => world.collision_grid.extend_walls(low, high, true, &mut out),
            List::OriginalWalls => world
                .collision_grid
                .extend_walls(low, high, false, &mut out),
            // The surface grid is only ever gathered with the walls.
            List::Surface => {
                let nothing = CollisionGrid::default();
                gather_contact(&nothing, &world.surface_grid, low, high, true, &mut out);
            }
        }
        out
    }

    /// Every query's triangles, as (record, its own number of the triangle)
    /// so the two numberings compare, over boxes all round the records: the
    /// same triangles, each as many times, in the order of `places` a record
    /// at a time when the reference was built in that order.
    /// How many triangles the queries found.
    fn assert_answers_alike(
        world: &MergedPhysics,
        before: &merge_reference::MergedPhysics,
    ) -> usize {
        let own = |span: Option<std::ops::Range<usize>>, index: usize| {
            span.filter(|span| span.contains(&index))
                .map(|span| index - span.start)
        };
        let records = &world.records;
        let of_now = |index: usize| {
            records
                .iter()
                .find_map(|&r| Some((r, own(world.span_of(r), index)?)))
                .expect("a resident triangle")
        };
        let of_before = |index: usize| {
            records
                .iter()
                .find_map(|&r| Some((r, own(before.span_of(r), index)?)))
                .expect("a triangle the reference holds")
        };
        let mut compared = 0usize;
        for k in 0..60usize {
            let centre = [
                ((k * 67) % 900) as f32 - 250.0,
                ((k * 101) % 1_100) as f32 - 350.0,
            ];
            for half in [0.0, 2.5, 40.0] {
                let low = [centre[0] - half, centre[1] - half];
                let high = [centre[0] + half, centre[1] + half];
                for list in List::ALL {
                    let mut found = now_over(world, list, low, high)
                        .into_iter()
                        .map(of_now)
                        .collect::<Vec<_>>();
                    let mut wanted = before_over(before, list, low, high)
                        .into_iter()
                        .map(of_before)
                        .collect::<Vec<_>>();
                    found.sort_unstable();
                    wanted.sort_unstable();
                    if list == List::Surface {
                        wanted.dedup();
                    }
                    assert_eq!(found, wanted, "{list:?} at {centre:?} half {half}");
                    compared += found.len();
                }
                for &(record, at) in &before_over(before, List::Walls, low, high)
                    .into_iter()
                    .map(of_before)
                    .collect::<Vec<_>>()
                {
                    let base = world.span_of(record).expect("resident").start;
                    let source = before.span_of(record).expect("resident").start;
                    let (a, b) = (&world.triangles[base + at], &before.triangles[source + at]);
                    assert_eq!(a.p, b.p);
                    assert_eq!(a.collision_source, b.collision_source);
                }
            }
            // A point's own walk, in the order the reference's took: the
            // fine cell's, the coarse cell's, then the global ones.
            let mut fine_first = world.drive_surface_grid.at(centre).collect::<Vec<_>>();
            let mut whole = now_over(world, List::Ground, centre, centre);
            fine_first.sort_unstable();
            whole.sort_unstable();
            assert_eq!(fine_first, whole);
        }
        assert_eq!(world.records, before.records);
        assert_eq!(
            world.original_collision_triangles,
            before.original_collision_triangles
        );
        assert_eq!(
            world.drive_surface_grid.triangle_count,
            before.drive_surface_grid.triangle_count
        );
        assert_eq!(
            world.collision_grid.triangle_count,
            before.collision_grid.triangle_count
        );
        assert_eq!(
            world.triangles.len(),
            before.triangles.len() - before.hole_triangles()
        );
        for hash in 0..60 {
            assert_eq!(world.names.lookup(hash), before.names.lookup(hash));
        }
        compared
    }

    /// The property the world rests on: over a long run of records coming,
    /// going, coming back and being loaded again, it answers as the merge
    /// until 2026-12-26 does over the same sets, with its two buffers taken
    /// in turn as the runtime took them.
    #[test]
    fn a_long_drive_answers_as_the_old_merge() {
        let mut world = MergedPhysics::default();
        let mut buffers = [
            merge_reference::MergedPhysics::default(),
            merge_reference::MergedPhysics::default(),
        ];
        let mut set = Vec::<Both>::new();
        let mut state = 7u32;
        let mut next = |most: usize| {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (state >> 8) as usize % most
        };
        let mut compared = 0;
        for step in 0..120 {
            for _ in 0..1 + next(3) {
                let number = next(24);
                match set.iter().position(|held| held.now.record == number) {
                    // Loaded again, with other triangles now and then.
                    Some(at) if next(5) == 0 => set[at] = record(number, 40 + next(300)),
                    Some(at) => {
                        set.remove(at);
                    }
                    None => set.push(record(number, 60 + number * 9)),
                }
            }
            world.update(&now(&set)).expect("update");
            let before = set.iter().map(|b| b.before.clone()).collect::<Vec<_>>();
            buffers[step % 2].update(&before).expect("reference");
            compared += assert_answers_alike(&world, &buffers[step % 2]);
        }
        assert!(compared > 100_000, "only {compared} compared");
    }

    /// Against the reference built in the order of the places, every list a
    /// query makes is the same one, index for index: which record's of two
    /// triangles alike a tie takes is the order of the world's records and
    /// nothing else.
    #[test]
    fn a_query_lists_triangles_in_the_order_of_the_places() {
        let set = (1..9).map(|r| record(r, 150 + r * 20)).collect::<Vec<_>>();
        let mut world = MergedPhysics::default();
        world.update(&now(&set)).expect("update");
        // Two out and one in: it takes the first place free.
        let mut set = set;
        set.remove(5);
        set.remove(2);
        world.update(&now(&set)).expect("update");
        set.push(record(20, 210));
        world.update(&now(&set)).expect("update");
        assert_eq!(world.span_of(20).unwrap().start, 2 * RECORD_TRIANGLES);
        let mut placed = set.clone();
        placed.sort_by_key(|both| world.span_of(both.now.record).unwrap().start);
        let mut before = merge_reference::MergedPhysics::default();
        before
            .update(&placed.iter().map(|b| b.before.clone()).collect::<Vec<_>>())
            .expect("reference");
        let renumber = |index: usize| {
            placed
                .iter()
                .find_map(|both| {
                    let from = before.span_of(both.now.record)?;
                    from.contains(&index)
                        .then(|| world.span_of(both.now.record).unwrap().start + index - from.start)
                })
                .unwrap()
        };
        let mut out = Vec::new();
        for k in 0..200usize {
            let low = [
                ((k * 67) % 900) as f32 - 250.0,
                ((k * 101) % 1_100) as f32 - 350.0,
            ];
            let high = [low[0] + (k % 9) as f32 * 4.0, low[1] + (k % 5) as f32 * 7.0];
            let mut walls = before_over(&before, List::Walls, low, high);
            walls.sort_unstable();
            walls.dedup();
            world.collision_grid.gather(low, high, &mut out);
            assert_eq!(out, walls.iter().map(|&i| renumber(i)).collect::<Vec<_>>());
            // A point's walk is unsorted: the cells' own order.
            let ground = before_over(&before, List::Ground, low, low);
            assert_eq!(
                world.drive_surface_grid.at(low).collect::<Vec<_>>(),
                ground.iter().map(|&i| renumber(i)).collect::<Vec<_>>()
            );
        }
    }

    /// A record that stays keeps its triangles' numbers whatever comes and
    /// goes round it, and a number whose record has left is a triangle that
    /// is part of nothing, by index too: a contact's history may still ask.
    #[test]
    fn a_number_outlives_its_record_harmlessly() {
        let (a, b, c) = (record(3, 140), record(4, 90), record(5, 210));
        let mut world = MergedPhysics::default();
        world
            .update(&now(&[a.clone(), b.clone(), c.clone()]))
            .expect("three");
        let (stays, leaves) = (world.span_of(5).unwrap(), world.span_of(4).unwrap());
        world.update(&now(&[a.clone(), c.clone()])).expect("two");
        assert_eq!(world.changed_records, 1);
        assert_eq!(world.span_of(5), Some(stays));
        assert_eq!(world.span_of(4), None);
        assert!(world.triangles.get(leaves.start).is_none());
        assert_eq!(world.triangles[leaves.start].p, PhysicsTri::inert().p);
        assert!(world.triangles.get(usize::MAX).is_none());
        // Past the end of a record that is there, too.
        assert!(world.triangles.get(world.span_of(3).unwrap().end).is_none());
        // Its room is free for the next, and nothing else moved.
        let d = record(6, 30);
        world.update(&now(&[a, c, d])).expect("three again");
        assert_eq!(world.span_of(6).unwrap().start, leaves.start);
        assert_eq!(world.changed_records, 1);
    }

    /// A record loaded again is another record: the old one out, the new
    /// one in, though the number is the same; and an update with the same
    /// set changes nothing.
    #[test]
    fn a_reloaded_record_replaces_its_triangles() {
        let first = record(9, 100);
        let mut world = MergedPhysics::default();
        world.update(&now(std::slice::from_ref(&first))).unwrap();
        world.update(&now(std::slice::from_ref(&first))).unwrap();
        assert_eq!(world.changed_records, 0);
        let again = record(9, 160);
        world.update(&now(std::slice::from_ref(&again))).unwrap();
        assert_eq!(world.changed_records, 2, "one evicted and one added");
        assert_eq!(world.evicted_records, 1);
        assert_eq!(world.triangles.len(), 160);
        assert_eq!(world.triangles.iter().count(), 160);
        world.update(&[]).unwrap();
        assert!(world.records.is_empty() && world.triangles.len() == 0);
        assert_eq!(world.original_collision_triangles, 0);
        assert_eq!(world.drive_surface_grid.at([0.0, 0.0]).count(), 0);
    }

    /// Records with no collision, one triangle or none near them, alone and
    /// among others, first and last: as the old merge answers.
    #[test]
    fn records_with_no_collision_are_no_trouble() {
        let sets: [&[(usize, usize)]; 7] = [
            &[],
            &[(3, 0)],
            &[(3, 1)],
            &[(3, 0), (4, 0)],
            &[(3, 0), (5, 200), (4, 0)],
            &[(5, 200), (4, 0), (7, 1)],
            &[(4, 0)],
        ];
        let mut world = MergedPhysics::default();
        for set in sets {
            let set = set.iter().map(|&(r, n)| record(r, n)).collect::<Vec<_>>();
            world.update(&now(&set)).expect("update");
            let mut before = merge_reference::MergedPhysics::default();
            before
                .update(&set.iter().map(|b| b.before.clone()).collect::<Vec<_>>())
                .expect("reference");
            assert_answers_alike(&world, &before);
            for both in &set {
                let number = both.now.record;
                assert_eq!(
                    world.span_of(number).map(|span| span.len()),
                    before.span_of(number).map(|span| span.len()),
                    "record {number}"
                );
            }
        }
    }

    /// The world holds the records' own triangles and no copy: an evicted
    /// record's memory goes with it.
    #[test]
    fn an_evicted_records_memory_is_free_at_once() {
        let a = record(1, 100).now;
        let held = Arc::downgrade(&a.physics);
        let mut world = MergedPhysics::default();
        world.update(std::slice::from_ref(&a)).unwrap();
        drop(a);
        assert!(held.upgrade().is_some());
        world.update(&[]).unwrap();
        assert!(held.upgrade().is_none(), "something still holds it");
    }
}
