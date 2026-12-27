//! Replays a hardware run log's physics residency through the world the
//! contact code reads, beside the merge it replaced, and asks both what the
//! car asks.
//!
//! The question: does `MergedPhysics`, fed the physics loads and evictions a
//! real run made in the order it made them, ever answer a ground or a wall
//! query otherwise than the merge until 2026-12-26 (`merge_reference`) over
//! the same records, wherever the car was and all round it? And what does
//! each cost, in time and in heap?
//!
//! After every change of the set, at the run's own samples and at points
//! over the resident records, each of the four grids' lists, the ground
//! under a point (`original_ground::choose`, as the wheels ask it), the
//! surface under a wheel (`SurfaceGrid::flags_at`), the walls round a car
//! (`CollisionGrid::gather` and `gather_original`) and the contact's box
//! (`gather_contact`) are compared triangle by triangle, by record and the
//! triangle's number in it. The old merge's order of the records, which a
//! tie between two triangles falls to, was its two buffers' history; so the
//! lists are held to the reference built whole in the order of the world's
//! places, order and all, and the answers of the two buffers the old runtime
//! would have been reading are compared besides, a tie counted apart. A
//! wheel searches one section's record alone (item 153), where no order of
//! the records comes in: there the old runtime's own answer is asked for,
//! record by record, and must be the same.
//!
//! The run log does not name the records in a merge job, only how many, so
//! each job is taken as the resident set at the first moment after the
//! previous result that holds that many records.
//!
//! `--records` reads every cooked record of a directory instead and holds
//! its index (`RecordIndex`) against the four grids filled a triangle at a
//! time: every cell's list the same, and nothing besides.
//!
//! Usage:
//!   mergereplay <runlog.csv> <cooked-dir> [--points N] [--fingerprint HEX]
//!   mergereplay --records <cooked-dir>
//!
//! The fingerprint is read from the run log's `cooked_cache` line, so the
//! directory must hold the same cook the device used.

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../collision_source.rs"]
mod collision_source;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../merge_reference.rs"]
mod merge_reference;
#[path = "../original_barriers.rs"]
mod original_barriers;
#[path = "../original_ground.rs"]
mod original_ground;
#[path = "../race_barriers.rs"]
mod race_barriers;
#[path = "../record_cook.rs"]
mod record_cook;
#[path = "../record_residency.rs"]
mod record_residency;
#[path = "../region_cook.rs"]
mod region_cook;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[path = "../route_network.rs"]
mod route_network;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../stream_errors.rs"]
#[allow(dead_code)]
mod stream_errors;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../vita_supplements.rs"]
mod vita_supplements;
#[path = "../world.rs"]
mod world;
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_collision.rs"]
mod world_collision;
#[path = "../world_effects.rs"]
mod world_effects;
#[path = "../world_flares.rs"]
mod world_flares;
#[path = "../world_lights.rs"]
mod world_lights;
#[path = "../world_region.rs"]
mod world_region;
#[path = "../world_scene.rs"]
mod world_scene;
#[path = "../world_semantics.rs"]
mod world_semantics;
#[path = "../world_texture_decode.rs"]
mod world_texture_decode;
#[path = "../world_topology.rs"]
mod world_topology;
#[path = "../world_tpk.rs"]
mod world_tpk;

use merge_reference::STAGES;
use record_cook::Wants;
use record_residency::{MergedPhysics, PhysicsPart, RecordPhysics};
use region_geometry::{List, PhysicsTri, Triangles};
use std::alloc::{GlobalAlloc, Layout, System};
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

/// The heap as the probe's merges use it: calls, bytes asked for and the
/// largest single request since the last reset.
struct Counting;

static CALLS: AtomicU64 = AtomicU64::new(0);
static ASKED: AtomicU64 = AtomicU64::new(0);
static LARGEST: AtomicU64 = AtomicU64::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size());
        System.alloc(layout)
    }
    unsafe fn dealloc(&self, at: *mut u8, layout: Layout) {
        System.dealloc(at, layout)
    }
    unsafe fn realloc(&self, at: *mut u8, layout: Layout, size: usize) -> *mut u8 {
        note(size);
        System.realloc(at, layout, size)
    }
}

fn note(size: usize) {
    CALLS.fetch_add(1, Ordering::Relaxed);
    ASKED.fetch_add(size as u64, Ordering::Relaxed);
    LARGEST.fetch_max(size as u64, Ordering::Relaxed);
}

#[global_allocator]
static HEAP: Counting = Counting;

/// What one side's work cost over the run, a piece at a time.
#[derive(Default)]
struct Cost {
    micros: Vec<u64>,
    calls: Vec<u64>,
    asked: Vec<u64>,
    largest: Vec<u64>,
}

impl Cost {
    fn run<T>(&mut self, work: impl FnOnce() -> T) -> T {
        CALLS.store(0, Ordering::Relaxed);
        ASKED.store(0, Ordering::Relaxed);
        LARGEST.store(0, Ordering::Relaxed);
        let started = Instant::now();
        let out = work();
        self.micros.push(started.elapsed().as_micros() as u64);
        self.calls.push(CALLS.load(Ordering::Relaxed));
        self.asked.push(ASKED.load(Ordering::Relaxed));
        self.largest.push(LARGEST.load(Ordering::Relaxed));
        out
    }

    fn print(&self, name: &str) {
        for (what, held) in [
            ("us", &self.micros),
            ("allocations", &self.calls),
            ("bytes asked", &self.asked),
            ("largest block", &self.largest),
        ] {
            let mut sorted = held.clone();
            sorted.sort_unstable();
            let at = |share: f64| {
                sorted
                    .get((share * sorted.len().saturating_sub(1) as f64) as usize)
                    .copied()
                    .unwrap_or(0)
            };
            println!(
                "{name:>9} {what:>13}: median {} p90 {} p99 {} most {} all {}",
                at(0.5),
                at(0.9),
                at(0.99),
                at(1.0),
                held.iter().sum::<u64>()
            );
        }
    }
}

const USAGE: &str = "Usage: mergereplay <runlog.csv> <cooked-dir> [--points N] [--fingerprint HEX]
       mergereplay --records <cooked-dir>";

/// One thing the run log says happened to the physics.
enum Event {
    /// A record's physics arrived, fresh from a load.
    Load(usize),
    /// A record left the resident set entirely.
    Evict(usize),
    /// A merge job came back with this many records.
    Merged { records: usize },
    /// Where the car was.
    Sample([f32; 3]),
}

fn field_after<'a>(message: &'a str, key: &str) -> Option<&'a str> {
    let mut words = message.split_whitespace();
    while let Some(word) = words.next() {
        if word == key {
            return words.next();
        }
    }
    None
}

/// A record's physics as a free-roam run loads it.
fn read_record(dir: &str, record: usize, fingerprint: u64) -> record_cook::CookedRecord {
    let path = record_cook::record_path(dir, record, fingerprint);
    let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let mut cooked = record_cook::decode_record_wants(&bytes, fingerprint, Wants::PHYSICS)
        .unwrap_or_else(|e| panic!("{path}: {e}"));
    record_cook::keep_barriers(&mut cooked, &race_barriers::On::none());
    cooked
}

/// One record as both merges take it.
#[derive(Clone)]
struct Both {
    now: PhysicsPart,
    before: merge_reference::PhysicsPart,
}

/// The reference's three maps of one of the four lists.
fn lists_of(
    world: &merge_reference::MergedPhysics,
    list: List,
) -> (
    &HashMap<(i32, i32), Vec<usize>>,
    &HashMap<(i32, i32), Vec<usize>>,
    &[usize],
) {
    let (drive, walls, surface) = (
        &world.drive_surface_grid,
        &world.collision_grid,
        &world.surface_grid,
    );
    match list {
        List::Ground => (&drive.cells, &drive.coarse_cells, &drive.global_triangles),
        List::Walls => (&walls.cells, &walls.coarse_cells, &walls.global_triangles),
        List::OriginalWalls => (
            &walls.original.cells,
            &walls.original.coarse_cells,
            &walls.original.global_triangles,
        ),
        List::Surface => (
            &surface.cells,
            &surface.coarse_cells,
            &surface.global_triangles,
        ),
    }
}

/// The reference's query of its lists over a box, as every query of the old
/// runtime walked them.
fn over(
    world: &merge_reference::MergedPhysics,
    lists: &[List],
    low: [f32; 2],
    high: [f32; 2],
    out: &mut Vec<usize>,
) {
    out.clear();
    for &list in lists {
        let (cells, coarse, global) = lists_of(world, list);
        region_geometry::extend_over(cells, coarse, global, low, high, out);
    }
    out.sort_unstable();
    out.dedup();
}

/// The numbers of one world's triangles as another's: by the record holding
/// each and its own number there.
struct Renumber {
    spans: Vec<(Range<usize>, usize)>,
}

impl Renumber {
    fn new(
        records: &[usize],
        from: impl Fn(usize) -> Option<Range<usize>>,
        to: impl Fn(usize) -> Option<Range<usize>>,
    ) -> Self {
        Self {
            spans: records
                .iter()
                .map(|&record| {
                    let (from, to) = (from(record).expect("from"), to(record).expect("to"));
                    assert_eq!(from.len(), to.len(), "record {record}");
                    (from, to.start)
                })
                .collect(),
        }
    }

    fn of(&self, index: usize) -> usize {
        let (from, to) = self
            .spans
            .iter()
            .find(|(from, _)| from.contains(&index))
            .expect("a resident triangle");
        to + index - from.start
    }

    fn list(&self, held: &[usize]) -> Vec<usize> {
        held.iter().map(|&index| self.of(index)).collect()
    }
}

/// How a car's query box reaches round it: `chassis_query_box`'s reach and
/// pad, the contact's about the same.
const BOX: f32 = 3.4;

/// The answers compared, and those that differed.
#[derive(Default)]
struct Tally {
    points: usize,
    lists: usize,
    list_triangles: usize,
    list_differs: usize,
    answers: usize,
    grounds: usize,
    answer_differs: usize,
    /// The ground within one record against the old runtime's buffer.
    sections: usize,
    section_differs: usize,
    /// Against the buffer the old runtime would have been reading: another
    /// triangle of the same height, and another height.
    buffer_ties: usize,
    buffer_heights: usize,
    /// The old runtime's two buffers against each other's order, the same.
    old_ties: usize,
    old_heights: usize,
}

/// The ground under `point` as `original_wheel_heights` asks it, over one
/// record's triangles or every resident one's.
fn ground(
    triangles: &(impl Triangles + ?Sized),
    candidates: &[usize],
    point: [f32; 3],
    within: Option<Range<usize>>,
) -> Option<(usize, f32)> {
    original_ground::choose_within(
        &mut original_ground::Recent::default(),
        triangles,
        candidates,
        point,
        within,
    )
    .map(|ground| (ground.triangle, ground.height))
}

struct Compare<'a> {
    world: &'a MergedPhysics,
    /// The reference in the order of the world's places.
    placed: &'a merge_reference::MergedPhysics,
    to_world: Renumber,
    /// The old runtime's buffer, with its own history.
    buffer: &'a merge_reference::MergedPhysics,
    buffer_to_world: Renumber,
}

impl Compare<'_> {
    fn at(&self, point: [f32; 3], tally: &mut Tally) {
        let (world, placed) = (self.world, self.placed);
        let at = [point[0], point[1]];
        tally.points += 1;
        let mut found = Vec::new();
        let mut wanted = Vec::new();
        for reach in [0.0, BOX, 15.0] {
            let low = [at[0] - reach, at[1] - reach];
            let high = [at[0] + reach, at[1] + reach];
            for (lists, which) in [
                (&[List::Walls][..], 0),
                (&[List::OriginalWalls], 1),
                (&[List::Walls, List::Surface], 2),
                (&[List::OriginalWalls, List::Surface], 3),
                (&[List::Ground], 4),
            ] {
                match which {
                    0 => world.collision_grid.gather(low, high, &mut found),
                    1 => world.collision_grid.gather_original(low, high, &mut found),
                    4 => {
                        found.clear();
                        world.drive_surface_grid.extend_over(low, high, &mut found);
                        found.sort_unstable();
                        found.dedup();
                    }
                    _ => region_geometry::gather_contact(
                        &world.collision_grid,
                        &world.surface_grid,
                        low,
                        high,
                        which == 2,
                        &mut found,
                    ),
                }
                over(placed, lists, low, high, &mut wanted);
                tally.lists += 1;
                tally.list_triangles += found.len();
                tally.list_differs += usize::from(found != self.to_world.list(&wanted));
            }
        }
        // The cells' own order, as the walks without a list take them.
        let (cells, coarse, global) = lists_of(placed, List::Ground);
        let mut walked = Vec::new();
        region_geometry::extend_over(cells, coarse, global, at, at, &mut walked);
        tally.lists += 1;
        tally.list_differs += usize::from(
            world.drive_surface_grid.at(at).collect::<Vec<_>>() != self.to_world.list(&walked),
        );

        // The ground from above, from the car's height and from under it.
        world.drive_surface_grid.gather_at(at, &mut found);
        over(placed, &[List::Ground], at, at, &mut wanted);
        let mut buffered = Vec::new();
        over(self.buffer, &[List::Ground], at, at, &mut buffered);
        for height in [point[2] + 0.4, point[2] + 300.0, point[2] - 8.0] {
            let from = [at[0], at[1], height];
            let answer = ground(&world.triangles, &found, from, None);
            let bits = |held: Option<(usize, f32)>| held.map(|(k, h)| (k, h.to_bits()));
            let reference = ground(&placed.triangles, &wanted, from, None)
                .map(|(k, h)| (self.to_world.of(k), h));
            tally.answers += 1;
            tally.grounds += usize::from(answer.is_some());
            tally.answer_differs += usize::from(bits(answer) != bits(reference));
            for &record in &world.records {
                let within = world.span_of(record);
                if !found
                    .iter()
                    .any(|k| within.as_ref().is_some_and(|span| span.contains(k)))
                {
                    continue;
                }
                let answer = ground(&world.triangles, &found, from, within);
                let read = ground(
                    &self.buffer.triangles,
                    &buffered,
                    from,
                    self.buffer.span_of(record),
                )
                .map(|(k, h)| (self.buffer_to_world.of(k), h));
                tally.sections += 1;
                tally.section_differs += usize::from(bits(answer) != bits(read));
            }
            let read = ground(&self.buffer.triangles, &buffered, from, None)
                .map(|(k, h)| (self.buffer_to_world.of(k), h));
            for (one, ties, heights) in [
                (answer, &mut tally.buffer_ties, &mut tally.buffer_heights),
                (reference, &mut tally.old_ties, &mut tally.old_heights),
            ] {
                match (one, read) {
                    (Some(a), Some(b)) if a.1.to_bits() == b.1.to_bits() => {
                        *ties += usize::from(a.0 != b.0)
                    }
                    (None, None) => {}
                    _ => *heights += 1,
                }
            }
            // A wheel's surface, and the highest ground under a prop.
            let height = answer.map_or(height, |(_, h)| h);
            let (cells, coarse, global) = lists_of(placed, List::Surface);
            let mut under = Vec::new();
            region_geometry::extend_over(cells, coarse, global, at, at, &mut under);
            let flags = under
                .iter()
                .filter_map(|&k| {
                    let triangle = &placed.triangles[k];
                    let at = surface_height::triangle_height_at_xy(&triangle.p, at)?;
                    let off = (at - height).abs();
                    (off <= region_geometry::SURFACE_REACH)
                        .then_some((off, triangle.collision_flags))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .map(|(_, flags)| flags);
            let top = walked
                .iter()
                .filter_map(|&k| surface_height::triangle_height_at_xy(&placed.triangles[k].p, at))
                .filter(|&h| h <= height)
                .max_by(f32::total_cmp);
            tally.answers += 2;
            tally.answer_differs +=
                usize::from(world.surface_grid.flags_at(&world.triangles, at, height) != flags)
                    + usize::from(
                        world
                            .drive_surface_grid
                            .top_at(&world.triangles, at, height)
                            .map(f32::to_bits)
                            != top.map(f32::to_bits),
                    );
        }
    }
}

/// The queries a car makes a step, over `points`, timed on both sides.
fn time_queries(
    world: &MergedPhysics,
    buffer: &merge_reference::MergedPhysics,
    points: &[[f32; 3]],
    nanos: &mut [u128; 4],
) {
    let mut out = Vec::new();
    let mut sum = 0usize;
    for _ in 0..8 {
        let started = Instant::now();
        for point in points {
            let low = [point[0] - BOX, point[1] - BOX];
            let high = [point[0] + BOX, point[1] + BOX];
            over(
                buffer,
                &[List::OriginalWalls, List::Surface],
                low,
                high,
                &mut out,
            );
            sum += out.len();
        }
        nanos[0] += started.elapsed().as_nanos();
        let started = Instant::now();
        for point in points {
            let low = [point[0] - BOX, point[1] - BOX];
            let high = [point[0] + BOX, point[1] + BOX];
            region_geometry::gather_contact(
                &world.collision_grid,
                &world.surface_grid,
                low,
                high,
                false,
                &mut out,
            );
            sum += out.len();
        }
        nanos[1] += started.elapsed().as_nanos();
        let started = Instant::now();
        for point in points {
            let at = [point[0], point[1]];
            over(buffer, &[List::Ground], at, at, &mut out);
            sum += ground(&buffer.triangles, &out, *point, None).map_or(0, |(k, _)| k & 1);
        }
        nanos[2] += started.elapsed().as_nanos();
        let started = Instant::now();
        for point in points {
            world
                .drive_surface_grid
                .gather_at([point[0], point[1]], &mut out);
            sum += ground(&world.triangles, &out, *point, None).map_or(0, |(k, _)| k & 1);
        }
        nanos[3] += started.elapsed().as_nanos();
    }
    std::hint::black_box(sum);
}

/// Every cooked record of `dir`: its index against the four grids filled a
/// triangle at a time.
fn check_records(dir: &str) {
    let mut files = fs::read_dir(dir)
        .expect("the cook's directory")
        .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
        .filter_map(|name| {
            let (record, fingerprint) = name
                .strip_prefix("rec-")?
                .strip_suffix(".vrec")?
                .split_once('-')?;
            Some((
                u64::from_str_radix(fingerprint, 16).ok()?,
                record.parse::<usize>().ok()?,
            ))
        })
        .collect::<Vec<_>>();
    files.sort_unstable();
    let (mut triangles, mut entries, mut bytes, mut differs) = (0usize, 0usize, 0usize, 0usize);
    let mut most = (0usize, 0usize, 0usize);
    let mut slack = 0usize;
    let mut worst_share = (0.0f64, 0usize);
    let mut cost = Cost::default();
    for &(fingerprint, record) in &files {
        let cooked = read_record(dir, record, fingerprint);
        if cooked.physics.is_empty() {
            continue;
        }
        slack +=
            (cooked.physics.capacity() - cooked.physics.len()) * std::mem::size_of::<PhysicsTri>();
        let list = Arc::new(cooked.physics.clone());
        let physics = cost
            .run(|| RecordPhysics::new(cooked.physics, cooked.names))
            .expect("an index");
        let mut before = merge_reference::MergedPhysics::default();
        before
            .update(&[merge_reference::PhysicsPart {
                record,
                triangles: list,
                names: Arc::new(collision_source::CollisionSourceNames::default()),
            }])
            .expect("the reference");
        let mut world = MergedPhysics::default();
        let count = physics.triangles.len();
        let size = physics.index.bytes();
        world
            .update(&[PhysicsPart {
                record,
                physics: Arc::new(physics),
            }])
            .expect("the world");
        let mut held_entries = 0usize;
        for list in List::ALL {
            let records = match list {
                List::Ground => &world.drive_surface_grid.records,
                List::Walls => &world.collision_grid.records,
                List::OriginalWalls => &world.collision_grid.original.records,
                List::Surface => &world.surface_grid.records,
            };
            let (cells, coarse, global) = lists_of(&before, list);
            let mut wanted = global.len();
            for (cells, layer) in [(cells, false), (coarse, true)] {
                for (&cell, held) in cells {
                    wanted += held.len();
                    differs +=
                        usize::from(&records.in_cell(cell, layer).collect::<Vec<_>>() != held);
                }
            }
            differs += usize::from(records.global().collect::<Vec<_>>() != global);
            differs += usize::from(records.entries() != wanted);
            held_entries += wanted;
        }
        triangles += count;
        entries += held_entries;
        bytes += size;
        most = (
            most.0.max(count),
            most.1.max(size),
            most.2.max(held_entries),
        );
        let share = size as f64 / (count * std::mem::size_of::<PhysicsTri>()) as f64;
        if share > worst_share.0 {
            worst_share = (share, record);
        }
    }
    println!(
        "{} records, {triangles} triangles, {entries} entries, {} KiB of indexes; {differs} lists that differ",
        files.len(),
        bytes / 1024
    );
    println!(
        "most of one record: {} triangles, {} KiB of index, {} entries; the largest index beside its triangles {:.2} of them (record {}); {} KiB of races' barriers let go",
        most.0,
        most.1 / 1024,
        most.2,
        worst_share.0,
        worst_share.1,
        slack / 1024
    );
    cost.print("index");
    if differs > 0 {
        std::process::exit(1);
    }
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    if args[0] == "--records" {
        region_geometry::set_original_ground(true);
        check_records(&args[1]);
        return;
    }
    let runlog = &args[0];
    let cooked_dir = &args[1];
    let mut points_a_merge = 60usize;
    // Replaying a run against a newer cook than the one it drove: the run's
    // own residency, a different set of files.
    let mut fingerprint_override = None::<u64>;
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--points" => {
                points_a_merge = rest
                    .next()
                    .and_then(|v| v.parse().ok())
                    .expect("--points N")
            }
            "--fingerprint" => {
                fingerprint_override = rest
                    .next()
                    .and_then(|v| u64::from_str_radix(v, 16).ok())
                    .map(Some)
                    .expect("--fingerprint HEX")
            }
            other => {
                eprintln!("unknown argument {other}\n{USAGE}");
                std::process::exit(2);
            }
        }
    }

    let text = fs::read_to_string(runlog).expect("read run log");
    let mut lines = text.lines();
    let header = lines.next().expect("header").split(',').collect::<Vec<_>>();
    let column = |name: &str| header.iter().position(|h| *h == name).expect(name);
    let (kind_at, message_at) = (column("kind"), column("message"));
    let place = [column("x"), column("y"), column("z")];

    let mut fingerprint = None::<u64>;
    let mut boot = Vec::<usize>::new();
    let mut events = Vec::<Event>::new();
    for line in lines {
        let fields = line.split(',').collect::<Vec<_>>();
        if fields.len() <= message_at || fields[0].parse::<f32>().is_err() {
            continue;
        }
        let message = fields[message_at..].join(",");
        let record = || field_after(&message, "record").and_then(|v| v.parse::<usize>().ok());
        match fields[kind_at] {
            "cooked_cache" => {
                fingerprint = field_after(&message, "fingerprint")
                    .and_then(|v| u64::from_str_radix(v, 16).ok());
            }
            "record_add" => boot.extend(record()),
            "record_load" if message.contains("physics true") => {
                events.push(Event::Load(record().expect("load record")));
            }
            "record_evict" if message.contains(" whole ") => {
                events.push(Event::Evict(record().expect("evict record")));
            }
            "physics_merge" => {
                let records = field_after(&message, "records")
                    .and_then(|v| v.parse().ok())
                    .expect("merge records");
                events.push(Event::Merged { records });
            }
            "sample" => {
                let at = place.map(|column| fields[column].parse::<f32>());
                if let [Ok(x), Ok(y), Ok(z)] = at {
                    events.push(Event::Sample([x, y, z]));
                }
            }
            _ => {}
        }
    }
    let fingerprint = fingerprint_override
        .or(fingerprint)
        .expect("no cooked_cache line in the run log");
    println!(
        "run log: {} events, boot set {boot:?}, fingerprint {fingerprint:016X}",
        events.len(),
    );

    // Every load on the Vita is a fresh allocation, which is what tells a
    // record loaded again from the one before; the decode itself is cached.
    let mut decoded =
        BTreeMap::<usize, (Vec<PhysicsTri>, collision_source::CollisionSourceNames)>::new();
    let mut index_cost = Cost::default();
    let mut loaded_triangles = 0usize;
    let mut fetch = |record: usize, index_cost: &mut Cost| -> Both {
        let (triangles, names) = decoded.entry(record).or_insert_with(|| {
            let cooked = read_record(cooked_dir, record, fingerprint);
            (cooked.physics, cooked.names)
        });
        loaded_triangles += triangles.len();
        let (own, own_names) = (triangles.clone(), names.clone());
        Both {
            before: merge_reference::PhysicsPart {
                record,
                triangles: Arc::new(triangles.clone()),
                names: Arc::new(names.clone()),
            },
            now: PhysicsPart {
                record,
                physics: Arc::new(
                    index_cost
                        .run(|| RecordPhysics::new(own, own_names))
                        .expect("an index"),
                ),
            },
        }
    };
    let now = |set: &[Both]| set.iter().map(|b| b.now.clone()).collect::<Vec<_>>();
    let before = |set: &[Both]| set.iter().map(|b| b.before.clone()).collect::<Vec<_>>();

    // The boot's records come before the runtime chooses its ground, and
    // their ground is indexed again once it does.
    let mut resident = boot
        .iter()
        .map(|&record| fetch(record, &mut index_cost))
        .collect::<Vec<_>>();
    let mut world = MergedPhysics::default();
    world.update(&now(&resident)).expect("the boot's world");
    region_geometry::set_original_ground(true);
    world.rebuild_drive_grid().expect("the boot's ground");

    let mut buffers = [(); 2]
        .map(|()| merge_reference::MergedPhysics::with_capacity(240_000).expect("the old buffers"));
    buffers[0].update(&before(&resident)).expect("boot merge");
    let mut reading = 0usize;
    let mut candidates = vec![resident.clone()];
    let mut tally = Tally::default();
    let mut old_cost = Cost::default();
    let mut new_cost = Cost::default();
    let mut nanos = [0u128; 4];
    let mut timed = 0usize;
    let (mut merges, mut live, mut heap_now, mut entries, mut lists) = (0usize, 0, 0, 0, 0);
    let mut heap_most = 0usize;
    let mut samples = Vec::<[f32; 3]>::new();
    let mut state = 1u32;
    let mut random = move || {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 8) as f32 / (1u32 << 24) as f32
    };
    // One set at a time: what changed, then the points driven while it held.
    let mut check = |world: &MergedPhysics,
                     buffer: &merge_reference::MergedPhysics,
                     set: &[Both],
                     samples: &mut Vec<[f32; 3]>,
                     tally: &mut Tally| {
        let mut placed_set = before(set);
        placed_set.sort_by_key(|part| world.span_of(part.record).expect("resident").start);
        let mut placed = merge_reference::MergedPhysics::default();
        placed.update(&placed_set).expect("the reference");
        let records = &world.records;
        assert_eq!(records, &buffer.records);
        let compare = Compare {
            world,
            placed: &placed,
            to_world: Renumber::new(records, |r| placed.span_of(r), |r| world.span_of(r)),
            buffer,
            buffer_to_world: Renumber::new(records, |r| buffer.span_of(r), |r| world.span_of(r)),
        };
        for &sample in samples.iter() {
            compare.at(sample, tally);
        }
        // Points about the triangles of the records held, three in four on
        // the original's ground.
        for k in 0..points_a_merge {
            let part = &set[(random() * set.len() as f32) as usize % set.len()];
            let held = &part.before.triangles;
            if held.is_empty() {
                continue;
            }
            let mut at = (random() * held.len() as f32) as usize % held.len();
            if k % 4 != 0 {
                for step in 0..held.len() {
                    let next = (at + step) % held.len();
                    if region_geometry::is_original_ground(&held[next]) {
                        at = next;
                        break;
                    }
                }
            }
            let p = &held[at].p;
            let (a, b) = (random(), random());
            let (a, b) = if a + b > 1.0 {
                (1.0 - a, 1.0 - b)
            } else {
                (a, b)
            };
            let point = std::array::from_fn(|axis| {
                p[0][axis] + a * (p[1][axis] - p[0][axis]) + b * (p[2][axis] - p[0][axis])
            });
            compare.at(point, tally);
        }
        if !samples.is_empty() {
            time_queries(world, buffer, samples, &mut nanos);
            timed += samples.len() * 8;
        }
        samples.clear();
    };
    let mut held_set = resident.clone();
    for event in events {
        match event {
            Event::Load(record) => {
                let part = fetch(record, &mut index_cost);
                match resident.iter_mut().find(|p| p.now.record == record) {
                    Some(existing) => *existing = part,
                    None => resident.push(part),
                }
                candidates.push(resident.clone());
            }
            Event::Evict(record) => {
                resident.retain(|p| p.now.record != record);
                candidates.push(resident.clone());
            }
            Event::Merged { records } => {
                if !held_set.is_empty() {
                    check(
                        &world,
                        &buffers[reading],
                        &held_set,
                        &mut samples,
                        &mut tally,
                    );
                }
                let set = candidates
                    .iter()
                    .find(|set| set.len() == records)
                    .or(candidates.last())
                    .cloned()
                    .unwrap_or_default();
                candidates = vec![resident.clone()];
                reading ^= 1;
                let parts = before(&set);
                old_cost
                    .run(|| buffers[reading].update(&parts))
                    .expect("the old merge");
                let parts = now(&set);
                new_cost
                    .run(|| world.update(&parts))
                    .expect("the world's update");
                merges += 1;
                live += world.triangles.len();
                heap_now += world.bytes();
                heap_most = heap_most.max(world.bytes());
                for list in List::ALL {
                    let (cells, coarse, _) = lists_of(&buffers[reading], list);
                    for held in cells.values().chain(coarse.values()) {
                        entries += held.capacity();
                        lists += 1;
                    }
                }
                held_set = set;
            }
            Event::Sample(at) => samples.push(at),
        }
    }
    if !held_set.is_empty() {
        check(
            &world,
            &buffers[reading],
            &held_set,
            &mut samples,
            &mut tally,
        );
    }

    let share = merges.max(1);
    println!(
        "{merges} merges, {loaded_triangles} triangles loaded, {} resident on average",
        live / share
    );
    old_cost.print("old merge");
    let mut stages = [0u64; STAGES];
    for world in &buffers {
        for (sum, part) in stages.iter_mut().zip(world.stages) {
            *sum += part / 1000 / share as u64;
        }
    }
    println!(
        "old merge, us each: remove {} copy {} ground {} walls {} surface {} names {}",
        stages[0], stages[1], stages[2], stages[3], stages[4], stages[5],
    );
    index_cost.print("index");
    new_cost.print("update");
    let triangle = std::mem::size_of::<PhysicsTri>();
    println!(
        "heap: the records' triangles and indexes {} KiB on average, {} at most; the old merge's beside the records' triangles: two arrays of {} KiB and {} KiB in {} cells' lists",
        heap_now / share / 1024,
        heap_most / 1024,
        240_000 * (triangle + 12) / 1024,
        2 * entries / share * std::mem::size_of::<usize>() / 1024,
        2 * lists / share,
    );
    let each = |k: usize| nanos[k] as f64 / timed.max(1) as f64;
    println!(
        "a query, ns: the contact's box {:.0} then, {:.0} now; the ground under a point {:.0} then, {:.0} now",
        each(0),
        each(1),
        each(2),
        each(3),
    );
    println!(
        "{} points: {} lists of {} triangles, {} differ; {} answers, {} of them ground, {} differ",
        tally.points,
        tally.lists,
        tally.list_triangles,
        tally.list_differs,
        tally.answers,
        tally.grounds,
        tally.answer_differs,
    );
    println!(
        "the ground within one record against the buffer the old runtime was reading: {} asked, {} differ",
        tally.sections, tally.section_differs
    );
    println!(
        "over every record at once, against the same buffer: the new world's ground another triangle at the same height {} times, another height {}; the old merge's own order another {} and {}",
        tally.buffer_ties, tally.buffer_heights, tally.old_ties, tally.old_heights,
    );
    if tally.list_differs + tally.answer_differs + tally.section_differs > 0 {
        std::process::exit(1);
    }
}
