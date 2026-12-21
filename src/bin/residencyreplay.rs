//! Replays a hardware run log through the residency policy on the PC, with
//! a load-latency model, and reports what the car would have found under
//! its wheels.
//!
//! The run log carries the car's position, speed and heading a few times a
//! second. This interpolates that path at 0.1 s, runs `residency_policy::plan`
//! at every step, starts at most one load at a time that completes after
//! the modelled latency, applies evictions immediately, and counts the
//! steps on which the record under the car had no physics: the cliff.
//!
//! Usage:
//!   residencyreplay <L4RA.BUN> <STREAML4RA.BUN> <runlog.csv>
//!                   [--latency 0.4] [--cooked-dir DIR] [--gpu-cap MiB]
//!
//! `--cooked-dir` sizes each record from its cooked file's section table so
//! the resident-bytes figures are real; without it every record counts as
//! one megabyte of physics and two of vertices. `--gpu-cap` applies a visual
//! budget so the eviction rules can be watched.
//!
//! `--from-load` replays the hysteresis as it was until 2026-09-24, counted
//! from each record's load rather than from when the distance rules last kept
//! it, so the two can be compared on the same run: how many visual loads
//! fetch a record evicted moments before, and what either costs in resident
//! bytes.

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
#[path = "../region_cook.rs"]
mod region_cook;
#[path = "../region_geometry.rs"]
mod region_geometry;
#[path = "../residency_policy.rs"]
mod residency_policy;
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

use residency_policy::{Action, Budgets, PolicyInput, RecordRect, ResidentState};
use std::collections::BTreeMap;
use std::env;
use std::fs;

const USAGE: &str =
    "Usage: residencyreplay <L4RA.BUN> <STREAML4RA.BUN> <runlog.csv> [--latency S] [--cooked-dir DIR] [--gpu-cap MiB] [--from-load]";
const STEP_S: f32 = 0.1;
const VIEW_DISTANCE: f32 = 300.0;

#[derive(Clone, Copy, Debug)]
struct Sample {
    t: f32,
    x: f32,
    y: f32,
    speed: f32,
    heading: f32,
}

fn read_samples(path: &str) -> Result<Vec<Sample>, String> {
    let text = fs::read_to_string(path).map_err(|e| format!("read {path}: {e}"))?;
    let mut lines = text.lines();
    let header = lines.next().ok_or("empty run log")?;
    let columns = header.split(',').collect::<Vec<_>>();
    let column = |name: &str| {
        columns
            .iter()
            .position(|c| *c == name)
            .ok_or_else(|| format!("run log has no column {name}"))
    };
    let (kind, seconds, x, y, speed, heading) = (
        column("kind")?,
        column("seconds")?,
        column("x")?,
        column("y")?,
        column("speed_kmh")?,
        column("heading_deg")?,
    );
    let mut samples = Vec::new();
    for line in lines {
        let fields = line.split(',').collect::<Vec<_>>();
        if fields.get(kind).copied() != Some("sample") {
            continue;
        }
        let number = |index: usize| fields.get(index).and_then(|f| f.parse::<f32>().ok());
        let (Some(t), Some(x), Some(y), Some(speed), Some(heading)) = (
            number(seconds),
            number(x),
            number(y),
            number(speed),
            number(heading),
        ) else {
            continue;
        };
        samples.push(Sample {
            t,
            x,
            y,
            speed: speed / 3.6,
            heading: heading.to_radians(),
        });
    }
    if samples.len() < 2 {
        return Err("run log has fewer than two samples".into());
    }
    Ok(samples)
}

struct Load {
    action: Action,
    ready_at: f32,
}

struct Sizes {
    cpu: BTreeMap<usize, usize>,
    gpu: BTreeMap<usize, usize>,
}

fn sizes_from_cooked(directory: Option<&str>) -> Sizes {
    let mut sizes = Sizes {
        cpu: BTreeMap::new(),
        gpu: BTreeMap::new(),
    };
    let Some(directory) = directory else {
        return sizes;
    };
    let Ok(entries) = fs::read_dir(directory) else {
        return sizes;
    };
    for entry in entries.flatten() {
        let Ok(bytes) = fs::read(entry.path()) else {
            continue;
        };
        // The fingerprint is not checked here: only the table is read, so
        // the file's own fingerprint is handed back to the decoder.
        let Some(fingerprint) = bytes
            .get(12..20)
            .map(|raw| u64::from_le_bytes(raw.try_into().unwrap()))
        else {
            continue;
        };
        let Ok(header) = record_cook::decode_header(&bytes, fingerprint) else {
            continue;
        };
        let bytes_of = |id: u32| header.section(id).map_or(0, |s| s.bytes);
        sizes
            .cpu
            .insert(header.record, bytes_of(record_cook::section::PHYSICS));
        sizes.gpu.insert(
            header.record,
            bytes_of(record_cook::section::TEXTURED_VERTS)
                + bytes_of(record_cook::section::COLORED_VERTS),
        );
    }
    sizes
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let mut positional = Vec::new();
    let mut latency = 0.4f32;
    let mut cooked_dir = None::<String>;
    let mut gpu_cap = None::<usize>;
    let mut from_load = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--from-load" => from_load = true,
            "--latency" => latency = args.next().ok_or(USAGE)?.parse()?,
            "--cooked-dir" => cooked_dir = Some(args.next().ok_or(USAGE)?),
            "--gpu-cap" => {
                gpu_cap = Some(args.next().ok_or(USAGE)?.parse::<usize>()? * 1024 * 1024)
            }
            other => positional.push(other.to_string()),
        }
    }
    if positional.len() != 3 {
        return Err(USAGE.into());
    }
    let l4ra = fs::read(&positional[0])?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let residency_index = vita_residency::VitaResidencyIndex::build(&directory, &positional[1])?;
    let records = (vita_residency::FIRST_PRIMARY_RECORD..=vita_residency::LAST_PRIMARY_RECORD)
        .filter_map(|record| {
            let (min, max) = residency_index.section(record)?.bounds();
            Some(RecordRect { record, min, max })
        })
        .collect::<Vec<_>>();
    let samples = read_samples(&positional[2])?;
    let sizes = sizes_from_cooked(cooked_dir.as_deref());
    let cpu_of = |record: usize| sizes.cpu.get(&record).copied().unwrap_or(1_000_000);
    let gpu_of = |record: usize| sizes.gpu.get(&record).copied().unwrap_or(2_000_000);

    println!(
        "{} records, {} samples over {:.0} s, latency {:.2} s per load, sizes {}",
        records.len(),
        samples.len(),
        samples.last().unwrap().t - samples[0].t,
        latency,
        if sizes.cpu.is_empty() {
            "assumed".to_string()
        } else {
            format!("from {} cooked files", sizes.cpu.len())
        }
    );

    let mut resident = Vec::<ResidentState>::new();
    let mut in_flight = None::<Load>;
    let mut ticks = 0usize;
    let mut cliff_ticks = 0usize;
    let mut cliff_runs = Vec::<(f32, f32, usize)>::new();
    let mut cliff_run_start = None::<f32>;
    let mut loads = 0usize;
    let mut physics_loads = 0usize;
    let mut evictions = 0usize;
    let mut crossings = 0usize;
    let mut loads_this_crossing = 0usize;
    let mut loads_per_crossing = Vec::<usize>::new();
    let mut peak_records = 0usize;
    let mut peak_gpu = 0usize;
    let mut peak_cpu = 0usize;
    let mut last_record = None::<usize>;
    let mut worst_wait = 0.0f32;
    // When each record's visuals last went, and how many visual loads came
    // back for one within a second and within five.
    let mut visual_evicted_at = BTreeMap::<usize, f32>::new();
    let mut visual_loads = 0usize;
    let mut refetch_1s = 0usize;
    let mut refetch_5s = 0usize;
    let mut gpu_seconds = 0.0f64;
    let mut cpu_seconds = 0.0f64;
    let mut record_seconds = 0.0f64;
    let mut over_cap_ticks = 0usize;

    for pair in samples.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        let span = (b.t - a.t).max(STEP_S);
        let steps = ((span / STEP_S).round() as usize).max(1);
        for step in 0..steps {
            let f = step as f32 / steps as f32;
            let t = a.t + span * f;
            let position = [a.x + (b.x - a.x) * f, a.y + (b.y - a.y) * f];
            let velocity = [(b.x - a.x) / span, (b.y - a.y) / span];
            let speed = a.speed + (b.speed - a.speed) * f;
            let heading = if speed > residency_policy::MOVING_SPEED {
                velocity[1].atan2(velocity[0])
            } else {
                a.heading
            };
            ticks += 1;

            // Finish the load in flight.
            if let Some(load) = in_flight.as_ref().filter(|load| load.ready_at <= t) {
                match load.action {
                    Action::LoadPhysics(record) | Action::LoadVisual(record) => {
                        let visual = matches!(load.action, Action::LoadVisual(_));
                        match resident.iter_mut().find(|state| state.record == record) {
                            Some(state) => {
                                state.physics = true;
                                state.visual |= visual;
                            }
                            None => resident.push(ResidentState {
                                record,
                                physics: true,
                                visual,
                                added_at_s: t,
                                wanted_at_s: t,
                                cpu_bytes: cpu_of(record),
                                gpu_bytes: gpu_of(record),
                            }),
                        }
                    }
                    _ => {}
                }
                in_flight = None;
            }

            let here = residency_policy::record_at(&records, position);
            if here != last_record {
                if last_record.is_some() {
                    crossings += 1;
                    loads_per_crossing.push(loads_this_crossing);
                }
                loads_this_crossing = 0;
                last_record = here;
            }
            let grounded = here.is_none_or(|record| {
                resident
                    .iter()
                    .any(|state| state.record == record && state.physics)
            });
            if !grounded {
                cliff_ticks += 1;
                cliff_run_start.get_or_insert(t);
            } else if let Some(start) = cliff_run_start.take() {
                cliff_runs.push((start, t - start, here.unwrap_or(0)));
                worst_wait = worst_wait.max(t - start);
            }

            let input = PolicyInput {
                position,
                velocity,
                heading,
                speed,
                view_distance: VIEW_DISTANCE,
                ready_est_s: latency,
                now_s: t,
                records: &records,
                resident: &resident,
                budgets: Budgets {
                    visual_gpu_bytes: gpu_cap,
                    physics_cpu_bytes: None,
                },
                incoming_gpu_bytes: 0,
            };
            let plan = residency_policy::plan(&input);
            if !from_load {
                for record in &plan.kept {
                    if let Some(state) = resident.iter_mut().find(|s| s.record == *record) {
                        state.wanted_at_s = t;
                    }
                }
            }
            for action in plan.actions {
                match action {
                    Action::LoadPhysics(_) | Action::LoadVisual(_) => {
                        if in_flight.is_none() {
                            in_flight = Some(Load {
                                action,
                                ready_at: t + latency,
                            });
                            loads += 1;
                            loads_this_crossing += 1;
                            if matches!(action, Action::LoadPhysics(_)) {
                                physics_loads += 1;
                            }
                            if let Action::LoadVisual(record) = action {
                                visual_loads += 1;
                                if let Some(&gone) = visual_evicted_at.get(&record) {
                                    refetch_1s += usize::from(t - gone <= 1.0);
                                    refetch_5s += usize::from(t - gone <= 5.0);
                                }
                            }
                        }
                    }
                    Action::EvictVisual(record) => {
                        if let Some(state) = resident.iter_mut().find(|s| s.record == record) {
                            state.visual = false;
                            evictions += 1;
                            visual_evicted_at.insert(record, t);
                        }
                    }
                    Action::EvictRecord(record) => {
                        if resident.iter().any(|s| s.record == record && s.visual) {
                            visual_evicted_at.insert(record, t);
                        }
                        resident.retain(|s| s.record != record);
                        evictions += 1;
                    }
                }
            }
            peak_records = peak_records.max(resident.len());
            peak_gpu = peak_gpu.max(
                resident
                    .iter()
                    .filter(|s| s.visual)
                    .map(|s| s.gpu_bytes)
                    .sum(),
            );
            peak_cpu = peak_cpu.max(resident.iter().map(|s| s.cpu_bytes).sum());
            let gpu_now = resident
                .iter()
                .filter(|s| s.visual)
                .map(|s| s.gpu_bytes)
                .sum::<usize>();
            gpu_seconds += gpu_now as f64 * STEP_S as f64;
            cpu_seconds +=
                resident.iter().map(|s| s.cpu_bytes).sum::<usize>() as f64 * STEP_S as f64;
            record_seconds += resident.len() as f64 * STEP_S as f64;
            if gpu_cap.is_some_and(|cap| gpu_now > cap) {
                over_cap_ticks += 1;
            }
        }
    }
    if let Some(start) = cliff_run_start {
        cliff_runs.push((start, samples.last().unwrap().t - start, 0));
    }

    println!(
        "ticks {}  cliff ticks {} ({:.1} s, worst {:.1} s in one stretch)",
        ticks,
        cliff_ticks,
        cliff_ticks as f32 * STEP_S,
        worst_wait
    );
    println!(
        "loads {} ({} physics)  evictions {}  crossings {}  loads per crossing mean {:.1} max {}",
        loads,
        physics_loads,
        evictions,
        crossings,
        loads_per_crossing.iter().sum::<usize>() as f32 / loads_per_crossing.len().max(1) as f32,
        loads_per_crossing.iter().max().copied().unwrap_or(0)
    );
    println!(
        "peak resident records {}  peak GPU vertices {:.1} MiB  peak physics {:.1} MiB",
        peak_records,
        peak_gpu as f32 / (1024.0 * 1024.0),
        peak_cpu as f32 / (1024.0 * 1024.0)
    );
    let seconds = ticks as f64 * STEP_S as f64;
    println!(
        "hysteresis from {}: visual loads {}, of a record evicted within 1 s {} and within 5 s {}; \
         mean resident records {:.1}, GPU vertices {:.1} MiB, physics {:.1} MiB; ticks over the cap {}",
        if from_load { "the load" } else { "last kept" },
        visual_loads,
        refetch_1s,
        refetch_5s,
        record_seconds / seconds,
        gpu_seconds / seconds / (1024.0 * 1024.0),
        cpu_seconds / seconds / (1024.0 * 1024.0),
        over_cap_ticks
    );
    let mut worst = cliff_runs.clone();
    worst.sort_by(|a, b| b.1.total_cmp(&a.1));
    for (start, length, record) in worst.iter().take(5) {
        println!("  cliff at t={start:.1} s for {length:.1} s in record {record}");
    }
    Ok(())
}
