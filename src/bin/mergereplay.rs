//! Replays a hardware run log's physics residency through the incremental
//! merge, and checks every world it produces against a full build.
//!
//! The question: does `MergedPhysics::update`, fed the physics loads,
//! evictions and merge results a real run made, in the order it made them and
//! with the two buffers ping-ponging as they do on the Vita, ever index
//! different geometry than `merge_physics` over the same records? And does
//! the world it hands the contact code find ground wherever the car was?
//!
//! The run log does not name the records in a merge job, only how many, so
//! each job is taken as the resident set at the first moment after the
//! previous result that holds that many records. A failed merge drops its
//! buffer exactly as the Vita does, so the next job starts from an empty one.
//!
//! `--chassis` also counts, at every sample, the triangles the chassis test
//! gathers from the collision grid around the car, the way the runtime does
//! (`CollisionGrid::gather` over the body's reach and its pad) and the way it
//! did until v53 (one whole cell all round as well), how many are the
//! original's fence, and whether the new gather misses any face within
//! touching distance that the old one took: the broad phase the chassis query
//! pays for on every physics step, which is what v52's frame time went up by
//! (item 48).
//!
//! Usage:
//!   mergereplay <runlog.csv> <cooked-dir> [--from S] [--to S] [--quiet]
//!               [--fingerprint HEX] [--chassis]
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
#[path = "../original_barriers.rs"]
mod original_barriers;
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

use record_cook::Wants;
use record_residency::{merge_physics, MergedPhysics, PhysicsPart};
use region_geometry::PhysicsTri;
use std::collections::{BTreeMap, HashMap};
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

const USAGE: &str = "Usage: mergereplay <runlog.csv> <cooked-dir> [--from S] [--to S] [--quiet]";

/// One thing the run log says happened to the physics.
enum Event {
    /// A record's physics arrived, fresh from a load.
    Load(usize),
    /// A record left the resident set entirely.
    Evict(usize),
    /// A merge job came back with this many records.
    Merged { records: usize },
    /// A merge job failed and its buffer was lost.
    Failed,
    /// Where the car was, for the ground check.
    Sample([f32; 2]),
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

/// Every triangle's geometry and flags, hashed, so two worlds can be
/// compared by what they index rather than by where it sits.
fn triangle_key(triangle: &PhysicsTri) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    for point in &triangle.p {
        for value in point {
            value.to_bits().hash(&mut hasher);
        }
    }
    (
        triangle.drive_surface,
        triangle.drive_surface_priority,
        triangle.body_collision,
        triangle.body_one_sided,
        triangle.collision_source,
        triangle.original_collision,
    )
        .hash(&mut hasher);
    hasher.finish()
}

/// What a pair of grids index, as a multiset of triangles per cell and layer.
type Contents = HashMap<(u8, i32, i32), Vec<u64>>;

fn grid_contents(
    triangles: &[PhysicsTri],
    cells: &HashMap<(i32, i32), Vec<usize>>,
    coarse: &HashMap<(i32, i32), Vec<usize>>,
    global: &[usize],
) -> Result<Contents, String> {
    let mut out = Contents::new();
    let mut add = |key: (u8, i32, i32), index: usize| -> Result<(), String> {
        let triangle = triangles
            .get(index)
            .ok_or_else(|| format!("index {index} is past the array ({})", triangles.len()))?;
        out.entry(key).or_default().push(triangle_key(triangle));
        Ok(())
    };
    for (cell, held) in cells {
        for &index in held {
            add((0, cell.0, cell.1), index)?;
        }
    }
    for (cell, held) in coarse {
        for &index in held {
            add((1, cell.0, cell.1), index)?;
        }
    }
    for &index in global {
        add((2, 0, 0), index)?;
    }
    out.retain(|_, held| !held.is_empty());
    for held in out.values_mut() {
        held.sort_unstable();
    }
    Ok(out)
}

fn drive(world: &MergedPhysics) -> Result<Contents, String> {
    grid_contents(
        &world.triangles,
        &world.drive_surface_grid.cells,
        &world.drive_surface_grid.coarse_cells,
        &world.drive_surface_grid.global_triangles,
    )
}

fn body(world: &MergedPhysics) -> Result<Contents, String> {
    grid_contents(
        &world.triangles,
        &world.collision_grid.cells,
        &world.collision_grid.coarse_cells,
        &world.collision_grid.global_triangles,
    )
}

/// Differences between two contents, as (missing, extra) triangle counts.
fn difference(world: &Contents, full: &Contents) -> (usize, usize) {
    let mut missing = 0usize;
    let mut extra = 0usize;
    let empty = Vec::new();
    for (key, wanted) in full {
        let held = world.get(key).unwrap_or(&empty);
        let (m, e) = multiset_difference(held, wanted);
        missing += m;
        extra += e;
    }
    for (key, held) in world {
        if !full.contains_key(key) {
            extra += held.len();
        }
    }
    (missing, extra)
}

/// Both inputs sorted. Returns how many of `wanted` are absent from `held`
/// and how many of `held` are not in `wanted`.
fn multiset_difference(held: &[u64], wanted: &[u64]) -> (usize, usize) {
    let (mut i, mut j) = (0, 0);
    let (mut missing, mut extra) = (0, 0);
    while i < held.len() && j < wanted.len() {
        if held[i] == wanted[j] {
            i += 1;
            j += 1;
        } else if held[i] < wanted[j] {
            extra += 1;
            i += 1;
        } else {
            missing += 1;
            j += 1;
        }
    }
    extra += held.len() - i;
    missing += wanted.len() - j;
    (missing, extra)
}

/// How many drive-surface triangles the fine cell under `point` offers,
/// looked up the way the Vita's wheel query looks it up.
fn ground_candidates(world: &MergedPhysics, point: [f32; 2]) -> usize {
    let cell = region_geometry::fine_cell(point);
    world
        .drive_surface_grid
        .cells
        .get(&cell)
        .map_or(0, |held| held.len())
}

/// The body's reach from its centre: the front and rear circles are 1.15 m
/// out and 0.72 m round, so 1.87 m covers every heading.
const CHASSIS_REACH: f32 = 1.87;
/// The runtime's `CHASSIS_QUERY_PAD`.
const CHASSIS_QUERY_PAD: f32 = 1.5;
/// How near a face's longest edge must come to the body to matter: the reach
/// and one 0.4 m sub-step of tunnelling.
const CHASSIS_TOUCH: f32 = CHASSIS_REACH + 0.4;

/// What the chassis test gathered until v53: the body's reach and one whole
/// grid cell all round, deduplicated.
fn chassis_candidates_with_margin(world: &MergedPhysics, point: [f32; 2]) -> Vec<usize> {
    let low = [point[0] - CHASSIS_REACH, point[1] - CHASSIS_REACH];
    let high = [point[0] + CHASSIS_REACH, point[1] + CHASSIS_REACH];
    let mut found = Vec::<usize>::new();
    let (x0, y0) = region_geometry::fine_cell(low);
    let (x1, y1) = region_geometry::fine_cell(high);
    for y in y0 - 1..=y1 + 1 {
        for x in x0 - 1..=x1 + 1 {
            if let Some(held) = world.collision_grid.cells.get(&(x, y)) {
                found.extend(held.iter().copied());
            }
        }
    }
    let (x0, y0) = region_geometry::coarse_cell(low);
    let (x1, y1) = region_geometry::coarse_cell(high);
    for y in y0 - 1..=y1 + 1 {
        for x in x0 - 1..=x1 + 1 {
            if let Some(held) = world.collision_grid.coarse_cells.get(&(x, y)) {
                found.extend(held.iter().copied());
            }
        }
    }
    found.extend(world.collision_grid.global_triangles.iter().copied());
    found.sort_unstable();
    found.dedup();
    found
}

/// Whether a face's longest edge in the ground plane comes within `reach`
/// of `point`: the question the chassis test's narrow phase asks.
fn edge_within(triangle: &region_geometry::PhysicsTri, point: [f32; 2], reach: f32) -> bool {
    let pairs = [(0usize, 1usize), (1, 2), (2, 0)];
    let &(a, b) = pairs
        .iter()
        .max_by(|&&(a0, b0), &&(a1, b1)| {
            let length = |a: usize, b: usize| {
                (triangle.p[b][0] - triangle.p[a][0]).powi(2)
                    + (triangle.p[b][1] - triangle.p[a][1]).powi(2)
            };
            length(a0, b0).total_cmp(&length(a1, b1))
        })
        .unwrap();
    let a = [triangle.p[a][0], triangle.p[a][1]];
    let b = [triangle.p[b][0], triangle.p[b][1]];
    let edge = [b[0] - a[0], b[1] - a[1]];
    let length = edge[0] * edge[0] + edge[1] * edge[1];
    let t = if length <= 1.0e-12 {
        0.0
    } else {
        (((point[0] - a[0]) * edge[0] + (point[1] - a[1]) * edge[1]) / length).clamp(0.0, 1.0)
    };
    let closest = [a[0] + edge[0] * t, a[1] + edge[1] * t];
    (point[0] - closest[0]).hypot(point[1] - closest[1]) <= reach
}

/// One sample of the chassis broad phase, the old gather against the one
/// the runtime makes now.
struct ChassisSample {
    old: usize,
    now: usize,
    fence: usize,
    /// Faces the old gather took within touching distance that the new one
    /// misses. Must be zero.
    lost: usize,
}

/// What `resolve_chassis_collision` gathers around `point` now and gathered
/// until v53, how many of the new set are the original's fence, and whether
/// the new set holds every face within touching distance that the old one
/// did. Each new candidate's object family (the name's prefix up to its
/// first `_`) is counted into `families`.
fn chassis_candidates(
    world: &MergedPhysics,
    point: [f32; 2],
    families: &mut BTreeMap<String, usize>,
) -> ChassisSample {
    let old = chassis_candidates_with_margin(world, point);
    let reach = CHASSIS_REACH + CHASSIS_QUERY_PAD;
    let mut now = Vec::new();
    world.collision_grid.gather(
        [point[0] - reach, point[1] - reach],
        [point[0] + reach, point[1] + reach],
        &mut now,
    );
    let lost = old
        .iter()
        .filter(|&&index| {
            now.binary_search(&index).is_err()
                && edge_within(&world.triangles[index], point, CHASSIS_TOUCH)
        })
        .count();
    let fence = now
        .iter()
        .filter(|&&index| world.triangles[index].original_collision)
        .count();
    for &index in &now {
        let name = world.names.lookup(world.triangles[index].collision_source);
        let family = name.split('_').next().unwrap_or("").to_string();
        *families.entry(family).or_default() += 1;
    }
    ChassisSample {
        old: old.len(),
        now: now.len(),
        fence,
        lost,
    }
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 2 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let runlog = &args[0];
    let cooked_dir = &args[1];
    let mut from = f32::NEG_INFINITY;
    let mut to = f32::INFINITY;
    let mut quiet = false;
    let mut chassis = false;
    // Replaying a run against a newer cook than the one it drove: the run's
    // own residency, a different set of files.
    let mut fingerprint_override = None::<u64>;
    let mut rest = args[2..].iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--from" => from = rest.next().and_then(|v| v.parse().ok()).expect("--from S"),
            "--to" => to = rest.next().and_then(|v| v.parse().ok()).expect("--to S"),
            "--quiet" => quiet = true,
            "--chassis" => chassis = true,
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
    let (kind_at, message_at, x_at, y_at) =
        (column("kind"), column("message"), column("x"), column("y"));

    let mut fingerprint = None::<u64>;
    let mut boot = Vec::<usize>::new();
    let mut events = Vec::<(f32, Event)>::new();
    for line in lines {
        let fields = line.split(',').collect::<Vec<_>>();
        if fields.len() <= message_at {
            continue;
        }
        let Ok(time) = fields[0].parse::<f32>() else {
            continue;
        };
        let message = fields[message_at..].join(",");
        let record = || field_after(&message, "record").and_then(|v| v.parse::<usize>().ok());
        match fields[kind_at] {
            "cooked_cache" => {
                fingerprint = field_after(&message, "fingerprint")
                    .and_then(|v| u64::from_str_radix(v, 16).ok());
            }
            "record_add" => boot.extend(record()),
            "record_load" if message.contains("physics true") => {
                events.push((time, Event::Load(record().expect("load record"))));
            }
            "record_evict" if message.contains(" whole ") => {
                events.push((time, Event::Evict(record().expect("evict record"))));
            }
            "physics_merge" => {
                let records = field_after(&message, "records")
                    .and_then(|v| v.parse().ok())
                    .expect("merge records");
                events.push((time, Event::Merged { records }));
            }
            "physics_merge_error" => events.push((time, Event::Failed)),
            "sample" => {
                if let (Ok(x), Ok(y)) = (fields[x_at].parse::<f32>(), fields[y_at].parse::<f32>()) {
                    events.push((time, Event::Sample([x, y])));
                }
            }
            _ => {}
        }
    }
    let fingerprint = fingerprint_override
        .or(fingerprint)
        .expect("no cooked_cache line in the run log");
    println!(
        "run log: {} events, boot set {:?}, fingerprint {:016X}",
        events.len(),
        boot,
        fingerprint
    );

    // Every load on the Vita is a fresh allocation, which is what
    // `Arc::ptr_eq` keys on, so each load here is a fresh Arc of the decoded
    // triangles. The decode itself is cached.
    let mut decoded =
        BTreeMap::<usize, Arc<(Vec<PhysicsTri>, collision_source::CollisionSourceNames)>>::new();
    let mut fetch = |record: usize| -> PhysicsPart {
        let data = decoded
            .entry(record)
            .or_insert_with(|| {
                let path = record_cook::record_path(cooked_dir, record, fingerprint);
                let bytes = fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
                let cooked = record_cook::decode_record_wants(&bytes, fingerprint, Wants::PHYSICS)
                    .unwrap_or_else(|e| panic!("{path}: {e}"));
                Arc::new((cooked.physics, cooked.names))
            })
            .clone();
        PhysicsPart {
            record,
            triangles: Arc::new(data.0.clone()),
            names: Arc::new(data.1.clone()),
        }
    };

    let mut resident = Vec::<PhysicsPart>::new();
    for &record in &boot {
        resident.push(fetch(record));
    }
    let mut current = Box::new(merge_physics(&resident).expect("boot merge"));
    let mut spare = Some(Box::new(MergedPhysics::default()));

    // Candidate job sets since the last result: the resident set after each
    // change, oldest first.
    let mut candidates = vec![resident.clone()];
    let mut merges = 0usize;
    let mut checked = 0usize;
    let mut bad_merges = 0usize;
    let mut unmatched_jobs = 0usize;
    let mut ground_checks = 0usize;
    let mut ground_lost = 0usize;
    let mut largest = 0usize;
    let mut waste_sum = 0.0f64;
    let mut waste_count = 0usize;
    // The chassis broad phase at every sample: total and fence candidates,
    // and the worst sample.
    let mut chassis_samples = 0usize;
    let mut chassis_total = 0usize;
    let mut chassis_old = 0usize;
    let mut chassis_fence = 0usize;
    let mut chassis_lost = 0usize;
    let mut chassis_worst = (0usize, 0usize, [0.0f32; 2]);
    let mut families = BTreeMap::<String, usize>::new();
    for (time, event) in events {
        match event {
            Event::Load(record) => {
                let part = fetch(record);
                match resident.iter_mut().find(|p| p.record == record) {
                    Some(existing) => *existing = part,
                    None => resident.push(part),
                }
                candidates.push(resident.clone());
            }
            Event::Evict(record) => {
                resident.retain(|p| p.record != record);
                candidates.push(resident.clone());
            }
            Event::Failed => {
                merges += 1;
                // The job's buffer is lost; the next dispatch makes a fresh one.
                spare.take();
                println!("{time:9.3} merge FAILED on the device: its buffer is dropped");
                candidates = vec![resident.clone()];
            }
            Event::Merged { records } => {
                merges += 1;
                let parts = match candidates.iter().find(|set| set.len() == records) {
                    Some(set) => set.clone(),
                    None => {
                        unmatched_jobs += 1;
                        candidates.last().cloned().unwrap_or_default()
                    }
                };
                candidates = vec![resident.clone()];
                let mut world = spare
                    .take()
                    .unwrap_or_else(|| Box::new(MergedPhysics::default()));
                world.update(&parts).expect("update");
                largest = largest.max(world.triangles.len());
                if !world.triangles.is_empty() {
                    waste_sum += world.hole_triangles() as f64 / world.triangles.len() as f64;
                    waste_count += 1;
                }
                if time >= from && time <= to {
                    checked += 1;
                    let full = merge_physics(&parts).expect("full build");
                    let verdict = match (drive(&world), drive(&full), body(&world), body(&full)) {
                        (Ok(dw), Ok(df), Ok(bw), Ok(bf)) => {
                            let (dm, de) = difference(&dw, &df);
                            let (bm, be) = difference(&bw, &bf);
                            (dm + de + bm + be > 0).then(|| {
                                format!(
                                    "drive missing {dm} extra {de}, body missing {bm} extra {be}"
                                )
                            })
                        }
                        (a, _, b, _) => Some(format!(
                            "grid names an index outside the array: {:?} {:?}",
                            a.err(),
                            b.err()
                        )),
                    };
                    let records_match = world.records == full.records;
                    if verdict.is_some() || !records_match {
                        bad_merges += 1;
                        println!(
                            "{time:9.3} MISMATCH records {} triangles {} holes {} compactions {}: {}{}",
                            world.records.len(),
                            world.triangles.len(),
                            world.hole_triangles(),
                            world.compactions,
                            verdict.unwrap_or_default(),
                            if records_match { "" } else { " (record list differs)" }
                        );
                    } else if !quiet {
                        println!(
                            "{time:9.3} ok records {} triangles {} holes {} compactions {}",
                            world.records.len(),
                            world.triangles.len(),
                            world.hole_triangles(),
                            world.compactions
                        );
                    }
                }
                spare = Some(std::mem::replace(&mut current, world));
            }
            Event::Sample(point) => {
                if chassis && time >= from && time <= to {
                    let sample = chassis_candidates(&current, point, &mut families);
                    chassis_samples += 1;
                    chassis_total += sample.now;
                    chassis_old += sample.old;
                    chassis_fence += sample.fence;
                    chassis_lost += sample.lost;
                    if sample.lost > 0 {
                        println!(
                            "{time:9.3} chassis LOST {} faces within reach at ({:.1}, {:.1})",
                            sample.lost, point[0], point[1]
                        );
                    }
                    if sample.now > chassis_worst.0 {
                        chassis_worst = (sample.now, sample.fence, point);
                    }
                }
                if time >= from && time <= to {
                    ground_checks += 1;
                    let here = ground_candidates(&current, point);
                    // A full build only when the world offers nothing, since
                    // that is the one answer worth a second opinion.
                    let there = if here == 0 {
                        merge_physics(
                            &current
                                .records
                                .iter()
                                .filter_map(|r| resident.iter().find(|p| p.record == *r).cloned())
                                .collect::<Vec<_>>(),
                        )
                        .map_or(0, |full| ground_candidates(&full, point))
                    } else {
                        0
                    };
                    if here == 0 && there > 0 {
                        ground_lost += 1;
                        println!(
                            "{time:9.3} ground missing at ({:.1}, {:.1}): world offers 0, a full build {there}",
                            point[0], point[1]
                        );
                    }
                }
            }
        }
    }
    println!(
        "merges {merges}, checked {checked}, mismatched {bad_merges}, jobs matched by count {}, \
ground checks {ground_checks}, ground missing {ground_lost}",
        merges - unmatched_jobs
    );
    println!(
        "largest array {largest} triangles, mean waste {:.1}%, compactions {} + {} in the two buffers",
        waste_sum / waste_count.max(1) as f64 * 100.0,
        current.compactions,
        spare.as_ref().map_or(0, |spare| spare.compactions),
    );
    if chassis {
        println!(
            "chassis broad phase over {chassis_samples} samples: mean {:.0} candidates (until v53 {:.0}), \
{:.0} of them fence, {chassis_lost} faces within reach lost; worst {} ({} fence) at ({:.1}, {:.1})",
            chassis_total as f64 / chassis_samples.max(1) as f64,
            chassis_old as f64 / chassis_samples.max(1) as f64,
            chassis_fence as f64 / chassis_samples.max(1) as f64,
            chassis_worst.0,
            chassis_worst.1,
            chassis_worst.2[0],
            chassis_worst.2[1],
        );
        let mut ranked = families.into_iter().collect::<Vec<_>>();
        ranked.sort_by(|a, b| b.1.cmp(&a.1));
        for (family, count) in ranked.into_iter().take(10) {
            println!(
                "  {family:>10}: mean {:.0} candidates per sample",
                count as f64 / chassis_samples.max(1) as f64
            );
        }
    }
}
