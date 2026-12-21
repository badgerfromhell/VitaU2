//! What does lighting every world draw per vertex cost a frame along a real
//! run? (Item 60's rest, `world_lit`.)
//!
//! Cooks every record a run had visible, in memory, as `cullreplay` does,
//! and replays the main view: at every sample the records whose visuals
//! were resident, the chase camera where the car was, and the batches its
//! cone sees (a backdrop of section 0 always, the animated parts at their
//! rest). Each seen textured batch is put under the program it now draws
//! through (`world_lit::program_for`): the opaque world (per vertex since
//! item 62's A3), and the draws that took one colour a batch until item
//! 60's rest: the standing props, the animated parts, the backdrop, the
//! alpha-tested cutouts, the translucent (blend 1) materials and the added
//! glows (blend 2). Prints, a frame, each class's draws and
//! vertices, the light stream they now read (4 bytes a vertex), and the
//! draws whose blend goes (opaque props, parts and backdrop, and the
//! cutouts, blend 0 as the original's).
//!
//! The draws a frame do not change: the same batches, one program each.
//! The cook's luma bands, which split a cell's cutouts up to six ways for
//! their one colour, buy nothing once the cutouts read their vertices; the
//! cutout draws a frame with one band a cell (`light_bands` 1, the same
//! cook otherwise) say what dropping them would save.
//! The mirror and the reflection cube are left out; the held panorama
//! records are not in a run's record events.
//!
//! Writes nothing.
//!
//! Usage:
//!   litreplay <runlog.csv> <L4RA.BUN> <STREAML4RA.BUN> <game-root>
//!             [--jobs N] [--from S] [--to S] [--normal]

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
#[path = "../world_lit.rs"]
mod world_lit;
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

use std::collections::{BTreeSet, HashMap};
use std::env;
use std::fs;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Mutex;
use vecmath::{cross, normalize};

const USAGE: &str = "Usage: litreplay <runlog.csv> <L4RA.BUN> <STREAML4RA.BUN> <game-root> \
                     [--jobs N] [--from S] [--to S] [--normal]";

// The runtime's view, as `main.rs` has it.
const SCREEN_W: f32 = 960.0;
const SCREEN_H: f32 = 544.0;
const CAMERA_NEAR: f32 = 0.35;
/// `car_ground_offset` for the 240SX, near enough for a camera.
const CAR_GROUND_OFFSET: f32 = 0.3;

/// What each batch is, for the tally.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
enum Class {
    /// The opaque world, per vertex already (item 62, A3).
    World,
    /// Newly per vertex.
    Prop,
    AnimPart,
    Backdrop,
    Cutout,
    Translucent,
    Added,
    /// Its colour in its vertices already.
    Untextured,
}

impl Class {
    const ALL: [Class; 8] = [
        Class::World,
        Class::Prop,
        Class::AnimPart,
        Class::Backdrop,
        Class::Cutout,
        Class::Translucent,
        Class::Added,
        Class::Untextured,
    ];

    fn name(self) -> &'static str {
        match self {
            Class::World => "opaque world (per vertex before)",
            Class::Prop => "props",
            Class::AnimPart => "animated parts",
            Class::Backdrop => "backdrop",
            Class::Cutout => "cutouts (blend 0, test 1)",
            Class::Translucent => "translucent (blend 1)",
            Class::Added => "added glows (blend 2)",
            Class::Untextured => "untextured",
        }
    }

    fn newly_lit(self) -> bool {
        matches!(
            self,
            Class::Prop
                | Class::AnimPart
                | Class::Backdrop
                | Class::Cutout
                | Class::Translucent
                | Class::Added
        )
    }
}

/// A batch as the tally reads it.
#[derive(Clone)]
struct Batch {
    center: [f32; 3],
    radius: f32,
    backdrop: bool,
    section: u16,
    lod: u8,
    class: Class,
    program: Option<world_lit::LitProgram>,
    vertices: usize,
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

fn classify(
    batch: &region_cook::RetainedBatch,
    hashes: &[u32],
) -> (Class, Option<world_lit::LitProgram>) {
    let translucent = batch
        .texture
        .and_then(|slot| hashes.get(slot))
        .is_some_and(|&hash| world_semantics::translucent_texture(hash));
    let program = world_lit::program_for(batch, translucent);
    let class = match program {
        None => Class::Untextured,
        Some(world_lit::LitProgram::Added) => Class::Added,
        Some(_) if batch.backdrop => Class::Backdrop,
        Some(_) if batch.anim_part.is_some() => Class::AnimPart,
        Some(_) if batch.prop.is_some() => Class::Prop,
        Some(world_lit::LitProgram::Opaque) => Class::World,
        Some(world_lit::LitProgram::Cutout) => Class::Cutout,
        Some(world_lit::LitProgram::Translucent) => Class::Translucent,
    };
    (class, program)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 4 {
        return Err(USAGE.into());
    }
    let (runlog, l4ra_path, stream_path, game_root) = (&args[0], &args[1], &args[2], &args[3]);
    let mut jobs = 8usize;
    let (mut from, mut to) = (f32::NEG_INFINITY, f32::INFINITY);
    let mut world_high = true;
    let mut rest = args[4..].iter();
    while let Some(arg) = rest.next() {
        let mut value = || rest.next().ok_or_else(|| format!("{arg} wants a value"));
        match arg.as_str() {
            "--jobs" => jobs = value()?.parse()?,
            "--from" => from = value()?.parse()?,
            "--to" => to = value()?.parse()?,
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

    // Each record once, batched as the cook does, each batch classed.
    let targets = records.iter().copied().collect::<Vec<_>>();
    let next = AtomicUsize::new(0);
    let cooked = Mutex::new(HashMap::<usize, (Vec<Batch>, Vec<Batch>)>::new());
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
                // The slots are the region's, uncompacted.
                let hashes = sources
                    .region
                    .textures
                    .iter()
                    .map(|texture| texture.hash)
                    .collect::<Vec<_>>();
                let classed = |batches: &[region_cook::RetainedBatch]| {
                    batches
                        .iter()
                        .map(|batch| {
                            let (class, program) = classify(batch, &hashes);
                            Batch {
                                center: batch.center,
                                radius: batch.radius,
                                backdrop: batch.backdrop,
                                section: batch.section,
                                lod: batch.lod,
                                class,
                                program,
                                vertices: batch.vertex_count,
                            }
                        })
                        .collect::<Vec<_>>()
                };
                let batches = classed(&prepared.batches);
                // One band a cell: only the cutouts' batches change.
                let unbanded = region_cook::prepare_retained_world_with(
                    &sources.triangles,
                    &region_cook::BatchPolicy {
                        light_bands: 1,
                        ..region_cook::BATCH_POLICY
                    },
                )
                .map(|prepared| {
                    classed(&prepared.batches)
                        .into_iter()
                        .filter(|batch| batch.class == Class::Cutout)
                        .collect::<Vec<_>>()
                })
                .unwrap_or_default();
                cooked.lock().unwrap().insert(record, (batches, unbanded));
            });
        }
    });
    let cooked = cooked.into_inner().unwrap();
    for failure in failures.into_inner().unwrap() {
        println!("  failed {failure}");
    }

    // The replay.
    let mut resident = BTreeSet::<usize>::new();
    let (mut pitch, mut distance) = (0.34f32, 11.0f32);
    let (mut fov_y, mut far) = (0.88f32, 300.0f32);
    let mut frames = 0usize;
    let mut draws = HashMap::<Class, usize>::new();
    let mut vertices = HashMap::<Class, usize>::new();
    let mut unblended = 0usize;
    let mut worst_new_vertices = 0usize;
    let mut unbanded_cutouts = 0usize;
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
                let seen = |batch: &Batch| {
                    world_scene::lod_shown(batch.lod, world_high)
                        && if batch.backdrop {
                            batch.section == 0
                        } else {
                            cone.sees(batch.center, batch.radius)
                        }
                };
                unbanded_cutouts += resident
                    .iter()
                    .filter_map(|record| cooked.get(record))
                    .flat_map(|(_, unbanded)| unbanded)
                    .filter(|batch| seen(batch))
                    .count();
                let mut new_vertices = 0usize;
                for batch in resident
                    .iter()
                    .filter_map(|record| cooked.get(record))
                    .flat_map(|(batches, _)| batches)
                {
                    if !seen(batch) {
                        continue;
                    }
                    *draws.entry(batch.class).or_default() += 1;
                    *vertices.entry(batch.class).or_default() += batch.vertices;
                    if batch.class.newly_lit() {
                        new_vertices += batch.vertices;
                        // Drawn blended through vita2d's program before;
                        // now only the translucent and the added blend.
                        if !matches!(
                            batch.program,
                            Some(world_lit::LitProgram::Translucent | world_lit::LitProgram::Added)
                        ) {
                            unblended += 1;
                        }
                    }
                }
                worst_new_vertices = worst_new_vertices.max(new_vertices);
                frames += 1;
            }
        }
    }
    let per = |value: usize| value as f64 / frames.max(1) as f64;
    println!("{frames} frames of the main view");
    println!("class: draws a frame, vertices a frame");
    for class in Class::ALL {
        println!(
            "  {:<34} {:>7.1} {:>9.0}{}",
            class.name(),
            per(draws.get(&class).copied().unwrap_or(0)),
            per(vertices.get(&class).copied().unwrap_or(0)),
            if class.newly_lit() {
                "  newly per vertex"
            } else {
                ""
            }
        );
    }
    let new_draws: usize = Class::ALL
        .iter()
        .filter(|class| class.newly_lit())
        .map(|class| draws.get(class).copied().unwrap_or(0))
        .sum();
    let new_vertices: usize = Class::ALL
        .iter()
        .filter(|class| class.newly_lit())
        .map(|class| vertices.get(class).copied().unwrap_or(0))
        .sum();
    let all_vertices: usize = vertices.values().sum();
    println!(
        "newly per vertex: {:.1} draws and {:.0} vertices a frame ({:.1}% of the frame's), \
         {:.1} KiB of light stream a frame, worst frame {:.1} KiB; \
         {:.1} draws a frame no longer blended",
        per(new_draws),
        per(new_vertices),
        100.0 * new_vertices as f64 / all_vertices.max(1) as f64,
        per(new_vertices) * 4.0 / 1024.0,
        worst_new_vertices as f64 * 4.0 / 1024.0,
        per(unblended),
    );
    println!(
        "cutout draws a frame: {:.1} in the cook's bands, {:.1} with one band a cell",
        per(draws.get(&Class::Cutout).copied().unwrap_or(0)),
        per(unbanded_cutouts),
    );
    Ok(())
}
