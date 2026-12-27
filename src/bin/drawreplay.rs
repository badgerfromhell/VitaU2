//! How many draws a frame does a batching policy cost along a real run, and
//! what does it do to the lighting? (Item 1.)
//!
//! Cooks every record a run had visible, in memory, and batches each one
//! under each policy given (`region_cook::BatchPolicy`: the spatial cell the
//! cull tests, and the light bands). Then replays the run: at every sample,
//! the records whose visuals were resident, the chase camera where the car
//! was with the camera mode and field of view the run log says were set, and
//! the runtime's frustum test (`render_group_visible`, mirrored here) over
//! every batch. Prints, per policy, the draws and triangles a frame, the
//! triangles a draw, and the mean per-channel error between each face's
//! baked light and the one colour its draw carries. The device's own
//! `draw_runs` is printed beside them for calibration; it also counts the
//! car, the sky and the lamps, which no policy here changes.
//!
//! Writes nothing.
//!
//! Usage:
//!   drawreplay <runlog.csv> <L4RA.BUN> <STREAML4RA.BUN> <game-root>
//!              [--policy XY,Z,BANDS,FACES[,CUTOUT_XY,CUTOUT_Z] ...]
//!              [--jobs N] [--from S] [--to S]
//!
//! Without `--policy`, the cook's own `BATCH_POLICY`.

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

use region_cook::BatchPolicy;
use region_geometry::SourceTri;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use vecmath::{cross, dot, normalize};

const USAGE: &str = "Usage: drawreplay <runlog.csv> <L4RA.BUN> <STREAML4RA.BUN> <game-root> \
                     [--policy XY,Z,BANDS,FACES[,CUTOUT_XY,CUTOUT_Z] ...] [--jobs N] [--from S] [--to S]";

// The runtime's view, as `main.rs` has it.
const SCREEN_W: f32 = 960.0;
const SCREEN_H: f32 = 544.0;
const CAMERA_NEAR: f32 = 0.35;
/// `car_ground_offset` for the 240SX, near enough for a camera.
const CAR_GROUND_OFFSET: f32 = 0.3;

/// A batch as the cull sees it.
#[derive(Clone, Copy)]
struct Draw {
    center: [f32; 3],
    radius: f32,
    backdrop: bool,
    triangles: usize,
}

/// One record under one policy.
#[derive(Default)]
struct Cut {
    draws: Vec<Draw>,
    /// Sum over faces of the mean channel error, and the faces counted.
    light_error: f64,
    faces: usize,
}

struct Sample {
    time: f32,
    position: [f32; 3],
    heading: f32,
    draw_runs: Option<f32>,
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

/// `main.rs`'s `render_group_visible`.
fn visible(camera: &Camera, fov_y: f32, far: f32, draw: &Draw) -> bool {
    if draw.backdrop {
        return true;
    }
    let relative = [
        draw.center[0] - camera.eye[0],
        draw.center[1] - camera.eye[1],
        draw.center[2] - camera.eye[2],
    ];
    let depth = dot(relative, camera.forward);
    if depth + draw.radius < CAMERA_NEAR || depth - draw.radius > far {
        return false;
    }
    if depth <= CAMERA_NEAR + draw.radius {
        return true;
    }
    let half_height = depth * (fov_y * 0.5).tan();
    let half_width = half_height * SCREEN_W / SCREEN_H;
    dot(relative, camera.right).abs() <= half_width + draw.radius
        && dot(relative, camera.up).abs() <= half_height + draw.radius
}

/// The mean per-channel error between each face's baked light and its
/// draw's one colour, grouping the faces exactly as
/// `prepare_retained_world_with` buckets them (the 10,000-face split aside).
fn light_error(triangles: &[SourceTri], policy: &BatchPolicy) -> (f64, usize) {
    let spatial = |triangle: &SourceTri| -> (u16, i32, i32, i32, i32, u8, u32, bool) {
        let texture = triangle.texture.map(|slot| slot as i32).unwrap_or(-1);
        let prop = triangle.prop.unwrap_or(u16::MAX);
        if triangle.backdrop {
            return (
                prop,
                0,
                0,
                0,
                texture,
                triangle.alpha_mode,
                triangle.tint,
                true,
            );
        }
        if triangle.prop.is_some() {
            return (
                prop,
                0,
                0,
                0,
                texture,
                triangle.alpha_mode,
                triangle.tint,
                false,
            );
        }
        let center: [f32; 3] = std::array::from_fn(|axis| {
            (triangle.p[0][axis] + triangle.p[1][axis] + triangle.p[2][axis]) / 3.0
        });
        (
            prop,
            (center[0] / policy.cell(triangle.alpha_mode).0).floor() as i32,
            (center[1] / policy.cell(triangle.alpha_mode).0).floor() as i32,
            (center[2] / policy.cell(triangle.alpha_mode).1).floor() as i32,
            texture,
            triangle.alpha_mode,
            triangle.tint,
            false,
        )
    };
    let mut sizes = HashMap::<_, usize>::new();
    for triangle in triangles {
        *sizes.entry(spatial(triangle)).or_default() += 1;
    }
    let mut groups = HashMap::<_, Vec<u32>>::new();
    for triangle in triangles {
        let key = spatial(triangle);
        let bands = if triangle.backdrop
            || triangle.prop.is_some()
            || triangle.alpha_mode == world_semantics::WorldAlphaMode::Blend as u8
            || region_cook::is_world_cutout(triangle)
        {
            1
        } else {
            policy.bands_for_group(sizes[&key])
        };
        groups
            .entry((key, world_lights::vertex_light_band(triangle.light, bands)))
            .or_default()
            .push(triangle.light);
    }
    let channels = |light: u32| {
        let bytes = light.to_be_bytes();
        [bytes[1] as f64, bytes[2] as f64, bytes[3] as f64]
    };
    let mut total = 0.0f64;
    let mut faces = 0usize;
    for lights in groups.values() {
        let mean = channels(world_lights::mean_vertex_light(lights.iter().copied()));
        for &light in lights {
            let face = channels(light);
            total += (0..3).map(|c| (face[c] - mean[c]).abs()).sum::<f64>() / 3.0;
            faces += 1;
        }
    }
    (total, faces)
}

fn parse_policy(text: &str) -> Result<BatchPolicy, String> {
    let values = text.split(',').collect::<Vec<_>>();
    if values.len() != 4 && values.len() != 6 {
        return Err(format!(
            "--policy {text}: want XY,Z,BANDS,FACES or XY,Z,BANDS,FACES,CUTOUT_XY,CUTOUT_Z"
        ));
    }
    let number = |at: usize| {
        values[at]
            .parse::<f32>()
            .map_err(|_| format!("--policy {text}: {} is not a number", values[at]))
    };
    let (cutout_xy, cutout_z) = if values.len() == 6 {
        (number(4)?, number(5)?)
    } else {
        (number(0)?, number(1)?)
    };
    Ok(BatchPolicy {
        chunk_xy: number(0)?,
        chunk_z: number(1)?,
        cutout_chunk_xy: cutout_xy,
        cutout_chunk_z: cutout_z,
        light_bands: number(2)? as u32,
        faces_per_band: number(3)? as usize,
    })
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

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 4 {
        return Err(USAGE.into());
    }
    let (runlog, l4ra_path, stream_path, game_root) = (&args[0], &args[1], &args[2], &args[3]);
    let mut policies = Vec::new();
    let mut jobs = 8usize;
    let (mut from, mut to) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut rest = args[4..].iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} wants a value"));
        match arg.as_str() {
            "--policy" => policies.push(parse_policy(value()?)?),
            "--jobs" => jobs = value()?.parse()?,
            "--from" => from = value()?.parse()?,
            "--to" => to = value()?.parse()?,
            other => return Err(format!("unknown argument {other}\n{USAGE}").into()),
        }
    }
    if policies.is_empty() {
        policies.push(region_cook::BATCH_POLICY);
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
    let runs_at = column("draw_runs");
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
                        draw_runs: runs_at.and_then(number),
                    }));
                }
            }
            _ => {}
        }
    }
    println!(
        "run: {} events, {} records ever visible, {} policies",
        events.len(),
        records.len(),
        policies.len()
    );

    // The cook's inputs, as cookall sets them up.
    let l4ra = fs::read(l4ra_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    let scenery = scenery_groups::SceneryGroups::parse(&l4ra)?;
    // The animated parts' static copies, so the cook draws them as the
    // device's does (`world_anim`, item 31).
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

    // Each record once, cut under every policy.
    let targets = records.iter().copied().collect::<Vec<_>>();
    let next = AtomicUsize::new(0);
    let cuts = Mutex::new(HashMap::<usize, Vec<Cut>>::new());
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
                let mut per_policy = Vec::new();
                for policy in &policies {
                    let Ok(prepared) =
                        region_cook::prepare_retained_world_with(&sources.triangles, policy)
                    else {
                        failures.lock().unwrap().push(format!("{record}: prepare"));
                        continue;
                    };
                    let (light_error, faces) = light_error(&sources.triangles, policy);
                    per_policy.push(Cut {
                        draws: prepared
                            .batches
                            .iter()
                            .map(|batch| Draw {
                                center: batch.center,
                                radius: batch.radius,
                                backdrop: batch.backdrop,
                                triangles: batch.triangle_count,
                            })
                            .collect(),
                        light_error,
                        faces,
                    });
                }
                cuts.lock().unwrap().insert(record, per_policy);
            });
        }
    });
    let cuts = cuts.into_inner().unwrap();
    for failure in failures.into_inner().unwrap() {
        println!("  failed {failure}");
    }

    // The replay.
    let mut resident = BTreeSet::<usize>::new();
    let (mut pitch, mut distance) = (0.34f32, 11.0f32);
    let (mut fov_y, mut far) = (0.88f32, 300.0f32);
    let mut per_frame = vec![Vec::<(usize, usize)>::new(); policies.len()];
    let mut device_runs = Vec::<f32>::new();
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
                for (policy, frames) in per_frame.iter_mut().enumerate() {
                    let (mut draws, mut triangles) = (0usize, 0usize);
                    for record in &resident {
                        let Some(cut) = cuts.get(record).and_then(|cuts| cuts.get(policy)) else {
                            continue;
                        };
                        for draw in &cut.draws {
                            if visible(&camera, fov_y, far, draw) {
                                draws += 1;
                                triangles += draw.triangles;
                            }
                        }
                    }
                    frames.push((draws, triangles));
                }
                device_runs.extend(sample.draw_runs);
            }
        }
    }

    let frames = per_frame.first().map_or(0, Vec::len);
    let device = device_runs.iter().sum::<f32>() / device_runs.len().max(1) as f32;
    println!(
        "{frames} samples replayed; the device drew {device:.0} runs a frame (car, sky and lamps included)"
    );
    println!(
        "{:>20}  {:>8} {:>9} {:>6}  {:>7} {:>7} {:>7} {:>9} {:>9}  {:>6}",
        "policy", "batches", "tris", "t/b", "draws", "p50", "p95", "tris/fr", "tris/draw", "light"
    );
    let mut summary = BTreeMap::new();
    for (index, policy) in policies.iter().enumerate() {
        let (batches, triangles, error, faces) = cuts
            .values()
            .filter_map(|cuts| cuts.get(index))
            .fold((0usize, 0usize, 0.0f64, 0usize), |(b, t, e, f), cut| {
                (
                    b + cut.draws.len(),
                    t + cut.draws.iter().map(|draw| draw.triangles).sum::<usize>(),
                    e + cut.light_error,
                    f + cut.faces,
                )
            });
        let mut draws = per_frame[index].iter().map(|f| f.0).collect::<Vec<_>>();
        draws.sort_unstable();
        let mean_draws = draws.iter().sum::<usize>() as f64 / draws.len().max(1) as f64;
        let mean_tris = per_frame[index].iter().map(|f| f.1).sum::<usize>() as f64
            / per_frame[index].len().max(1) as f64;
        let percentile = |p: f64| {
            draws
                .get(((draws.len() as f64 - 1.0) * p) as usize)
                .copied()
        };
        println!(
            "{:>20}  {:>8} {:>9} {:>6.1}  {:>7.0} {:>7} {:>7} {:>9.0} {:>9.1}  {:>6.2}",
            format!(
                "{},{},{},{}/{},{}",
                policy.chunk_xy,
                policy.chunk_z,
                policy.light_bands,
                policy.faces_per_band,
                policy.cutout_chunk_xy,
                policy.cutout_chunk_z
            ),
            batches,
            triangles,
            triangles as f64 / batches.max(1) as f64,
            mean_draws,
            percentile(0.5).unwrap_or(0),
            percentile(0.95).unwrap_or(0),
            mean_tris,
            mean_tris / mean_draws.max(1.0),
            error / faces.max(1) as f64,
        );
        summary.insert(index, mean_draws);
    }
    println!(
        "batches and tris: over every record the run had visible; draws, p50, p95 and tris/fr: a frame; \
light: mean per-channel error of a face's baked light against its draw's colour, 0-255"
    );
    Ok(())
}
