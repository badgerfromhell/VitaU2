//! How many batch tests does a record-first cull save along a real run, and
//! does it see the same batches? (Item 62, REPORT-cpu 2.10, `record_cull`.)
//!
//! Cooks every record a run had visible, in memory, as `drawreplay` does,
//! and replays the run: at every sample the records whose visuals were
//! resident, the chase camera where the car was, and two culls of every
//! view, today's (every batch walked) and the packed entries of the detail
//! level shown (`record_cull`), the cube's after its record's sphere. The
//! main view's cone and the car's reflection cube's faces as its schedule
//! draws them (`--quality`, 2 by default). Prints, per view, the tests a
//! frame each way, the batches each sees (the same, or the frames that
//! differ), and the host's time. A face counts as a frame of the cube.
//!
//! And the passes' lists (`record_cull::ViewList`, 2026-12-26) beside the
//! one list each pass stepped through until then: the batches read a frame
//! each way, the host's time, and any frame whose draws or cutout order
//! differ.
//!
//! Writes nothing.
//!
//! Usage:
//!   cullreplay <runlog.csv> <L4RA.BUN> <STREAML4RA.BUN> <game-root>
//!              [--jobs N] [--from S] [--to S] [--quality Q] [--normal]
//!
//! `--normal` takes the normal-detail meshes (World detail off).

#![allow(dead_code)]

#[path = "../car_envmap.rs"]
mod car_envmap;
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
#[path = "../fork_join.rs"]
#[allow(dead_code)]
mod fork_join;
#[path = "../original_barriers.rs"]
mod original_barriers;
#[path = "../race_barriers.rs"]
mod race_barriers;
#[path = "../record_cook.rs"]
mod record_cook;
#[path = "../record_cull.rs"]
mod record_cull;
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
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vecmath.rs"]
mod vecmath;
#[path = "../view_cone.rs"]
mod view_cone;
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

use record_cull::{BatchShape, Pass, RecordCull};
use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use vecmath::{cross, normalize};

const USAGE: &str = "Usage: cullreplay <runlog.csv> <L4RA.BUN> <STREAML4RA.BUN> <game-root> \
                     [--jobs N] [--from S] [--to S] [--quality Q] [--normal]";

// The runtime's view, as `main.rs` has it.
const SCREEN_W: f32 = 960.0;
const SCREEN_H: f32 = 544.0;
const CAMERA_NEAR: f32 = 0.35;
/// `car_ground_offset` for the 240SX, near enough for a camera.
const CAR_GROUND_OFFSET: f32 = 0.3;

/// A batch as the culls read it.
struct Batch {
    center: [f32; 3],
    radius: f32,
    backdrop: bool,
    anim: bool,
    prop: bool,
    section: u16,
    lod: u8,
}

struct Record {
    batches: Vec<Batch>,
    /// As the passes read them.
    full: Vec<region_cook::RetainedBatch>,
    cull: RecordCull,
}

/// A batch of a record, by the resident records' slot and its index.
type Entry = (usize, usize);

/// A frame's draws, a list a pass, the cutouts far to near.
type Drawn = [Vec<Entry>; 4];

/// The one list's passes as they were: the backdrop's two sweeps, the opaque
/// and the added pass each stepping over the others' batches, the cutouts
/// gathered, measured and sorted, and the log's triangles summed. What they
/// drew, and how many batches they read.
fn one_list(records: &[&Record], visible: &[Vec<usize>], eye: [f32; 3]) -> (Drawn, usize) {
    let mut drawn = Drawn::default();
    let mut read = 0usize;
    for (pass, sweeps) in [(Pass::Backdrop, 2), (Pass::Opaque, 1), (Pass::Blend, 1)] {
        for sweep in 0..sweeps {
            for (slot, list) in visible.iter().enumerate() {
                for &index in list {
                    let Some(batch) = records[slot].full.get(index) else {
                        continue;
                    };
                    read += 1;
                    if Pass::of(batch.backdrop, batch.alpha_mode) == pass && sweep == 0 {
                        drawn[pass as usize].push((slot, index));
                    }
                }
            }
        }
    }
    let mut order = Vec::new();
    for (slot, list) in visible.iter().enumerate() {
        read += list.len();
        order.extend(list.iter().copied().filter_map(|index| {
            let cutout = world_semantics::WorldAlphaMode::Cutout as u8;
            (records[slot].full[index].alpha_mode == cutout).then_some((slot, index))
        }));
    }
    read += order.len();
    let mut keys: Vec<(f32, Entry)> = order
        .iter()
        .map(|&(slot, index)| {
            let center = records[slot].full[index].center;
            let offset = [center[0] - eye[0], center[1] - eye[1], center[2] - eye[2]];
            (
                offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2],
                (slot, index),
            )
        })
        .collect();
    keys.sort_unstable_by(|a, b| b.0.total_cmp(&a.0));
    // The cutout pass refused a backdrop's.
    drawn[Pass::Cutout as usize].extend(
        keys.iter()
            .map(|&(_, entry)| entry)
            .filter(|&(slot, index)| !records[slot].full[index].backdrop),
    );
    let triangles: usize = visible
        .iter()
        .enumerate()
        .flat_map(|(slot, list)| {
            list.iter()
                .map(move |&i| records[slot].full[i].triangle_count)
        })
        .sum();
    read += visible.iter().map(Vec::len).sum::<usize>();
    std::hint::black_box(triangles);
    (drawn, read)
}

/// The same from the lists by pass.
fn by_pass(records: &[&Record], lists: &[record_cull::ViewList]) -> (Drawn, usize) {
    let mut drawn = Drawn::default();
    let mut read = 0usize;
    for (pass, sweeps) in [(Pass::Backdrop, 2), (Pass::Opaque, 1), (Pass::Blend, 1)] {
        for sweep in 0..sweeps {
            for (slot, list) in lists.iter().enumerate() {
                let list = match pass {
                    Pass::Backdrop => &list.backdrop,
                    Pass::Opaque => &list.opaque,
                    _ => &list.blend,
                };
                for &index in list {
                    let Some(batch) = records[slot].full.get(index) else {
                        continue;
                    };
                    read += 1;
                    if Pass::of(batch.backdrop, batch.alpha_mode) == pass && sweep == 0 {
                        drawn[pass as usize].push((slot, index));
                    }
                }
            }
        }
    }
    let mut keys: Vec<(f32, Entry)> = Vec::new();
    for (slot, list) in lists.iter().enumerate() {
        keys.extend(list.cutouts.iter().map(|&(d, index)| (d, (slot, index))));
    }
    record_cull::far_first(&mut keys);
    drawn[Pass::Cutout as usize].extend(keys.iter().map(|&(_, entry)| entry));
    (drawn, read)
}

struct Sample {
    time: f32,
    position: [f32; 3],
    heading: f32,
}

enum Event {
    Visual(usize),
    Gone(usize),
    Camera(f32, f32),
    View(f32, f32),
    Sample(Sample),
}

struct Camera {
    eye: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    forward: [f32; 3],
}

/// `main.rs`'s `chase_camera`, with no swivel.
fn chase_camera(car: [f32; 3], heading: f32, pitch: f32, distance: f32) -> Camera {
    let angle = heading + std::f32::consts::PI;
    let horizontal = distance * pitch.cos();
    let eye = [
        car[0] + angle.cos() * horizontal,
        car[1] + angle.sin() * horizontal,
        car[2] + 1.0 + pitch.sin() * distance,
    ];
    let target = [car[0], car[1], car[2] + 0.85];
    let forward = normalize([target[0] - eye[0], target[1] - eye[1], target[2] - eye[2]]);
    let right = normalize(cross(forward, [0.0, 0.0, 1.0]));
    let up = normalize(cross(right, forward));
    Camera {
        eye,
        right,
        up,
        forward,
    }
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

/// One view's tally over the run.
#[derive(Default)]
struct Tally {
    frames: usize,
    old_tests: usize,
    new_tests: usize,
    old_seen: usize,
    new_seen: usize,
    mismatched: usize,
    old_time: Duration,
    new_time: Duration,
}

impl Tally {
    fn print(&self, name: &str) {
        let frames = self.frames.max(1) as f64;
        println!(
            "{name}: {} frames; batch tests a frame {:.0} -> {:.0} ({:.1}%); batches seen a frame {:.0} = {:.0}; frames whose seen differ {}; host {:.1} -> {:.1} us a frame",
            self.frames,
            self.old_tests as f64 / frames,
            self.new_tests as f64 / frames,
            100.0 * self.new_tests as f64 / self.old_tests.max(1) as f64,
            self.old_seen as f64 / frames,
            self.new_seen as f64 / frames,
            self.mismatched,
            self.old_time.as_secs_f64() * 1e6 / frames,
            self.new_time.as_secs_f64() * 1e6 / frames,
        );
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 4 {
        return Err(USAGE.into());
    }
    let (runlog, l4ra_path, stream_path, game_root) = (&args[0], &args[1], &args[2], &args[3]);
    let mut jobs = 8usize;
    let (mut from, mut to) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut quality = 2u8;
    let mut world_high = true;
    let mut rest = args[4..].iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} wants a value"));
        match arg.as_str() {
            "--jobs" => jobs = value()?.parse()?,
            "--from" => from = value()?.parse()?,
            "--to" => to = value()?.parse()?,
            "--quality" => quality = value()?.parse()?,
            "--normal" => world_high = false,
            other => return Err(format!("unknown argument {other}\n{USAGE}").into()),
        }
    }

    // The run: visuals in and out, the camera, the view, the samples.
    let text = fs::read_to_string(runlog)?;
    let mut lines = text.lines();
    let header = lines
        .next()
        .ok_or("empty run log")?
        .split(',')
        .collect::<Vec<_>>();
    let column = |name: &str| header.iter().position(|h| *h == name);
    let at = |name: &str| column(name).ok_or_else(|| format!("run log has no {name} column"));
    let (kind_at, message_at) = (at("kind")?, at("message")?);
    let (x_at, y_at, z_at, heading_at) = (at("x")?, at("y")?, at("z")?, at("heading_deg")?);
    let mut events = Vec::<Event>::new();
    let mut records = BTreeSet::<usize>::new();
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
            "record_add" | "record_visual" => {
                if let Some(record) = record() {
                    records.insert(record);
                    events.push(Event::Visual(record));
                }
            }
            "record_evict" => events.extend(record().map(Event::Gone)),
            "camera" => events.push(match message.trim() {
                "CLOSE" => Event::Camera(0.25, 4.0),
                "SWIVEL" => Event::Camera(0.30, 9.0),
                _ => Event::Camera(0.34, 11.0),
            }),
            "view_change" => {
                let fov = field_after(&message, "fov")
                    .and_then(|v| v.trim_end_matches("deg").parse::<f32>().ok());
                let far = field_after(&message, "view")
                    .and_then(|v| v.trim_end_matches('m').parse::<f32>().ok());
                if let (Some(fov), Some(far)) = (fov, far) {
                    events.push(Event::View(fov.to_radians(), far));
                }
            }
            "sample" => {
                let number = |at: usize| fields.get(at).and_then(|v| v.parse::<f32>().ok());
                if let (Some(x), Some(y), Some(z), Some(heading)) =
                    (number(x_at), number(y_at), number(z_at), number(heading_at))
                {
                    events.push(Event::Sample(Sample {
                        time,
                        position: [x, y, z],
                        heading: heading.to_radians(),
                    }));
                }
            }
            _ => {}
        }
    }
    println!(
        "run: {} events, {} records ever visible",
        events.len(),
        records.len()
    );

    // The cook's inputs, as cookall sets them up.
    let l4ra = fs::read(l4ra_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let scenery = scenery_groups::SceneryGroups::parse(&l4ra)?;
    let animation = world_anim::AnimatedCopies::from_scene(&world_anim::Scene::parse(&l4ra)?);
    drop(l4ra);
    let residency_index = vita_residency::VitaResidencyIndex::build(&directory, stream_path)?;
    let supplemental_index = vita_supplements::VitaSupplementIndex::build(&directory, stream_path)?;
    let y0_bytes = region_cook::read_y0(&directory, stream_path)?;
    let auxiliary = region_cook::read_auxiliary_banks(&directory, stream_path)?;
    let (global, _) = region_cook::load_global_texture_packs(game_root);
    let auxiliary_inputs = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let global_inputs = global.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let routes = route_network::parse_route_network(&fs::read(format!(
        "{game_root}/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin"
    ))?)?;
    let inputs = region_cook::PrepareInputs {
        directory: &directory,
        residency_index: &residency_index,
        supplemental_index: &supplemental_index,
        stream_path,
        y0_bytes: &y0_bytes,
        auxiliary_tpk_bytes: &auxiliary_inputs,
        global_tpk_bytes: &global_inputs,
        routes: Some(&routes),
        scenery: Some(&scenery),
        animation: Some(&animation),
        barriers: None,
        visible: None,
    };

    // Each record once, batched as the cook does.
    let targets = records.iter().copied().collect::<Vec<_>>();
    let next = AtomicUsize::new(0);
    let cooked = Mutex::new(HashMap::<usize, Record>::new());
    let failures = Mutex::new(Vec::<String>::new());
    std::thread::scope(|scope| {
        for _ in 0..jobs {
            scope.spawn(|| loop {
                let index = next.fetch_add(1, Ordering::SeqCst);
                let Some(&record) = targets.get(index) else {
                    break;
                };
                let sources = match record_cook::record_sources(&inputs, record) {
                    Ok(sources) => sources,
                    Err(error) => {
                        failures.lock().unwrap().push(format!("{record}: {error}"));
                        continue;
                    }
                };
                let Ok(prepared) = region_cook::prepare_retained_world_with(
                    &sources.triangles,
                    &region_cook::BATCH_POLICY,
                ) else {
                    failures.lock().unwrap().push(format!("{record}: prepare"));
                    continue;
                };
                let batches: Vec<Batch> = prepared
                    .batches
                    .iter()
                    .map(|batch| Batch {
                        center: batch.center,
                        radius: batch.radius,
                        backdrop: batch.backdrop,
                        anim: batch.anim_part.is_some(),
                        prop: batch.prop.is_some(),
                        section: batch.section,
                        lod: batch.lod,
                    })
                    .collect();
                let cull = RecordCull::build(prepared.batches.iter().map(|batch| BatchShape {
                    center: batch.center,
                    radius: batch.radius,
                    backdrop: batch.backdrop,
                    alpha_mode: batch.alpha_mode,
                    anim_part: batch.anim_part.is_some(),
                    prop: batch.prop,
                    section: batch.section,
                    precull: batch.precull,
                    lod: batch.lod,
                    cube_hidden: batch.cube_hidden,
                }));
                cooked.lock().unwrap().insert(
                    record,
                    Record {
                        batches,
                        full: prepared.batches,
                        cull,
                    },
                );
            });
        }
    });
    let cooked = cooked.into_inner().unwrap();
    for failure in failures.into_inner().unwrap() {
        println!("  failed {failure}");
    }
    let batches_all: usize = cooked.values().map(|record| record.batches.len()).sum();
    let share = |test: &dyn Fn(&Batch) -> bool| {
        100.0
            * cooked
                .values()
                .flat_map(|record| &record.batches)
                .filter(|batch| test(batch))
                .count() as f64
            / batches_all.max(1) as f64
    };
    println!(
        "batches: props {:.1}%, animated {:.1}%, backdrops {:.1}%, sections {:.1}%, hidden at this detail {:.1}%",
        share(&|batch| batch.prop),
        share(&|batch| batch.anim),
        share(&|batch| batch.backdrop),
        share(&|batch| batch.section != 0),
        share(&|batch| !world_scene::lod_shown(batch.lod, world_high)),
    );
    println!(
        "{} records cooked, {batches_all} batches, {:.0} a record",
        cooked.len(),
        batches_all as f64 / cooked.len().max(1) as f64
    );

    // The replay.
    let mut resident = BTreeSet::<usize>::new();
    let (mut pitch, mut distance) = (0.34f32, 11.0f32);
    let (mut fov_y, mut far) = (0.88f32, 300.0f32);
    let mut main_view = Tally::default();
    let mut cube = Tally::default();
    let mut resident_sum = 0usize;
    // The main view's lists (`RecordCull::view`) made in order and on the
    // pool, as the runtime makes them: their time and any that differ.
    let pool = fork_join::ForkJoin::new(2, 128 * 1024, std::sync::Arc::new(|_| {}));
    let (mut in_order, mut on_pool) = (Duration::ZERO, Duration::ZERO);
    let mut lists_differ = 0usize;
    let mut kept: Vec<Mutex<record_cull::ViewList>> = Vec::new();
    let mut plain: Vec<record_cull::ViewList> = Vec::new();
    // The passes: the batches read each way, the time, the frames and the
    // draws, and the frames that differ.
    let (mut one_read, mut pass_read) = (0usize, 0usize);
    let (mut one_time, mut pass_time) = (Duration::ZERO, Duration::ZERO);
    let (mut draws, mut passes_differ, mut ties) = (0usize, 0usize, 0usize);
    let mut counter = 0u32;
    for event in &events {
        match event {
            Event::Visual(record) => {
                resident.insert(*record);
            }
            Event::Gone(record) => {
                resident.remove(record);
            }
            Event::Camera(p, d) => (pitch, distance) = (*p, *d),
            Event::View(f, v) => (fov_y, far) = (*f, *v),
            Event::Sample(sample) => {
                if sample.time < from || sample.time > to {
                    continue;
                }
                let car = [
                    sample.position[0],
                    sample.position[1],
                    sample.position[2] + CAR_GROUND_OFFSET,
                ];
                let camera = chase_camera(car, sample.heading, pitch, distance);
                let cone = view_cone::ViewCone::new(
                    camera.eye,
                    camera.forward,
                    camera.right,
                    camera.up,
                    CAMERA_NEAR,
                    far,
                    fov_y,
                    SCREEN_W / SCREEN_H,
                );
                let resident_records: Vec<&Record> = resident
                    .iter()
                    .filter_map(|record| cooked.get(record))
                    .collect();
                resident_sum += resident_records.len();

                // The main view: today every batch; then the packed entries
                // of this detail level. Seen counts the batches its sphere
                // test passes (the others are decided by more than a sphere).
                let started = Instant::now();
                let (mut tests, mut seen) = (0usize, 0usize);
                for record in &resident_records {
                    for batch in &record.batches {
                        if !world_scene::lod_shown(batch.lod, world_high) {
                            continue;
                        }
                        tests += 1;
                        let always =
                            batch.anim || batch.prop || batch.backdrop || batch.section != 0;
                        if !always && cone.sees(batch.center, batch.radius) {
                            seen += 1;
                        }
                    }
                }
                main_view.old_time += started.elapsed();
                main_view.old_tests += tests;
                let old_seen = seen;
                main_view.old_seen += seen;
                let started = Instant::now();
                let (mut tests, mut seen) = (0usize, 0usize);
                for record in &resident_records {
                    for entry in record.cull.shown(world_high) {
                        tests += 1;
                        let always = entry.animated()
                            || entry.prop().is_some()
                            || entry.backdrop()
                            || entry.section != 0;
                        if !always && cone.sees(entry.center, entry.radius) {
                            seen += 1;
                        }
                    }
                }
                main_view.new_time += started.elapsed();
                main_view.new_tests += tests;
                main_view.new_seen += seen;
                main_view.mismatched += usize::from(seen != old_seen);
                main_view.frames += 1;

                let view = |slot: usize, out: &mut record_cull::ViewList| {
                    resident_records[slot].cull.view(
                        world_high,
                        false,
                        (&cone, &cone),
                        |_| record_cull::PropShown::Standing,
                        |_| false,
                        |_| false,
                        out,
                    )
                };
                let count = resident_records.len();
                kept.resize_with(kept.len().max(count), Mutex::default);
                plain.resize_with(plain.len().max(count), Default::default);
                let started = Instant::now();
                (0..count).for_each(|slot| view(slot, &mut plain[slot]));
                in_order += started.elapsed();
                let started = Instant::now();
                pool.run(count, &|slot| view(slot, &mut kept[slot].lock().unwrap()));
                on_pool += started.elapsed();
                lists_differ += (0..count)
                    .filter(|&slot| *kept[slot].lock().unwrap() != plain[slot])
                    .count();

                // The passes over one list, the same batches in their order.
                let one: Vec<Vec<usize>> = plain[..count]
                    .iter()
                    .map(|list| {
                        let mut all: Vec<usize> = [&list.backdrop, &list.opaque, &list.blend]
                            .into_iter()
                            .flatten()
                            .copied()
                            .chain(list.cutouts.iter().map(|&(_, index)| index))
                            .collect();
                        all.sort_unstable();
                        all
                    })
                    .collect();
                let started = Instant::now();
                let (old, read) = one_list(&resident_records, &one, camera.eye);
                one_time += started.elapsed();
                one_read += read;
                let started = Instant::now();
                let (new, read) = by_pass(&resident_records, &plain[..count]);
                pass_time += started.elapsed();
                pass_read += read;
                draws += new.iter().map(Vec::len).sum::<usize>();
                passes_differ += usize::from(old != new);
                ties += new[Pass::Cutout as usize]
                    .windows(2)
                    .filter(|pair| {
                        let center =
                            |(slot, index): Entry| resident_records[slot].full[index].center;
                        center(pair[0]) == center(pair[1])
                    })
                    .count();

                // The cube: this frame's faces out of the car's position,
                // turned with the view.
                let axes =
                    car_envmap::ViewAxes::from_camera(camera.right, camera.up, camera.forward);
                let origin = car_envmap::origin(car);
                let active = car_envmap::active_faces(quality, counter);
                counter = counter.wrapping_add(1);
                for face in car_envmap::DRAW_ORDER {
                    if !active[face] {
                        continue;
                    }
                    let face_camera = car_envmap::face_camera(&axes, origin, face);
                    let plain = |batch: &Batch| {
                        !batch.anim
                            && !batch.backdrop
                            && world_scene::lod_shown(batch.lod, world_high)
                    };
                    let started = Instant::now();
                    let (mut tests, mut seen) = (0usize, 0usize);
                    for record in &resident_records {
                        for batch in record.batches.iter().filter(|batch| plain(batch)) {
                            tests += 1;
                            seen += usize::from(car_envmap::sees(
                                &face_camera,
                                batch.center,
                                batch.radius,
                            ));
                        }
                    }
                    cube.old_time += started.elapsed();
                    cube.old_tests += tests;
                    cube.old_seen += seen;
                    let old_seen = seen;
                    let started = Instant::now();
                    let (mut tests, mut seen) = (0usize, 0usize);
                    for record in &resident_records {
                        tests += 1;
                        if !record
                            .cull
                            .seen(1.0, |c, r| car_envmap::sees(&face_camera, c, r))
                        {
                            continue;
                        }
                        for entry in record.cull.shown(world_high) {
                            if entry.animated() || entry.backdrop() {
                                continue;
                            }
                            tests += 1;
                            seen += usize::from(car_envmap::sees(
                                &face_camera,
                                entry.center,
                                entry.radius,
                            ));
                        }
                    }
                    cube.new_time += started.elapsed();
                    cube.new_tests += tests;
                    cube.new_seen += seen;
                    cube.mismatched += usize::from(seen != old_seen);
                    cube.frames += 1;
                }
            }
        }
    }
    println!(
        "{:.0} records resident a frame",
        resident_sum as f64 / main_view.frames.max(1) as f64
    );
    main_view.print("main view");
    let us = |time: Duration| time.as_secs_f64() * 1e6 / main_view.frames.max(1) as f64;
    println!(
        "main view's lists: {:.1} us a frame in order, {:.1} us on two helpers ({} of them run there), {lists_differ} lists differ",
        us(in_order),
        us(on_pool),
        pool.take_helped(),
    );
    let frames = main_view.frames.max(1) as f64;
    println!(
        "the passes: {:.0} draws a frame; batches read a frame {:.0} over one list, {:.0} by pass; host {:.1} -> {:.1} us a frame; {passes_differ} frames differ; {ties} cutouts at the centre of the one before",
        draws as f64 / frames,
        one_read as f64 / frames,
        pass_read as f64 / frames,
        us(one_time),
        us(pass_time),
    );
    cube.print(&format!("cube quality {quality}, a face each"));
    Ok(())
}
