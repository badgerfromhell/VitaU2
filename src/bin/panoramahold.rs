//! Which held records the original holds and draws from a point (item 90,
//! N5, `panorama_hold`): the drivable section holding the point, the held
//! records its request names (held while the car is there: the panoramas
//! and the far rows) and the scenes its own list names (drawn while the
//! camera is there).
//!
//! `--shops` asks it at every shop's door and exit, the Car Lot's among them:
//! the PC's screenshots from beside the Car Lot show the skyline with
//! its searchlights on one side and the cooling towers across the water on
//! the other. `--panoramas` lists each held record, its scenes and the
//! drivable sections that ask for it and draw it. `--far` cooks each far
//! row's record (`M42`'s towers, `C77`: a section past its letter's
//! collision rows whose objects are world, `0x5D5EB0`'s 999 rank) as the
//! device does (`record_cook::cook_held`) and gives its triangles, what it
//! takes once uploaded and its objects no primary record owned, which the
//! port drew nowhere before. `--cost` gives what the hold holds from each
//! point: every requested record, panorama or far row, its triangles and
//! bytes, and the totals; `--worst` the drivable sections whose requests
//! hold the most, which sizes the hold's budget. `--check` cooks every
//! primary record's sources and every far row's record and says whether
//! each far row's face is drawn in one place: what the primary records
//! leave out of their batches (and collide with), their own records draw,
//! with the objects no primary record owns, and the breakable props the
//! primary records move stay theirs.
//!
//! Usage:
//!   panoramahold <L4RA.BUN> <STREAML4RA.BUN> --at <x> <y> [<x> <y> ...]
//!   panoramahold <L4RA.BUN> <STREAML4RA.BUN> --shops <GLOBALB.BUN> <ROUTESL4RA dir>
//!   panoramahold <L4RA.BUN> <STREAML4RA.BUN> --panoramas
//!   panoramahold <L4RA.BUN> <STREAML4RA.BUN> --far
//!   panoramahold <L4RA.BUN> <STREAML4RA.BUN> --cost <x> <y> [<x> <y> ...]
//!   panoramahold <L4RA.BUN> <STREAML4RA.BUN> --worst
//!   panoramahold <L4RA.BUN> <STREAML4RA.BUN> --check
//!
//! The game's root, for the global texture packs, is the bundle's folder's
//! parent (`nfsu2/TRACKS/L4RA.BUN` gives `nfsu2`).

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
#[path = "../panorama_hold.rs"]
mod panorama_hold;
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
#[path = "../shops.rs"]
mod shops;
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

use drivable_sections::DrivableSections;
use panorama_hold::PanoramaHold;
use std::collections::BTreeMap;
use std::env;
use std::fs;

/// A section number as the directory names it: 199 is `A99`.
fn name(section: u16) -> String {
    if (100..2700).contains(&section) {
        let letter = (b'A' + (section / 100) as u8 - 1) as char;
        format!("{letter}{}", section % 100)
    } else {
        section.to_string()
    }
}

fn report(sections: &DrivableSections, hold: &PanoramaHold, label: &str, point: [f32; 2]) {
    let Some(section) = sections.at(point) else {
        println!(
            "{label} ({:.1}, {:.1}): in no drivable section",
            point[0], point[1]
        );
        return;
    };
    let held = hold
        .requested_by(sections, section)
        .into_iter()
        .map(|index| &hold.panoramas[index])
        .collect::<Vec<_>>();
    let list = sections.visible_from(section).unwrap_or_default();
    let drawn = held
        .iter()
        .flat_map(|panorama| panorama.scenes.iter().copied())
        .filter(|scene| list.contains(scene))
        .collect::<Vec<_>>();
    println!(
        "{label} ({:.1}, {:.1}): section {} ({}), list {} sections, request {}",
        point[0],
        point[1],
        section,
        name(section),
        list.len(),
        sections.requested(section).len(),
    );
    println!(
        "  held: {}",
        held.iter()
            .map(|panorama| format!("{} ({})", name(panorama.section), panorama.record))
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "  drawn from here: {}",
        drawn
            .iter()
            .map(|&scene| name(scene))
            .collect::<Vec<_>>()
            .join(", ")
    );
    println!(
        "  list: {}",
        list.iter()
            .map(|&scene| name(scene))
            .collect::<Vec<_>>()
            .join(" ")
    );
}

/// What a texture takes once uploaded (`cookall`'s measure): the block
/// formats as they are, a paletted one as its indices and its palette.
fn uploaded_bytes(format: world_tpk::WorldTexFormat, width: u16, height: u16) -> usize {
    let texels = usize::from(width) * usize::from(height);
    match format {
        world_tpk::WorldTexFormat::Dxt1 => texels / 2,
        world_tpk::WorldTexFormat::Dxt3 | world_tpk::WorldTexFormat::Dxt5 => texels,
        world_tpk::WorldTexFormat::P8 => texels + 1024,
        world_tpk::WorldTexFormat::Unknown(_) => texels * 4,
    }
}

/// One held record's cost: its triangles, its vertex buffers, the textures
/// it uploads itself (`Local`) and the region's it binds (`Shared`, `Bank`,
/// which the texture cache holds once for every record), and its batches
/// by pass.
#[derive(Clone, Copy, Default)]
struct Cost {
    triangles: usize,
    vertex_bytes: usize,
    local_texture_bytes: usize,
    shared_texture_bytes: usize,
    batches: usize,
    cutout: usize,
    blend: usize,
}

impl Cost {
    fn of(cooked: &record_cook::CookedRecord) -> Self {
        let mut cost = Cost {
            triangles: cooked.render_triangle_count,
            vertex_bytes: cooked.gpu_vertex_bytes(),
            batches: cooked.retained.batches.len(),
            ..Default::default()
        };
        for reference in &cooked.texture_refs {
            let bytes = uploaded_bytes(reference.format, reference.width, reference.height);
            if reference.tier == record_cook::TextureTier::Local {
                cost.local_texture_bytes += bytes;
            } else {
                cost.shared_texture_bytes += bytes;
            }
        }
        for batch in &cooked.retained.batches {
            if batch.alpha_mode == world_semantics::WorldAlphaMode::Cutout as u8 {
                cost.cutout += 1;
            } else if batch.alpha_mode == world_semantics::WorldAlphaMode::Blend as u8 {
                cost.blend += 1;
            }
        }
        cost
    }

    fn add(&mut self, other: Cost) {
        self.triangles += other.triangles;
        self.vertex_bytes += other.vertex_bytes;
        self.local_texture_bytes += other.local_texture_bytes;
        self.shared_texture_bytes += other.shared_texture_bytes;
        self.batches += other.batches;
        self.cutout += other.cutout;
        self.blend += other.blend;
    }

    /// What it takes of the hold's budget: vertices and its own textures.
    fn held_bytes(&self) -> usize {
        self.vertex_bytes + self.local_texture_bytes
    }
}

/// A far row's objects ([`Sources::census`]).
#[derive(Clone, Copy, Default)]
struct Census {
    placed: usize,
    unowned: usize,
    /// At most: the meshes' whole of the drawn ones.
    unowned_triangles: usize,
    unresolved: usize,
    min: [f32; 3],
    max: [f32; 3],
}

/// The cook's inputs, read once.
struct Sources {
    directory: track_streamer::TrackStreamer,
    stream: String,
    residency: vita_residency::VitaResidencyIndex,
    supplements: vita_supplements::VitaSupplementIndex,
    y0: Vec<u8>,
    auxiliary: Vec<Vec<u8>>,
    global: Vec<Vec<u8>>,
    scenery: scenery_groups::SceneryGroups,
    animation: world_anim::AnimatedCopies,
    barriers: race_barriers::RaceBarriers,
    visible: DrivableSections,
}

impl Sources {
    fn read(bundle_path: &str, stream: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let bundle = fs::read(bundle_path)?;
        let directory = track_streamer::parse_track_streamer(&bundle)?;
        let scenery = scenery_groups::SceneryGroups::parse(&bundle)?;
        let scene = world_anim::Scene::parse(&bundle).unwrap_or_default();
        let animation = world_anim::AnimatedCopies::from_scene(&scene);
        let barriers = race_barriers::RaceBarriers::build(&bundle, Some(&scenery))?;
        let visible = DrivableSections::parse(&bundle).ok_or("no visible sections")?;
        let region = track_region::for_bundle(bundle_path);
        let residency = vita_residency::VitaResidencyIndex::build_range(
            &directory,
            stream,
            region.primary.clone(),
        )?;
        let supplements = vita_supplements::VitaSupplementIndex::build(&directory, stream)?;
        let y0 = region_cook::read_y0(&directory, stream)?;
        let auxiliary = region_cook::read_auxiliary_banks(&directory, stream)?;
        let root = std::path::Path::new(bundle_path)
            .parent()
            .and_then(|tracks| tracks.parent())
            .map(|root| root.to_string_lossy().into_owned())
            .unwrap_or_else(|| ".".to_string());
        let (global, _) = region_cook::load_global_texture_packs(&root);
        Ok(Self {
            directory,
            stream: stream.to_string(),
            residency,
            supplements,
            y0,
            auxiliary,
            global,
            scenery,
            animation,
            barriers,
            visible,
        })
    }

    /// Cooks a held record as the device does.
    fn cook(&self, record: usize) -> Result<record_cook::CookedRecord, String> {
        let auxiliary = self.auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let global = self.global.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let inputs = region_cook::PrepareInputs {
            directory: &self.directory,
            residency_index: &self.residency,
            supplemental_index: &self.supplements,
            stream_path: &self.stream,
            y0_bytes: &self.y0,
            auxiliary_tpk_bytes: &auxiliary,
            global_tpk_bytes: &global,
            routes: None,
            scenery: Some(&self.scenery),
            animation: Some(&self.animation),
            barriers: Some(&self.barriers),
            visible: Some(&self.visible),
        };
        record_cook::cook_held(&inputs, record, record_cook::CookedBy::Pc)
    }

    /// A far row's placed world objects: how many, how many no primary
    /// record owns (no world section's rectangle holds the centre of their
    /// bounds or touches them, so no primary cook took them), how many its
    /// own record cannot resolve a solid for (from its own containers and
    /// the region's banks, as `cook_held` builds it), and the box round
    /// them.
    fn census(&self, record: usize) -> Result<Census, String> {
        let entry = self
            .directory
            .record(record)
            .ok_or_else(|| format!("record {record} missing"))?;
        let bytes = vita_stream::read_stream_record(&self.stream, entry)?;
        let count = world::scenery_container_count(&bytes).unwrap_or(0);
        let mut census = Census {
            min: [f32::MAX; 3],
            max: [f32::MIN; 3],
            ..Default::default()
        };
        for index in 0..count {
            let Ok(section) = world::inspect_section(&bytes, index) else {
                continue;
            };
            let Ok(scene) = u16::try_from(section.section_number) else {
                continue;
            };
            if !drivable_sections::is_far_row(scene, self.visible.offset) {
                continue;
            }
            for instance in &section.instances {
                let Some(definition) = section.scenery_defs.get(instance.info_index as usize)
                else {
                    continue;
                };
                if !world_semantics::is_local_world_object(&definition.name) {
                    continue;
                }
                let Some(bounds) =
                    world_semantics::bounds_xy(instance.bounds_min, instance.bounds_max)
                else {
                    continue;
                };
                census.placed += 1;
                for axis in 0..3 {
                    census.min[axis] = census.min[axis].min(instance.bounds_min[axis]);
                    census.max[axis] = census.max[axis].max(instance.bounds_max[axis]);
                }
                let centre = [
                    (bounds.0[0] + bounds.1[0]) * 0.5,
                    (bounds.0[1] + bounds.1[1]) * 0.5,
                ];
                let owned = self.residency.target_record_at_position(centre).is_some()
                    || self.residency.records().any(|primary| {
                        self.residency.section(primary).is_some_and(|section| {
                            world_semantics::bounds_intersect(section.bounds(), bounds)
                        })
                    });
                if !owned {
                    census.unowned += 1;
                }
            }
        }
        let inputs = (0..count)
            .map(|index| (&bytes[..], index))
            .collect::<Vec<_>>();
        let auxiliary = self.auxiliary.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let global = self.global.iter().map(Vec::as_slice).collect::<Vec<_>>();
        let region = world_region::build_world_region_with_global_textures(
            &inputs, &self.y0, &auxiliary, &global,
        )
        .map_err(|error| error.to_string())?;
        for section in &region.sections {
            let far = u16::try_from(section.section_number)
                .is_ok_and(|scene| drivable_sections::is_far_row(scene, self.visible.offset));
            if !far {
                continue;
            }
            census.unresolved += section
                .unresolved_instances
                .iter()
                .filter(|(name, _)| world_semantics::is_local_world_object(name))
                .count();
            // The faces of the drawn objects no primary record owned, at
            // most: their meshes' whole.
            for object in &section.objects {
                if !world_semantics::is_local_world_object(&object.scenery_name)
                    || !world::original_player_view_draws(object.flags)
                {
                    continue;
                }
                let Some(bounds) = world_semantics::bounds_xy(object.bounds_min, object.bounds_max)
                else {
                    continue;
                };
                let centre = [
                    (bounds.0[0] + bounds.1[0]) * 0.5,
                    (bounds.0[1] + bounds.1[1]) * 0.5,
                ];
                let owned = self.residency.target_record_at_position(centre).is_some()
                    || self.residency.records().any(|primary| {
                        self.residency.section(primary).is_some_and(|section| {
                            world_semantics::bounds_intersect(section.bounds(), bounds)
                        })
                    });
                if !owned {
                    census.unowned_triangles +=
                        section.meshes.get(object.mesh_index).map_or(0, |mesh| {
                            mesh.materials
                                .iter()
                                .map(|material| material.index_count / 3)
                                .sum::<usize>()
                        });
                }
            }
        }
        Ok(census)
    }

    fn hold(&self) -> PanoramaHold {
        PanoramaHold::new(
            self.supplements
                .held(Some(&self.visible))
                .iter()
                .map(|held| (held.record_index, held.section_number, held.scenes.clone())),
        )
    }

    /// Whether a held record is a far row's (not a panorama's).
    fn is_far(&self, record: usize) -> bool {
        self.supplements.panorama(record).is_none()
    }
}

fn kib(bytes: usize) -> usize {
    bytes.div_ceil(1024)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().skip(1).collect();
    let usage = "Usage: panoramahold <L4RA.BUN> <STREAML4RA.BUN> \
                 (--at <x> <y> ... | --shops <GLOBALB.BUN> <ROUTES dir> | --panoramas | --far \
                 | --cost <x> <y> ... | --worst | --check)";
    if args.len() < 3 {
        return Err(usage.into());
    }
    let bundle = fs::read(&args[0])?;
    let directory = track_streamer::parse_track_streamer(&bundle)?;
    let sections = DrivableSections::parse(&bundle).ok_or("no visible sections")?;
    let supplements = vita_supplements::VitaSupplementIndex::build(&directory, &args[1])?;
    let hold = PanoramaHold::new(
        supplements
            .held(Some(&sections))
            .iter()
            .map(|held| (held.record_index, held.section_number, held.scenes.clone())),
    );
    match args[2].as_str() {
        "--at" => {
            for pair in args[3..].chunks(2) {
                let [x, y] = pair else {
                    return Err(usage.into());
                };
                report(&sections, &hold, "point", [x.parse()?, y.parse()?]);
            }
        }
        "--shops" => {
            let globalb = fs::read(args.get(3).ok_or(usage)?)?;
            let routes = args.get(4).ok_or(usage)?;
            let zones = shops::parse_zones(&fs::read(format!("{routes}/PathsFreeRoam.bin"))?);
            let markers =
                shops::parse_markers(&fs::read(format!("{routes}/TrackPosMarkersFreeRoam.bin"))?);
            for entrance in shops::entrances(&shops::parse_shops(&globalb), &zones, &markers) {
                let label = format!("{} {:?} door", entrance.shop.name, entrance.shop.kind);
                report(&sections, &hold, &label, entrance.zone.centre);
                if let Some(exit) = entrance.exit {
                    println!(
                        "  exit ({:.1}, {:.1}, {:.1}) heading {:.4} rad",
                        exit.position[0], exit.position[1], exit.position[2], exit.heading
                    );
                    report(
                        &sections,
                        &hold,
                        "  exit",
                        [exit.position[0], exit.position[1]],
                    );
                }
            }
        }
        "--panoramas" => {
            for (index, panorama) in hold.panoramas.iter().enumerate() {
                let drawing = sections
                    .visible
                    .iter()
                    .filter(|(_, list)| panorama.scenes.iter().any(|scene| list.contains(scene)))
                    .map(|(section, _)| *section)
                    .collect::<Vec<_>>();
                let asking = sections
                    .visible
                    .iter()
                    .map(|(section, _)| *section)
                    .filter(|&section| hold.requested_by(&sections, section).contains(&index))
                    .collect::<Vec<_>>();
                println!(
                    "{} (record {}) {} scenes {:?}: drawn from {} sections, held from {}",
                    name(panorama.section),
                    panorama.record,
                    if supplements.panorama(panorama.record).is_some() {
                        "panorama"
                    } else {
                        "far row"
                    },
                    panorama.scenes,
                    drawing.len(),
                    asking.len(),
                );
                println!(
                    "  drawn from {}",
                    drawing
                        .iter()
                        .map(|&section| name(section))
                        .collect::<Vec<_>>()
                        .join(" ")
                );
            }
        }
        "--far" => {
            let sources = Sources::read(&args[0], &args[1])?;
            let mut total = Cost::default();
            let (mut records, mut placed_total, mut unowned_total, mut unresolved_total) =
                (0usize, 0usize, 0usize, 0usize);
            let mut unowned_triangles = 0usize;
            for held in sources.supplements.held(Some(&sources.visible)) {
                if !sources.is_far(held.record_index) {
                    continue;
                }
                let cooked = sources.cook(held.record_index)?;
                let cost = Cost::of(&cooked);
                let census = sources.census(held.record_index)?;
                let drawing = sections
                    .visible
                    .iter()
                    .filter(|(_, list)| held.scenes.iter().any(|scene| list.contains(scene)))
                    .count();
                println!(
                    "{} (record {}) scenes {:?}: {} objects ({} no primary record owns, at most {} tris; {} unresolved) in x {:.0}..{:.0} y {:.0}..{:.0} z {:.0}..{:.0}, {} tris, {} batches ({} cutout, {} blend), vertices {} KiB, own textures {} KiB, the region's {} KiB, drawn from {} sections",
                    held.name,
                    held.record_index,
                    held.scenes,
                    census.placed,
                    census.unowned,
                    census.unowned_triangles,
                    census.unresolved,
                    census.min[0],
                    census.max[0],
                    census.min[1],
                    census.max[1],
                    census.min[2],
                    census.max[2],
                    cost.triangles,
                    cost.batches,
                    cost.cutout,
                    cost.blend,
                    kib(cost.vertex_bytes),
                    kib(cost.local_texture_bytes),
                    kib(cost.shared_texture_bytes),
                    drawing,
                );
                total.add(cost);
                records += 1;
                placed_total += census.placed;
                unowned_total += census.unowned;
                unresolved_total += census.unresolved;
                unowned_triangles += census.unowned_triangles;
            }
            println!(
                "far rows: {records} records, {placed_total} objects ({unowned_total} no primary record owns, at most {unowned_triangles} tris; {unresolved_total} unresolved), {} tris, {} batches ({} cutout, {} blend), vertices {} KiB, own textures {} KiB, the region's {} KiB",
                total.triangles,
                total.batches,
                total.cutout,
                total.blend,
                kib(total.vertex_bytes),
                kib(total.local_texture_bytes),
                kib(total.shared_texture_bytes),
            );
        }
        "--cost" => {
            let sources = Sources::read(&args[0], &args[1])?;
            let hold = sources.hold();
            let mut cooked = BTreeMap::<usize, Cost>::new();
            for pair in args[3..].chunks(2) {
                let [x, y] = pair else {
                    return Err(usage.into());
                };
                let point = [x.parse::<f32>()?, y.parse::<f32>()?];
                let Some(section) = sections.at(point) else {
                    println!("({:.1}, {:.1}): in no drivable section", point[0], point[1]);
                    continue;
                };
                let list = sections.visible_from(section).unwrap_or_default();
                println!(
                    "({:.1}, {:.1}): section {} ({})",
                    point[0],
                    point[1],
                    section,
                    name(section)
                );
                let mut held = [Cost::default(); 2];
                let mut drawn = [Cost::default(); 2];
                let mut counts = [[0usize; 2]; 2];
                for index in hold.requested_by(&sections, section) {
                    let record = &hold.panoramas[index];
                    let cost = match cooked.get(&record.record) {
                        Some(cost) => *cost,
                        None => {
                            let cost = Cost::of(&sources.cook(record.record)?);
                            cooked.insert(record.record, cost);
                            cost
                        }
                    };
                    let kind = usize::from(sources.is_far(record.record));
                    let shown = record.scenes.iter().any(|scene| list.contains(scene));
                    println!(
                        "  {} {} (record {}): {} tris, vertices {} KiB, own textures {} KiB, the region's {} KiB{}",
                        if kind == 1 { "far row " } else { "panorama" },
                        name(record.section),
                        record.record,
                        cost.triangles,
                        kib(cost.vertex_bytes),
                        kib(cost.local_texture_bytes),
                        kib(cost.shared_texture_bytes),
                        if shown { ", drawn from here" } else { "" },
                    );
                    held[kind].add(cost);
                    counts[kind][0] += 1;
                    if shown {
                        drawn[kind].add(cost);
                        counts[kind][1] += 1;
                    }
                }
                for (kind, label) in [(0usize, "panoramas"), (1, "far rows")] {
                    println!(
                        "  {label}: held {} ({} tris, {} KiB of the hold: vertices {} KiB, own textures {} KiB; the region's textures {} KiB), drawn {} ({} tris)",
                        counts[kind][0],
                        held[kind].triangles,
                        kib(held[kind].held_bytes()),
                        kib(held[kind].vertex_bytes),
                        kib(held[kind].local_texture_bytes),
                        kib(held[kind].shared_texture_bytes),
                        counts[kind][1],
                        drawn[kind].triangles,
                    );
                }
                let mut all = held[0];
                all.add(held[1]);
                println!(
                    "  held all: {} tris, {} KiB of the hold",
                    all.triangles,
                    kib(all.held_bytes())
                );
            }
        }
        "--worst" => {
            let sources = Sources::read(&args[0], &args[1])?;
            let hold = sources.hold();
            let costs = hold
                .panoramas
                .iter()
                .map(|record| Ok((record.record, Cost::of(&sources.cook(record.record)?))))
                .collect::<Result<BTreeMap<usize, Cost>, String>>()?;
            let mut rows = sections
                .visible
                .iter()
                .map(|(section, _)| {
                    let mut held = [Cost::default(); 2];
                    for index in hold.requested_by(&sections, *section) {
                        let record = hold.panoramas[index].record;
                        held[usize::from(sources.is_far(record))].add(costs[&record]);
                    }
                    (*section, held)
                })
                .collect::<Vec<_>>();
            rows.sort_by_key(|(_, held)| {
                std::cmp::Reverse(held[0].held_bytes() + held[1].held_bytes())
            });
            for (section, held) in rows.iter().take(8) {
                println!(
                    "section {} ({}): {} KiB of the hold, panoramas {} KiB {} tris, far rows {} KiB {} tris; the region's textures {} KiB",
                    section,
                    name(*section),
                    kib(held[0].held_bytes() + held[1].held_bytes()),
                    kib(held[0].held_bytes()),
                    held[0].triangles,
                    kib(held[1].held_bytes()),
                    held[1].triangles,
                    kib(held[0].shared_texture_bytes + held[1].shared_texture_bytes),
                );
            }
            let mean = rows
                .iter()
                .map(|(_, held)| held[0].held_bytes() + held[1].held_bytes())
                .sum::<usize>()
                / rows.len().max(1);
            // At most, every texture a held record binds uploaded by it.
            let (most_section, most) = rows
                .iter()
                .map(|(section, held)| {
                    (
                        *section,
                        held.iter()
                            .map(|cost| cost.held_bytes() + cost.shared_texture_bytes)
                            .sum::<usize>(),
                    )
                })
                .max_by_key(|(_, bytes)| *bytes)
                .unwrap_or_default();
            println!(
                "{} drivable sections, mean {} KiB of the hold; at most {} KiB with the region's textures, section {} ({})",
                rows.len(),
                kib(mean),
                kib(most),
                most_section,
                name(most_section)
            );
        }
        "--check" => {
            // Every far row's faces in exactly one place: the primary
            // records' cooks leave out of their batches what the held
            // records' cooks draw, scene by scene; the held ones carry more
            // only by the objects no primary record owns.
            let sources = Sources::read(&args[0], &args[1])?;
            let auxiliary = sources
                .auxiliary
                .iter()
                .map(Vec::as_slice)
                .collect::<Vec<_>>();
            let global = sources.global.iter().map(Vec::as_slice).collect::<Vec<_>>();
            let inputs = region_cook::PrepareInputs {
                directory: &sources.directory,
                residency_index: &sources.residency,
                supplemental_index: &sources.supplements,
                stream_path: &sources.stream,
                y0_bytes: &sources.y0,
                auxiliary_tpk_bytes: &auxiliary,
                global_tpk_bytes: &global,
                routes: None,
                scenery: Some(&sources.scenery),
                animation: Some(&sources.animation),
                barriers: Some(&sources.barriers),
                visible: Some(&sources.visible),
            };
            let mut owned = BTreeMap::<u16, (usize, usize)>::new();
            for primary in sources.residency.records().collect::<Vec<_>>() {
                let primary_sources = record_cook::record_sources(&inputs, primary)?;
                for triangle in primary_sources
                    .triangles
                    .iter()
                    .filter(|triangle| triangle.section != 0)
                {
                    let entry = owned.entry(triangle.section).or_default();
                    if triangle.prop.is_some() || triangle.anim_part.is_some() {
                        entry.1 += 1;
                    } else {
                        entry.0 += 1;
                    }
                }
            }
            let mut held = BTreeMap::<u16, usize>::new();
            let mut unowned = 0usize;
            for record in sources.supplements.held(Some(&sources.visible)) {
                if !sources.is_far(record.record_index) {
                    continue;
                }
                unowned += sources.census(record.record_index)?.unowned_triangles;
                let cooked = sources.cook(record.record_index)?;
                for batch in &cooked.retained.batches {
                    *held.entry(batch.section).or_default() += batch.triangle_count;
                }
            }
            let scenes = owned
                .keys()
                .chain(held.keys())
                .copied()
                .collect::<std::collections::BTreeSet<_>>();
            let (mut owned_total, mut held_total, mut dynamic_total) = (0usize, 0usize, 0usize);
            for scene in scenes {
                let (faces, dynamic) = owned.get(&scene).copied().unwrap_or_default();
                let drawn = held.get(&scene).copied().unwrap_or_default();
                owned_total += faces;
                held_total += drawn;
                dynamic_total += dynamic;
                if faces != drawn || dynamic > 0 {
                    println!(
                        "{}: primary records collide with {} and leave them to it, keep {} moving, its own record draws {}",
                        name(scene),
                        faces,
                        dynamic,
                        drawn
                    );
                }
            }
            println!(
                "far rows: the primary records leave {owned_total} faces, keep {dynamic_total} moving; their own records draw {held_total}, the objects no primary record owns {unowned}: {}",
                if held_total == owned_total + unowned {
                    "every face in one place"
                } else {
                    "MISMATCH"
                }
            );
            // Where the far rows' breakable props are spawned from.
            for record in &sources.directory.records {
                let Ok(bytes) = vita_stream::read_stream_record(&sources.stream, record) else {
                    continue;
                };
                for (pack, spawner) in smokeables::parse_spawners(&bytes) {
                    let Some(entry) = sources
                        .scenery
                        .overrides
                        .get(spawner.override_index as usize)
                    else {
                        continue;
                    };
                    if drivable_sections::is_far_row(entry.section, sources.visible.offset) {
                        println!(
                            "  breakable in {} instance {} spawned from {}'s pack {} at ({:.1}, {:.1}, {:.1})",
                            name(entry.section),
                            entry.instance,
                            record.name,
                            pack,
                            spawner.matrix[3][0],
                            spawner.matrix[3][1],
                            spawner.matrix[3][2],
                        );
                    }
                }
            }
        }
        _ => return Err(usage.into()),
    }
    Ok(())
}
