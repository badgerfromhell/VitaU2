//! The world's cook as a library: a region's records cooked into the
//! per-record files the Vita loads, with progress and a cancel. `cookall`
//! is its command line; a setup program calls [`cook_region`].
//!
//! What it writes is exactly what `cookall` writes: one
//! `rec-NNN-<fingerprint>.vrec` per record (`record_cook::record_path`),
//! the fingerprint the region's source data's (`region_cook::
//! cooked_fingerprint`), so every region's files share one folder, the
//! `cooked/vN` level that `record_cook::COOKED_RECORD_DIRECTORY` names. A
//! file is written beside its name and renamed over it, so a cancelled or
//! failed cook never leaves a short file under a real name.
//!
//! A file differs from another cook of the same record only in its
//! header's cook time (`cook_millis`, 8 bytes after the name): every
//! section, and its CRC-32 in the section table, is the same.
//!
//! The modules this one uses are declared at the crate root of whatever
//! includes it, as `cookall` does: its `#[path]` list is the one to copy.

use crate::drivable_sections::DrivableSections;
use crate::race_barriers::RaceBarriers;
use crate::record_cook::{self, CookedBy, TextureTier};
use crate::region_cook;
use crate::route_network::{self, RouteNetwork};
use crate::scenery_groups::{self, SceneryGroups};
use crate::track_region;
use crate::track_streamer::{self, TrackStreamer};
use crate::vita_residency::VitaResidencyIndex;
use crate::vita_supplements::VitaSupplementIndex;
use crate::world_anim::{self, AnimatedCopies};
use crate::world_effects;
use crate::world_tpk;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Instant;

/// A region the port holds, by its letter (`L4RA` is A).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Region {
    /// Bayview, free roam's world.
    A,
    /// The drag strips.
    B,
    /// The drift lots.
    C,
    /// The organic drags, the second city.
    D,
    /// Street X.
    F,
    /// The test tracks.
    G,
}

/// The six regions the port holds and a full cook covers.
pub const REGIONS: [Region; 6] = [
    Region::A,
    Region::B,
    Region::C,
    Region::D,
    Region::F,
    Region::G,
];

/// Where the card keeps the game's tree; the region's paths in
/// `track_region` are under it, and the same paths are under the PC's
/// game folder.
const CARD_GAME_ROOT: &str = "ux0:data/nfsu2/";

fn game_relative(path: &'static str) -> &'static str {
    path.strip_prefix(CARD_GAME_ROOT).unwrap_or(path)
}

impl Region {
    /// `A`, `B`, ...
    pub fn letter(self) -> char {
        match self {
            Region::A => 'A',
            Region::B => 'B',
            Region::C => 'C',
            Region::D => 'D',
            Region::F => 'F',
            Region::G => 'G',
        }
    }

    /// The region's files and records as the runtime knows them.
    pub fn track(self) -> &'static track_region::Region {
        match self {
            Region::A => &track_region::BAYVIEW,
            Region::B => &track_region::DRAG_STRIPS,
            Region::C => &track_region::DRIFT_LOTS,
            Region::D => &track_region::ORGANIC_DRAGS,
            Region::F => &track_region::STREET_X,
            Region::G => &track_region::TEST_TRACKS,
        }
    }

    /// Its bundle relative to the game's root, `TRACKS/L4RA.BUN`.
    pub fn bundle(self) -> &'static str {
        game_relative(self.track().bundle)
    }

    /// Its stream relative to the game's root, `TRACKS/STREAML4RA.BUN`.
    pub fn stream(self) -> &'static str {
        game_relative(self.track().stream)
    }

    /// Its routes' folder relative to the game's root.
    pub fn routes(self) -> &'static str {
        self.track().routes
    }

    /// The region a bundle's file name is (`L4RD.BUN`), if one the port
    /// holds.
    pub fn for_bundle(path: &str) -> Option<Region> {
        let name = path
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .to_ascii_uppercase();
        REGIONS
            .into_iter()
            .find(|region| name.starts_with(region.track().name))
    }
}

/// One step of a region's cook: `done` of `total` records finished (cooked
/// or failed), `name` the record just finished. The first call, before any
/// record, has `done` 0 and no name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Progress {
    pub region: Region,
    pub done: usize,
    pub total: usize,
    pub name: String,
}

/// What a region's cook did.
#[derive(Clone, Debug, Default)]
pub struct RegionReport {
    /// The source fingerprint its files are named by.
    pub fingerprint: u64,
    /// Records written (or, on a dry run, cooked).
    pub written: usize,
    /// Their bytes.
    pub bytes: u64,
    /// Each failed record, `"<record>: <error>"`.
    pub failures: Vec<String>,
    pub seconds: f32,
    /// The lines `cookall` prints while it reads the region's inputs.
    pub notes: Vec<String>,
    /// Each record's report, by record.
    pub records: Vec<RecordReport>,
    /// The stream excerpt's bytes (0 on a dry run).
    pub excerpt_bytes: u64,
}

/// How a cook runs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Options {
    /// Records cooked at once, one thread each.
    pub jobs: usize,
    /// Every file decoded and compared with the cook it came from, its
    /// textures resolved and a second encode compared (`cookall --verify`).
    pub verify: bool,
    /// Files written; off, a dry run.
    pub write: bool,
}

impl Default for Options {
    fn default() -> Self {
        Options {
            jobs: default_jobs(),
            verify: true,
            write: true,
        }
    }
}

/// The threads a cook uses by default: one per logical core, at most
/// [`MAX_DEFAULT_JOBS`].
pub fn default_jobs() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |count| count.get())
        .clamp(1, MAX_DEFAULT_JOBS)
}

/// The default's ceiling: past it the cook gains little and each thread
/// holds a record's cook in memory.
pub const MAX_DEFAULT_JOBS: usize = 8;

/// One record's cook, for the reports.
#[derive(Clone, Debug, Default)]
pub struct RecordReport {
    pub record: usize,
    pub name: String,
    pub bytes: usize,
    pub sections: BTreeMap<u32, usize>,
    pub render_triangles: usize,
    pub primary_triangles: usize,
    pub physics_triangles: usize,
    pub batches: usize,
    pub textures: usize,
    pub shared: usize,
    pub bank: usize,
    pub local: usize,
    pub local_bytes: usize,
    pub gpu_vertex_bytes: usize,
    pub physics_bytes: usize,
    pub cook_millis: u64,
    pub verified: bool,
    /// Each prop's section, instance and model, and whether it has faces.
    pub props: Vec<(u16, u16, u32, bool)>,
    /// Each animated part's placement and node, and how many batches draw it.
    pub anim_parts: Vec<(u16, u16, usize)>,
    /// The lamp coronas the record carries.
    pub flares: usize,
    /// Of those, the light markers' by type, 10 to 14.
    pub marker_flares: [usize; 5],
    /// The street lamps the record carries.
    pub lamps: usize,
    /// The effect emitters the record carries (item 55).
    pub effects: usize,
    /// The race barriers' batches and physics triangles, by their bits
    /// (item 90).
    pub barriers: BTreeMap<u16, (usize, usize)>,
    /// The panoramas' batches and triangles, by the section the visible
    /// lists know them by (item 90).
    pub panoramas: BTreeMap<u16, (usize, usize)>,
    /// Whether the record is a panorama cooked on its own (N5).
    pub panorama: bool,
    /// What its textures take once uploaded, whatever their tier.
    pub texture_gpu_bytes: usize,
}

/// A region's inputs, read and parsed once: everything a record's cook
/// takes, and the fingerprint its files are named by.
pub struct Inputs {
    region: &'static track_region::Region,
    stream: String,
    directory: TrackStreamer,
    scenery: SceneryGroups,
    animation: AnimatedCopies,
    barriers: RaceBarriers,
    visible: Option<DrivableSections>,
    residency_index: VitaResidencyIndex,
    supplemental_index: VitaSupplementIndex,
    y0: Vec<u8>,
    auxiliary: Vec<Vec<u8>>,
    global: Vec<Vec<u8>>,
    routes: RouteNetwork,
    fingerprint: u64,
    /// The bundle's key and the stream's ranges the device's load reads
    /// (`vita_stream`'s excerpt).
    bundle_key: u64,
    excerpt: Vec<(u64, u64)>,
}

fn utf8(path: &Path) -> Result<&str, String> {
    path.to_str()
        .ok_or_else(|| format!("{} is not a UTF-8 path", path.display()))
}

impl Inputs {
    /// Reads `region`'s `bundle` and `stream`, and from `game` (the game's
    /// root) the global texture packs and the region's free-roam routes.
    /// `log` takes the lines `cookall` prints on the way.
    pub fn load(
        region: &'static track_region::Region,
        bundle: &Path,
        stream: &Path,
        game: &Path,
        log: &mut dyn FnMut(String),
    ) -> Result<Inputs, String> {
        let stream = utf8(stream)?.to_string();
        let game_root = utf8(game)?;
        let l4ra = fs::read(bundle).map_err(|error| format!("{}: {error}", bundle.display()))?;
        let directory = track_streamer::parse_track_streamer(&l4ra)?;
        // The scenery groups place each record's breakable props, which
        // cook on their own; everything else stands.
        let scenery = SceneryGroups::parse(&l4ra)?;
        // The animated parts' static copies, so the cook draws them as the
        // device's does (`world_anim`, item 31). A bank that does not read
        // cooks the region with no scene, as the device's start leaves it;
        // an anim whose node does not decode is counted and left out, the
        // rest kept (Region B's trams read since group 55).
        let scene = world_anim::Scene::parse(&l4ra).unwrap_or_else(|error| {
            log(format!("world animation unreadable: {error}"));
            world_anim::Scene::default()
        });
        let animation = AnimatedCopies::from_scene(&scene);
        log(format!(
            "world animation: {} placements, {} running, {} part copies, unread {}{}",
            scene.placements.len(),
            scene.placements.iter().filter(|p| p.runs()).count(),
            animation.entries.len(),
            scene.unread,
            scene
                .first_unread
                .as_ref()
                .map(|first| format!(" (first {first})"))
                .unwrap_or_default()
        ));
        log(format!(
            "scenery groups: {} smokeable instances",
            scenery.instances(scenery_groups::SMOKEABLE).len()
        ));
        // The races' barriers its runs switch on, cooked apart (item 90),
        // as the device's cook does: every track raced in the region.
        let barriers = RaceBarriers::build(&l4ra, Some(&scenery))?;
        log(format!(
            "race barriers: {} tracks, {} groups, {} sets",
            barriers.tracks.len(),
            barriers.groups.len(),
            barriers.sets()
        ));
        // The visible sections, which decide what supplement sections and
        // panoramas a record keeps (item 90), as the device's cook does.
        let visible = DrivableSections::parse(&l4ra);
        log(format!(
            "visible sections: {}",
            visible
                .as_ref()
                .map_or("none".to_string(), |visible| format!(
                    "offset {} drivable {} lists {}",
                    visible.offset,
                    visible.drivable.len(),
                    visible.visible.len()
                ))
        ));
        let bundle_key = crate::vita_stream::bundle_key(&l4ra);
        drop(l4ra);
        // Everything the device's load reads of the stream besides the
        // cooked records, noted for the excerpt that stands in for it: the
        // two indices (`build` reads what the device's `build_past` does
        // and the primaries' chunks besides), Y0, the auxiliary banks, the
        // records the texture animations read beside Y0, the dyno's roller on
        // the test tracks and the ends of the records the scenery's wooshes
        // are read from while driving.
        let (read, excerpt) = crate::vita_stream::note_reads(&stream, || {
            let residency_index =
                VitaResidencyIndex::build_range(&directory, &stream, region.primary.clone())?;
            let supplemental_index = VitaSupplementIndex::build(&directory, &stream)?;
            let y0 = region_cook::read_y0(&directory, &stream)?;
            let auxiliary = region_cook::read_auxiliary_banks(&directory, &stream)?;
            for name in crate::texture_anim::records_beside_y0(region.name) {
                if let Some(record) = directory.find_name(name) {
                    crate::vita_stream::read_stream_record(&stream, record)?;
                }
            }
            if region.name == "L4RG" {
                crate::dyno_rollers::read(&stream)?;
            }
            // The scenery's wooshes, each section's list as the car comes
            // into it (`scenery_woosh::Loader`).
            for row in crate::scenery_woosh::rows(&directory) {
                crate::scenery_woosh::read(&stream, row)?;
            }
            Ok::<_, String>((residency_index, supplemental_index, y0, auxiliary))
        });
        let (residency_index, supplemental_index, y0, auxiliary) = read?;
        log(format!(
            "stream excerpt: {} ranges, {} KiB",
            excerpt.len(),
            excerpt.iter().map(|range| range.1).sum::<u64>() / 1024
        ));
        let (global, notes) = region_cook::load_global_texture_packs(game_root);
        for note in &notes {
            log(format!("global: {note}"));
        }
        let fingerprint = {
            let auxiliary = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
            let global = global.iter().map(Vec::as_slice).collect::<Vec<_>>();
            region_cook::cooked_fingerprint(&directory, &y0, &auxiliary, &global)
        };
        log(format!(
            "fingerprint {:016X}  Y0 {} KiB  banks {}  global blocks {}",
            fingerprint,
            y0.len() / 1024,
            auxiliary.len(),
            global.len()
        ));
        // The free-roam routes decide which terrain caps stay open, so a
        // record cooked here matches one cooked on the device, which reads
        // the same file.
        let routes_path = game.join(region.routes).join("RoutesFreeRoam.bin");
        let routes = route_network::parse_route_network(
            &fs::read(&routes_path)
                .map_err(|error| format!("{}: {error}", routes_path.display()))?,
        )
        .map_err(|error| format!("{}: {error}", routes_path.display()))?;
        Ok(Inputs {
            region,
            stream,
            directory,
            scenery,
            animation,
            barriers,
            visible,
            residency_index,
            supplemental_index,
            y0,
            auxiliary,
            global,
            routes,
            fingerprint,
            bundle_key,
            excerpt,
        })
    }

    /// Writes the region's stream excerpt (`STREAML4RA.vsx`) into `out`,
    /// beside its records; its bytes of stream.
    pub fn write_excerpt(&self, out: &Path) -> Result<u64, String> {
        let path = out.join(crate::vita_stream::excerpt_name(&self.stream));
        crate::vita_stream::write_excerpt(&self.stream, &self.excerpt, self.bundle_key, &path)
    }

    pub fn region(&self) -> &'static track_region::Region {
        self.region
    }

    /// The source fingerprint the region's files are named by.
    pub fn fingerprint(&self) -> u64 {
        self.fingerprint
    }

    /// The region's visible sections, if its bundle has them.
    pub fn visible(&self) -> Option<&DrivableSections> {
        self.visible.as_ref()
    }

    /// A record's directory name, `A21`.
    pub fn record_name(&self, record: usize) -> String {
        self.directory
            .record(record)
            .map(|entry| entry.name.clone())
            .unwrap_or_default()
    }

    /// The records a cook takes: the region's world sections (or `records`,
    /// first to last), then the held records, the panoramas and far rows
    /// some visible list names (item 90, N5), which the device holds and
    /// draws. `only` keeps the records by those names (`PANORAMAS` or
    /// `HELD` every held record); `records` keeps no held record. `log`
    /// takes a line for each held record no visible list names.
    pub fn targets(
        &self,
        records: Option<(usize, usize)>,
        only: &[String],
        log: &mut dyn FnMut(String),
    ) -> Vec<usize> {
        let (first, last) =
            records.unwrap_or((*self.region.primary.start(), *self.region.primary.end()));
        let mut targets = Vec::new();
        for record in first..=last {
            let Some(entry) = self.directory.record(record) else {
                continue;
            };
            if self.residency_index.section(record).is_none() {
                continue;
            }
            if !only.is_empty() && !only.contains(&entry.name.to_uppercase()) {
                continue;
            }
            targets.push(record);
        }
        let listed = self.visible.as_ref().map(|visible| {
            visible
                .visible
                .iter()
                .flat_map(|(_, seen)| seen.iter().copied())
                .collect::<BTreeSet<u16>>()
        });
        for held in self.supplemental_index.held(self.visible.as_ref()) {
            let named = listed.as_ref().map_or(true, |listed| {
                held.scenes.iter().any(|scene| listed.contains(scene))
            });
            let wanted = only.is_empty()
                || only.contains(&held.name.to_uppercase())
                || only
                    .iter()
                    .any(|name| name == "PANORAMAS" || name == "HELD");
            if named && wanted && records.is_none() {
                targets.push(held.record_index);
            } else if !named {
                log(format!(
                    "held record {} ({}) scenes {:?}: no visible list names it, not cooked",
                    held.name, held.record_index, held.scenes
                ));
            }
        }
        targets
    }

    /// Runs `run` with what a record's cook takes, borrowed from here.
    fn with_prepare<T>(&self, run: impl FnOnce(&region_cook::PrepareInputs<'_>) -> T) -> T {
        let auxiliary = self.auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let global = self.global.iter().map(Vec::as_slice).collect::<Vec<_>>();
        run(&region_cook::PrepareInputs {
            directory: &self.directory,
            residency_index: &self.residency_index,
            supplemental_index: &self.supplemental_index,
            stream_path: &self.stream,
            y0_bytes: &self.y0,
            auxiliary_tpk_bytes: &auxiliary,
            global_tpk_bytes: &global,
            routes: Some(&self.routes),
            scenery: Some(&self.scenery),
            animation: Some(&self.animation),
            barriers: Some(&self.barriers),
            visible: self.visible.as_ref(),
        })
    }

    /// Cooks `targets` in memory, `jobs` at once, and gives back each
    /// record's file as it would be written; nothing is. For the probes and
    /// the sweeps that ask what a cook would hold before it is made.
    pub fn cook_in_memory(&self, targets: &[usize], jobs: usize) -> Result<Memory, String> {
        let next = AtomicUsize::new(0);
        let cooked = self.with_prepare(|prepare| {
            std::thread::scope(|scope| {
                let workers = (0..jobs.max(1))
                    .map(|_| {
                        let next = &next;
                        scope.spawn(move || {
                            let mut out = Vec::new();
                            while let Some(&record) =
                                targets.get(next.fetch_add(1, Ordering::SeqCst))
                            {
                                let file = record_cook::cook_any(prepare, record, CookedBy::Pc)
                                    .and_then(|cooked| {
                                        record_cook::encode_record(&cooked, self.fingerprint)
                                    })
                                    .map_err(|error| format!("{record}: {error}"))?;
                                out.push((record, file));
                            }
                            Ok::<_, String>(out)
                        })
                    })
                    .collect::<Vec<_>>();
                workers
                    .into_iter()
                    .map(|worker| worker.join().map_err(|_| "a cook panicked".to_string())?)
                    .collect::<Result<Vec<_>, String>>()
            })
        })?;
        Ok(Memory {
            fingerprint: self.fingerprint,
            files: cooked.into_iter().flatten().collect(),
        })
    }
}

/// A cook held in memory ([`Inputs::cook_in_memory`]).
pub struct Memory {
    /// What its files' names would carry.
    pub fingerprint: u64,
    /// Each record's file.
    pub files: BTreeMap<usize, Vec<u8>>,
}

/// A region's cooked records for a probe or a sweep: a folder's, or this
/// tree's own cooked in memory, so a change to the cook is measured before
/// any cook is made of it.
pub enum CookedFiles {
    Folder { directory: String, fingerprint: u64 },
    Memory(Memory),
}

impl CookedFiles {
    /// A probe's `<cooked-dir>` argument that cooks in memory instead.
    pub const MEMORY: &'static str = "memory";

    /// `directory`'s files under `fingerprint` (hexadecimal), or with
    /// [`Self::MEMORY`] the region whose `bundle` is given, in the game's
    /// tree that bundle stands in; `fingerprint` is then not read.
    pub fn open(directory: &str, fingerprint: &str, bundle: &str) -> Result<Self, String> {
        if directory != Self::MEMORY {
            return Ok(Self::Folder {
                directory: directory.to_string(),
                fingerprint: u64::from_str_radix(fingerprint, 16)
                    .map_err(|error| format!("{fingerprint}: {error}"))?,
            });
        }
        let region = Region::for_bundle(bundle).ok_or_else(|| format!("{bundle}: no region"))?;
        let whole = fs::canonicalize(bundle).map_err(|error| format!("{bundle}: {error}"))?;
        let game = whole
            .parent()
            .and_then(Path::parent)
            .ok_or_else(|| format!("{bundle}: not in a game's TRACKS"))?;
        let jobs = std::thread::available_parallelism().map_or(4, |jobs| jobs.get());
        cook_region_in_memory(game, region, jobs).map(Self::Memory)
    }

    pub fn fingerprint(&self) -> u64 {
        match self {
            Self::Folder { fingerprint, .. } => *fingerprint,
            Self::Memory(memory) => memory.fingerprint,
        }
    }

    /// `record`'s file, if it was cooked.
    pub fn record(&self, record: usize) -> Option<std::borrow::Cow<'_, [u8]>> {
        match self {
            Self::Folder {
                directory,
                fingerprint,
            } => fs::read(record_cook::record_path(directory, record, *fingerprint))
                .ok()
                .map(std::borrow::Cow::Owned),
            Self::Memory(memory) => memory
                .files
                .get(&record)
                .map(|file| std::borrow::Cow::Borrowed(file.as_slice())),
        }
    }
}

/// The file a record is cooked under, without its folder:
/// `rec-NNN-<fingerprint>.vrec` (`record_cook::record_path`).
pub fn file_name(record: usize, fingerprint: u64) -> String {
    let path = record_cook::record_path("", record, fingerprint);
    path.trim_start_matches('/').to_string()
}

/// What a texture takes once uploaded: the block formats as they are, a
/// paletted one as its indices and its palette, mipmaps not counted.
pub fn uploaded_bytes(format: world_tpk::WorldTexFormat, width: u16, height: u16) -> usize {
    let texels = usize::from(width) * usize::from(height);
    match format {
        world_tpk::WorldTexFormat::Dxt1 => texels / 2,
        world_tpk::WorldTexFormat::Dxt3 | world_tpk::WorldTexFormat::Dxt5 => texels,
        world_tpk::WorldTexFormat::P8 => texels + 1024,
        world_tpk::WorldTexFormat::Unknown(_) => texels * 4,
    }
}

/// Cooks `targets` from `inputs`, `options.jobs` at once, into `out` (when
/// `options.write`). `each` is called on the calling thread as each record
/// finishes, with its index in `targets` and its report or error. `cancel`
/// is checked before each record is started: once it is set no record
/// starts, the ones running finish, and the third value is true. Returns
/// the reports by record and the failures, `"<record>: <error>"`.
pub fn cook_records(
    inputs: &Inputs,
    targets: &[usize],
    options: &Options,
    out: &Path,
    cancel: &AtomicBool,
    each: &mut dyn FnMut(usize, &Result<RecordReport, String>),
) -> (Vec<RecordReport>, Vec<String>, bool) {
    let next = AtomicUsize::new(0);
    let mut reports = Vec::new();
    let mut failures = Vec::new();
    let mut finished = 0usize;
    inputs.with_prepare(|prepare| {
        std::thread::scope(|scope| {
            let (sender, receiver) = mpsc::channel::<(usize, Result<RecordReport, String>)>();
            for _ in 0..options.jobs.max(1) {
                let sender = sender.clone();
                let (prepare, next) = (prepare, &next);
                scope.spawn(move || loop {
                    if cancel.load(Ordering::SeqCst) {
                        break;
                    }
                    let index = next.fetch_add(1, Ordering::SeqCst);
                    let Some(&record) = targets.get(index) else {
                        break;
                    };
                    let result = cook_one(prepare, record, inputs.fingerprint, options, out);
                    if sender.send((index, result)).is_err() {
                        break;
                    }
                });
            }
            drop(sender);
            for (index, result) in receiver {
                finished += 1;
                each(index, &result);
                match result {
                    Ok(report) => reports.push(report),
                    Err(error) => failures.push(format!("{}: {error}", targets[index])),
                }
            }
        });
    });
    reports.sort_by_key(|report: &RecordReport| report.record);
    (reports, failures, finished < targets.len())
}

fn cook_one(
    inputs: &region_cook::PrepareInputs<'_>,
    record: usize,
    fingerprint: u64,
    options: &Options,
    out: &Path,
) -> Result<RecordReport, String> {
    let cooked = record_cook::cook_any(inputs, record, CookedBy::Pc)?;
    let bytes = record_cook::encode_record(&cooked, fingerprint)?;
    let header = record_cook::decode_header(&bytes, fingerprint)?;
    let mut report = RecordReport {
        record,
        name: cooked.name.clone(),
        bytes: bytes.len(),
        render_triangles: cooked.render_triangle_count,
        primary_triangles: cooked.primary_triangles,
        physics_triangles: cooked.physics.len(),
        batches: cooked.retained.batches.len(),
        textures: cooked.texture_refs.len(),
        local_bytes: cooked.local_texture_bytes(),
        gpu_vertex_bytes: cooked.gpu_vertex_bytes(),
        physics_bytes: cooked.physics_bytes(),
        cook_millis: cooked.cook_millis,
        props: cooked
            .props
            .iter()
            .map(|prop| {
                (
                    prop.section,
                    prop.instance,
                    prop.model_key,
                    prop.has_extent(),
                )
            })
            .collect(),
        anim_parts: cooked
            .anim_parts
            .iter()
            .enumerate()
            .map(|(index, part)| {
                let batches = cooked
                    .retained
                    .batches
                    .iter()
                    .filter(|batch| batch.anim_part == Some(index as u16))
                    .count();
                (part.placement, part.node, batches)
            })
            .collect(),
        flares: cooked.flares.len(),
        marker_flares: std::array::from_fn(|index| {
            cooked
                .flares
                .iter()
                .filter(|flare| i32::from(flare.kind) == 10 + index as i32)
                .count()
        }),
        lamps: cooked.lamps.len(),
        effects: cooked.effects.len() / world_effects::PLACEMENT_BYTES,
        panorama: inputs.supplemental_index.is_held(record, inputs.visible),
        texture_gpu_bytes: cooked
            .texture_refs
            .iter()
            .map(|reference| uploaded_bytes(reference.format, reference.width, reference.height))
            .sum(),
        ..Default::default()
    };
    for batch in cooked
        .retained
        .batches
        .iter()
        .filter(|batch| batch.barrier != 0)
    {
        report.barriers.entry(batch.barrier).or_default().0 += 1;
    }
    for triangle in cooked
        .physics
        .iter()
        .filter(|triangle| triangle.barrier != 0)
    {
        report.barriers.entry(triangle.barrier).or_default().1 += 1;
    }
    for batch in cooked
        .retained
        .batches
        .iter()
        .filter(|batch| batch.section != 0)
    {
        let entry = report.panoramas.entry(batch.section).or_default();
        *entry = (entry.0 + 1, entry.1 + batch.triangle_count);
    }
    for entry in &header.sections {
        report.sections.insert(entry.id, entry.bytes);
    }
    for reference in &cooked.texture_refs {
        match reference.tier {
            TextureTier::Shared => report.shared += 1,
            TextureTier::Bank => report.bank += 1,
            TextureTier::Local => report.local += 1,
        }
    }
    if options.verify {
        let decoded = record_cook::decode_record(&bytes, fingerprint)?;
        if decoded.render_triangle_count != cooked.render_triangle_count
            || decoded.physics.len() != cooked.physics.len()
            || decoded.retained.batches.len() != cooked.retained.batches.len()
            || decoded.retained.textured_vertices.len() != cooked.retained.textured_vertices.len()
            || decoded.retained.colored_vertices.len() != cooked.retained.colored_vertices.len()
            || decoded.texture_refs != cooked.texture_refs
            || decoded.local_textures.len() != cooked.local_textures.len()
            || decoded.props != cooked.props
            || decoded.anim_parts != cooked.anim_parts
            || decoded.flares != cooked.flares
            || decoded.lamps != cooked.lamps
            || decoded.effects != cooked.effects
            || decoded
                .retained
                .batches
                .iter()
                .map(|batch| batch.anim_part)
                .ne(cooked.retained.batches.iter().map(|batch| batch.anim_part))
            || decoded
                .retained
                .batches
                .iter()
                .map(|batch| batch.prop)
                .ne(cooked.retained.batches.iter().map(|batch| batch.prop))
            || decoded
                .retained
                .batches
                .iter()
                .map(|batch| batch.cube_hidden)
                .ne(cooked
                    .retained
                    .batches
                    .iter()
                    .map(|batch| batch.cube_hidden))
        {
            return Err(format!(
                "record {record} does not decode to what was cooked"
            ));
        }
        let textures = record_cook::resolve_textures(
            &decoded,
            inputs.y0_bytes,
            inputs.auxiliary_tpk_bytes,
            inputs.global_tpk_bytes,
        )?;
        if textures.len() != decoded.texture_refs.len() || textures.iter().any(Option::is_none) {
            return Err(format!("record {record} textures do not all resolve"));
        }
        // A second encode of the same cook is byte-identical, which is what
        // lets the device trust a PC-cooked file as its own.
        if record_cook::encode_record(&cooked, fingerprint)? != bytes {
            return Err(format!("record {record} does not encode deterministically"));
        }
        report.verified = true;
    }
    if options.write {
        let path = out.join(file_name(record, fingerprint));
        let mut temporary = path.clone().into_os_string();
        temporary.push(".tmp");
        let temporary = std::path::PathBuf::from(temporary);
        fs::write(&temporary, &bytes)
            .map_err(|error| format!("write {} failed: {error}", temporary.display()))?;
        fs::rename(&temporary, &path)
            .map_err(|error| format!("rename to {} failed: {error}", path.display()))?;
    }
    Ok(report)
}

/// Cooks `region` out of the game at `game` into `out` (the `cooked/vN`
/// folder, made if missing), every record verified, with the default
/// [`Options`]. `progress` is called on the calling thread, once before the
/// first record and once as each finishes. Setting `cancel` stops the cook
/// between records with `Err("cancelled")`; the files already written are
/// whole and stay. A record that fails is in the report's `failures`, not
/// an `Err`.
pub fn cook_region(
    game: &Path,
    region: Region,
    out: &Path,
    progress: &dyn Fn(Progress),
    cancel: &AtomicBool,
) -> Result<RegionReport, String> {
    cook_region_with(game, region, out, &Options::default(), progress, cancel)
}

/// [`cook_region`] with its [`Options`].
pub fn cook_region_with(
    game: &Path,
    region: Region,
    out: &Path,
    options: &Options,
    progress: &dyn Fn(Progress),
    cancel: &AtomicBool,
) -> Result<RegionReport, String> {
    let started = Instant::now();
    let mut notes = Vec::new();
    let inputs = Inputs::load(
        region.track(),
        &game.join(region.bundle()),
        &game.join(region.stream()),
        game,
        &mut |line| notes.push(line),
    )?;
    let targets = inputs.targets(None, &[], &mut |line| notes.push(line));
    if targets.is_empty() {
        return Err(format!("region {}: no records selected", region.letter()));
    }
    if cancel.load(Ordering::SeqCst) {
        return Err("cancelled".to_string());
    }
    if options.write {
        fs::create_dir_all(out).map_err(|error| format!("{}: {error}", out.display()))?;
    }
    let total = targets.len();
    progress(Progress {
        region,
        done: 0,
        total,
        name: String::new(),
    });
    let mut done = 0usize;
    let (records, failures, cancelled) = cook_records(
        &inputs,
        &targets,
        options,
        out,
        cancel,
        &mut |index, result| {
            done += 1;
            progress(Progress {
                region,
                done,
                total,
                name: match result {
                    Ok(report) => report.name.clone(),
                    Err(_) => inputs.record_name(targets[index]),
                },
            });
        },
    );
    if cancelled {
        return Err("cancelled".to_string());
    }
    let excerpt_bytes = if options.write {
        inputs.write_excerpt(out)?
    } else {
        0
    };
    Ok(RegionReport {
        fingerprint: inputs.fingerprint(),
        written: records.len(),
        bytes: records.iter().map(|report| report.bytes as u64).sum(),
        failures,
        seconds: started.elapsed().as_secs_f32(),
        notes,
        records,
        excerpt_bytes,
    })
}

/// A whole region cooked in memory, held records too
/// ([`Inputs::cook_in_memory`]); nothing is written.
pub fn cook_region_in_memory(game: &Path, region: Region, jobs: usize) -> Result<Memory, String> {
    let inputs = Inputs::load(
        region.track(),
        &game.join(region.bundle()),
        &game.join(region.stream()),
        game,
        &mut |_| {},
    )?;
    let targets = inputs.targets(None, &[], &mut |_| {});
    inputs.cook_in_memory(&targets, jobs)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The six regions are the runtime's held regions, their files the
    /// card's paths under the game's root.
    #[test]
    fn the_regions_are_the_held_regions() {
        assert_eq!(REGIONS.len(), track_region::HELD.len());
        for held in track_region::HELD {
            let region = REGIONS
                .into_iter()
                .find(|region| region.track() == held)
                .expect("a held region");
            assert_eq!(held.name, format!("L4R{}", region.letter()));
            assert_eq!(region.bundle(), format!("TRACKS/{}.BUN", held.name));
            assert_eq!(region.stream(), format!("TRACKS/STREAM{}.BUN", held.name));
            assert_eq!(
                Region::for_bundle(&format!("x/{}", region.bundle())),
                Some(region)
            );
        }
        assert_eq!(Region::for_bundle("L4RH.BUN"), None);
        assert_eq!(
            file_name(38, 0xA694_C87A_A879_7D38),
            "rec-038-A694C87AA8797D38.vrec"
        );
    }

    /// The game's tree: `NFSU2_DATA`, else `../nfsu2` beside the package.
    fn game() -> std::path::PathBuf {
        std::path::PathBuf::from(
            std::env::var("NFSU2_DATA").unwrap_or_else(|_| "../nfsu2".to_string()),
        )
    }

    /// What a start with every record cooked holds of the auxiliary banks
    /// (`region_cook::AuxiliaryBanks`), in every region: the fingerprint is
    /// the whole banks', the banks left out hold no texture pack, those kept
    /// are the whole ones in their order, and the records whose files it
    /// asks for are the cook's.
    #[test]
    fn a_cooked_start_needs_the_texture_banks_alone() {
        let game = game();
        for region in REGIONS {
            let stream = game.join(region.stream());
            if !stream.exists() {
                continue;
            }
            let inputs = Inputs::load(
                region.track(),
                &game.join(region.bundle()),
                &stream,
                &game,
                &mut |_| {},
            )
            .expect("the region's inputs");
            let banks = region_cook::AuxiliaryBanks::read(&inputs.directory, &inputs.stream)
                .expect("the banks");
            let global = inputs.global.iter().map(Vec::as_slice).collect::<Vec<_>>();
            assert_eq!(
                region_cook::cooked_fingerprint_marked(
                    &inputs.directory,
                    &inputs.y0,
                    &banks.marks(),
                    &global
                ),
                inputs.fingerprint,
                "{region:?}"
            );
            let packs = inputs
                .auxiliary
                .iter()
                .filter(|bank| world_tpk::parse_world_tpk(bank).is_ok())
                .collect::<Vec<_>>();
            let kept = banks.textures();
            let kept_packs = kept
                .iter()
                .filter(|bank| world_tpk::parse_world_tpk(bank).is_ok())
                .collect::<Vec<_>>();
            assert_eq!(kept_packs, packs, "{region:?}");
            let mut targets = inputs.targets(None, &[], &mut |_| {});
            let mut loaded = region_cook::records_loaded(
                inputs.region.primary.clone(),
                &inputs.residency_index,
                &inputs.supplemental_index,
                inputs.visible.as_ref(),
            );
            targets.sort();
            loaded.sort();
            assert_eq!(loaded, targets, "{region:?}");
            println!(
                "{region:?}: {} KiB of banks, {} KiB of them held, {} records",
                inputs.auxiliary.iter().map(Vec::len).sum::<usize>() / 1024,
                kept.iter().map(Vec::len).sum::<usize>() / 1024,
                loaded.len()
            );
        }
    }

    /// Region G through [`cook_region`], when the data is there: a progress
    /// call before the first record and one as each finishes, every record
    /// written under its fingerprint's name, the report's bytes the files';
    /// then a cancel at the first call writes nothing, and one part way
    /// stops the cook between records.
    #[test]
    fn region_g_cooks_with_progress_and_a_cancel() {
        let game = game();
        if !game.join(Region::G.bundle()).exists() {
            return;
        }
        let scratch = std::env::temp_dir().join(format!("cook-driver-{}", std::process::id()));
        let out = scratch.join("whole");
        let calls = std::cell::RefCell::new(Vec::new());
        let never = AtomicBool::new(false);
        let report = cook_region(
            &game,
            Region::G,
            &out,
            &|step| calls.borrow_mut().push(step),
            &never,
        )
        .expect("Region G cooks");
        let calls = calls.into_inner();
        assert!(report.failures.is_empty(), "{:?}", report.failures);
        assert_eq!(report.written, 28);
        assert_eq!(calls.len(), report.written + 1);
        assert_eq!((calls[0].done, calls[0].name.as_str()), (0, ""));
        assert!(calls
            .iter()
            .enumerate()
            .all(|(at, step)| step.done == at && step.total == 28 && step.region == Region::G));
        let mut names: Vec<String> = fs::read_dir(&out)
            .unwrap()
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        // The stream's excerpt beside the records (`vita_stream`).
        let excerpt = names.iter().position(|name| name == "STREAML4RG.vsx");
        names.remove(excerpt.expect("the excerpt"));
        let mut wanted: Vec<String> = report
            .records
            .iter()
            .map(|record| file_name(record.record, report.fingerprint))
            .collect();
        wanted.sort();
        assert_eq!(names, wanted);
        let bytes: u64 = names
            .iter()
            .map(|name| fs::metadata(out.join(name)).unwrap().len())
            .sum();
        assert_eq!(bytes, report.bytes);

        let cancel = AtomicBool::new(false);
        let at_once = scratch.join("at-once");
        let result = cook_region(
            &game,
            Region::G,
            &at_once,
            &|_| cancel.store(true, Ordering::SeqCst),
            &cancel,
        );
        assert_eq!(result.unwrap_err(), "cancelled");
        assert_eq!(fs::read_dir(&at_once).unwrap().count(), 0);

        let cancel = AtomicBool::new(false);
        let part = scratch.join("part");
        let options = Options {
            jobs: 2,
            ..Options::default()
        };
        let result = cook_region_with(
            &game,
            Region::G,
            &part,
            &options,
            &|step| {
                if step.done == 5 {
                    cancel.store(true, Ordering::SeqCst)
                }
            },
            &cancel,
        );
        assert_eq!(result.unwrap_err(), "cancelled");
        let written = fs::read_dir(&part).unwrap().count();
        assert!((5..=7).contains(&written), "{written} files");
        let _ = fs::remove_dir_all(&scratch);
    }
}
