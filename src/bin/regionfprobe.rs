//! What the cook sees of each of Street X's Region F records (N12): its
//! rectangle, the neighbours it may borrow a solid from, the supplements
//! that reach into it, and for every section the cook parsed the objects it
//! holds, the definitions and instances left without a solid.
//!
//! The question it answers: does a record of `L4RF` cook from everything the
//! original's reads give it (the shared solids of `X0` and `X50`, the
//! panoramas), and which records own which triangles.
//!
//! Usage:
//!   regionfprobe <L4RF.BUN> <STREAML4RF.BUN> <game-root> [--records A-B]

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
#[path = "../track_region.rs"]
mod track_region;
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

use std::env;
use std::fs;

const USAGE: &str = "Usage: regionfprobe <L4RF.BUN> <STREAML4RF.BUN> <game-root> [--records A-B]";

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 3 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let (bundle, stream, root) = (&args[0], &args[1], &args[2]);
    let mut range = None::<(usize, usize)>;
    if let Some(at) = args.iter().position(|arg| arg == "--records") {
        let value = args.get(at + 1).ok_or("--records needs A-B")?;
        let (a, b) = value.split_once('-').ok_or("--records needs A-B")?;
        range = Some((a.parse()?, b.parse()?));
    }
    let bytes = fs::read(bundle)?;
    let directory = track_streamer::parse_track_streamer(&bytes)?;
    let region = track_region::for_bundle(bundle);
    let scenery = scenery_groups::SceneryGroups::parse(&bytes)?;
    let scene = world_anim::Scene::parse(&bytes).unwrap_or_default();
    let animation = world_anim::AnimatedCopies::from_scene(&scene);
    let barriers = race_barriers::RaceBarriers::build(&bytes, Some(&scenery))?;
    let visible = drivable_sections::DrivableSections::parse(&bytes);
    let index = vita_residency::VitaResidencyIndex::build_range(
        &directory,
        stream,
        region.primary.clone(),
    )?;
    let supplemental = vita_supplements::VitaSupplementIndex::build(&directory, stream)?;
    let y0 = region_cook::read_y0(&directory, stream)?;
    let auxiliary = region_cook::read_auxiliary_banks(&directory, stream)?;
    let (global, _) = region_cook::load_global_texture_packs(root);
    let auxiliary_inputs = auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let global_inputs = global.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let routes = route_network::parse_route_network(&fs::read(format!(
        "{root}/{}/RoutesFreeRoam.bin",
        region.routes
    ))?)?;
    println!(
        "region {}: records {:?}, {} auxiliary banks, {} supplements",
        region.name,
        region.primary,
        auxiliary.len(),
        supplemental.len()
    );
    let inputs = region_cook::PrepareInputs {
        directory: &directory,
        residency_index: &index,
        supplemental_index: &supplemental,
        stream_path: stream,
        y0_bytes: &y0,
        auxiliary_tpk_bytes: &auxiliary_inputs,
        global_tpk_bytes: &global_inputs,
        routes: Some(&routes),
        scenery: Some(&scenery),
        animation: Some(&animation),
        barriers: Some(&barriers),
        visible: visible.as_ref(),
    };
    let (first, last) = range.unwrap_or((*region.primary.start(), *region.primary.end()));
    for record in first..=last {
        let Some(entry) = directory.record(record) else {
            continue;
        };
        let sources = match record_cook::record_sources(&inputs, record) {
            Ok(sources) => sources,
            Err(error) => {
                println!("rec {record:03} {}: FAILED {error}", entry.name);
                continue;
            }
        };
        println!(
            "rec {record:03} {:<4} section {:>4} rect ({:.0},{:.0})..({:.0},{:.0}) neighbours {:?} own {} resolve {} triangles {} (own {})",
            entry.name,
            entry.section_number,
            sources.rect.0[0].max(-9.9e9),
            sources.rect.0[1].max(-9.9e9),
            sources.rect.1[0].min(9.9e9),
            sources.rect.1[1].min(9.9e9),
            sources.neighbours,
            sources.own_sections,
            sources.resolve_sections,
            sources.triangles.len(),
            sources.primary_triangles
        );
        for supplement in &sources.supplements {
            println!(
                "    supplement record {} scenery {:?}",
                supplement.record_index, supplement.scenery_indices
            );
        }
        for (at, section) in sources.region.sections.iter().enumerate() {
            let role = if at < sources.own_sections {
                "own"
            } else if at < sources.resolve_sections {
                "neighbour"
            } else {
                "supplement"
            };
            println!(
                "    {role:<10} section {:>5} defs {:>4} objects {:>5} meshes {:>4} unresolved defs {} instances {}",
                section.section_number,
                section.definition_count,
                section.objects.len(),
                section.meshes.len(),
                section.unresolved_definitions.len(),
                section.unresolved_instances.len()
            );
            for (hash, name) in section.unresolved_definitions.iter().take(3) {
                println!("        unresolved def {hash:08X} {name}");
            }
            if at < sources.own_sections && !section.objects.is_empty() {
                // Where the section's objects stand, against the record's
                // rectangle (empty for the authored empty owners).
                let mut low = [f32::MAX; 2];
                let mut high = [f32::MIN; 2];
                for object in &section.objects {
                    for axis in 0..2 {
                        low[axis] = low[axis].min(object.position[axis]);
                        high[axis] = high[axis].max(object.position[axis]);
                    }
                }
                let (rect_low, rect_high) = sources.rect;
                let outside = |reach: f32| {
                    section
                        .objects
                        .iter()
                        .filter(|object| {
                            object.position[0] < rect_low[0] - reach
                                || object.position[0] > rect_high[0] + reach
                                || object.position[1] < rect_low[1] - reach
                                || object.position[1] > rect_high[1] + reach
                        })
                        .count()
                };
                println!(
                    "        objects span ({:.0},{:.0})..({:.0},{:.0}); outside the rectangle by 0/48/150/300 m: {}/{}/{}/{}",
                    low[0], low[1], high[0], high[1],
                    outside(0.0), outside(48.0), outside(150.0), outside(300.0)
                );
            }
        }
    }
    Ok(())
}
