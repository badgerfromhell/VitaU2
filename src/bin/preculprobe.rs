//! What the original's preculler hides from a camera (item 155, research note
//! N2), and how much of it a cooked batch can keep.
//!
//! `--census X Y Z` counts every placed instance of the bundle whose mask
//! hides the camera's cell, as N2c counts them (`n2_census_spec.json`: 8,957
//! at the underpass (-76.89, 125.85), 14,261 below the tunnel lamp (-1690.52,
//! 2230.69), none at the script's B4 camera).
//!
//! `--draws X Y Z` cooks the records around the camera as `cookall` does and,
//! of their batches within `--reach` (300 m, the view distance), counts the
//! triangles their instances' own masks hide, the batches and triangles a
//! batch's masks ANDed together still hide, and the draws a batch split by
//! mask would take.
//!
//! Usage:
//!   preculprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> --census X Y Z
//!   preculprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> --draws X Y Z [--reach 300]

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
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../original_barriers.rs"]
mod original_barriers;
#[path = "../preculler.rs"]
mod preculler;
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

use std::collections::BTreeSet;
use std::env;
use std::fs;

const USAGE: &str = "Usage: preculprobe <L4RA.BUN> <STREAML4RA.BUN> <game-root> \
(--census X Y Z | --draws X Y Z [--reach 300])";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 7 {
        return Err(USAGE.into());
    }
    let (l4ra_path, stream_path, game_root) = (&args[0], &args[1], &args[2]);
    let camera = [
        args[4].parse::<f32>()?,
        args[5].parse::<f32>()?,
        args[6].parse::<f32>()?,
    ];
    let reach = args
        .iter()
        .position(|arg| arg == "--reach")
        .and_then(|at| args.get(at + 1))
        .map(|value| value.parse::<f32>())
        .transpose()?
        .unwrap_or(300.0);
    let script = fs::read(format!("{game_root}/TRACKS/PrecullerBooBooScript.hoo"))?;
    let corrections = preculler::Corrections::parse(&script, "L4RA");
    let cell = preculler::view_cell(camera, &corrections);
    println!("camera {camera:?}: cell {cell:?}");
    let Some(cell) = cell else {
        return Ok(());
    };

    let l4ra = fs::read(l4ra_path)?;
    let directory = track_streamer::parse_track_streamer(&l4ra)?;
    match args[3].as_str() {
        "--census" => census(&directory, stream_path, cell),
        "--draws" => draws(
            &directory,
            &l4ra,
            stream_path,
            game_root,
            camera,
            cell,
            reach,
        ),
        _ => Err(USAGE.into()),
    }
}

/// Every placed instance whose own mask hides `cell`.
fn census(
    directory: &track_streamer::TrackStreamer,
    stream_path: &str,
    cell: u16,
) -> Result<(), Box<dyn std::error::Error>> {
    let stream = fs::read(stream_path)?;
    let (mut instances, mut hidden, mut masks) = (0usize, 0usize, 0usize);
    for record in directory.payload_records() {
        let Ok(bytes) = record.stream_slice(&stream) else {
            continue;
        };
        let Ok(containers) = world::scenery_container_count(bytes) else {
            continue;
        };
        for container in 0..containers {
            let section = world::inspect_section(bytes, container)?;
            masks += section.precull_masks.len() / preculler::MASK_BYTES;
            for instance in &section.instances {
                instances += 1;
                let Ok(index) = usize::try_from(instance.preculler_index) else {
                    continue;
                };
                let at = index * preculler::MASK_BYTES;
                if section
                    .precull_masks
                    .get(at..at + preculler::MASK_BYTES)
                    .is_some_and(|mask| preculler::hides(mask, cell))
                {
                    hidden += 1;
                }
            }
        }
    }
    println!("{instances} instances, {masks} masks: {hidden} hidden from cell {cell}");
    Ok(())
}

/// The batches around the camera, and what the masks hide of them.
fn draws(
    directory: &track_streamer::TrackStreamer,
    l4ra: &[u8],
    stream_path: &str,
    game_root: &str,
    camera: [f32; 3],
    cell: u16,
    reach: f32,
) -> Result<(), Box<dyn std::error::Error>> {
    let scenery = scenery_groups::SceneryGroups::parse(l4ra)?;
    let animation = world_anim::AnimatedCopies::from_scene(&world_anim::Scene::parse(l4ra)?);
    let residency_index = vita_residency::VitaResidencyIndex::build(directory, stream_path)?;
    let supplemental_index = vita_supplements::VitaSupplementIndex::build(directory, stream_path)?;
    let y0_bytes = region_cook::read_y0(directory, stream_path)?;
    let auxiliary = region_cook::read_auxiliary_banks(directory, stream_path)?;
    let (global, _) = region_cook::load_global_texture_packs(game_root);
    let auxiliary_inputs = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let global_inputs = global.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let routes = route_network::parse_route_network(&fs::read(format!(
        "{game_root}/TRACKS/ROUTESL4RA/RoutesFreeRoam.bin"
    ))?)?;
    let inputs = region_cook::PrepareInputs {
        directory,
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

    #[derive(Default)]
    struct Count {
        batches: usize,
        triangles: usize,
    }
    let (mut near, mut and_hidden, mut ideal_triangles) = (Count::default(), Count::default(), 0);
    let (mut split_batches, mut split_hidden) = (0usize, 0usize);
    for record in vita_residency::FIRST_PRIMARY_RECORD..=vita_residency::LAST_PRIMARY_RECORD {
        let Some(section) = residency_index.section(record) else {
            continue;
        };
        let (low, high) = section.bounds();
        let gap = |value: f32, low: f32, high: f32| (low - value).max(value - high).max(0.0);
        let distance = gap(camera[0], low[0], high[0]).hypot(gap(camera[1], low[1], high[1]));
        if distance > reach + 48.0 {
            continue;
        }
        let sources = match record_cook::record_sources(&inputs, record) {
            Ok(sources) => sources,
            Err(error) => {
                eprintln!("record {record}: {error}");
                continue;
            }
        };
        let masks = |index: usize| -> &[u8] {
            sources
                .region
                .sections
                .get(index)
                .map_or(&[][..], |section| section.precull_masks.as_slice())
        };
        let (prepared, order) = region_cook::prepare_retained_world_ordered(&sources.triangles)?;
        let (mut record_near, mut record_hidden) = (0usize, 0usize);
        for batch in &prepared.batches {
            if batch.backdrop {
                continue;
            }
            let offset = [
                batch.center[0] - camera[0],
                batch.center[1] - camera[1],
                batch.center[2] - camera[2],
            ];
            let distance = (offset[0] * offset[0] + offset[1] * offset[1] + offset[2] * offset[2])
                .sqrt()
                - batch.radius;
            if distance > reach {
                continue;
            }
            let buffer = if batch.texture.is_some() {
                &order.textured
            } else {
                &order.colored
            };
            let first = batch.vertex_offset / 3;
            let sources_of = &buffer[first..first + batch.triangle_count];
            let mut keys = BTreeSet::new();
            let mut hidden = 0usize;
            for &source in sources_of {
                let key = sources.triangles[source as usize].precull;
                keys.insert(key);
                if region_geometry::precull_mask(key, masks)
                    .is_some_and(|mask| preculler::hides(mask, cell))
                {
                    hidden += 1;
                }
            }
            near.batches += 1;
            near.triangles += batch.triangle_count;
            ideal_triangles += hidden;
            record_near += batch.triangle_count;
            if hidden == batch.triangle_count {
                and_hidden.batches += 1;
                and_hidden.triangles += hidden;
                record_hidden += hidden;
            }
            // Split by mask: one draw a distinct mask, hidden whole or not.
            split_batches += keys.len();
            split_hidden += keys
                .iter()
                .filter(|&&key| {
                    region_geometry::precull_mask(key, masks)
                        .is_some_and(|mask| preculler::hides(mask, cell))
                })
                .count();
        }
        if record_near > 0 {
            println!(
                "  record {record:>3} {:<6}: {record_near:>7} triangles near, {record_hidden:>7} in hidden batches",
                sources.region.sections.first().map_or(0, |s| s.section_number),
            );
        }
    }
    println!(
        "within {reach} m: {} batches, {} triangles; the instances' own masks hide {} triangles ({:.1}%)",
        near.batches,
        near.triangles,
        ideal_triangles,
        100.0 * ideal_triangles as f64 / near.triangles.max(1) as f64,
    );
    println!(
        "  a batch's ANDed mask hides {} batches ({:.1}%) and {} triangles ({:.1}%)",
        and_hidden.batches,
        100.0 * and_hidden.batches as f64 / near.batches.max(1) as f64,
        and_hidden.triangles,
        100.0 * and_hidden.triangles as f64 / near.triangles.max(1) as f64,
    );
    println!(
        "  split by mask: {split_batches} draws, {split_hidden} hidden, {} drawn",
        split_batches - split_hidden,
    );
    Ok(())
}
