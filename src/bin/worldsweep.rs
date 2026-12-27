//! Does what a region's cook holds, drawn by the port's rules, match what
//! the original's stream says about it? A sweep of one region, a question a
//! mode:
//!
//! - `textures`: every cooked record's textures found and decoded where the
//!   load looks for them (`record_cook::resolve_textures`), every pack entry
//!   the reader rejects, and every batch's pass and depth writing against
//!   its texture's own blend and alpha test bytes (`0x5BCC30`); the batches
//!   with no texture, by the solid that has them.
//! - `races`: for each track of the region, forward and backward, and for
//!   free roam at each stage: every instance of a switched scenery group
//!   (`0x34108`) the original stands (`0x578060`, `0x4888A0`) found in the
//!   cook under a tag that stands (`race_barriers`), and none standing that
//!   it hides; the track's collision polygons (`0x3412F`) that stand as
//!   walls; the light markers of the switched instances, whose flares
//!   `0x5D6570` spawns.
//! - `placed`: every lamp flare, light marker, car lamp and particle emitter
//!   of the stream against the cook's, by kind; the markers' solids whose
//!   flares are missing or doubled; the emitters whose definition or texture
//!   the load does not find.
//! - `twice`: the faces the cook holds more often than the stream places
//!   them, drawn over themselves.
//! - `polygons`: every polygon of the stream's collision (`0x34134`) against
//!   its record's cooked physics, by its flags, group and slope: what no car
//!   can meet.
//! - `barriers`: every run's standing barriers, the collision against what is
//!   drawn within three metres of it and the drawn against the collision.
//! - `moving`: every scroll row and flipbook of the region's files, the
//!   global packs' and the shops' sets', against those the boot takes.
//!
//! Reads an existing cook; writes nothing.
//!
//! Usage:
//!   worldsweep <textures|races|placed|twice|polygons|barriers|moving> <L4R?.BUN> <STREAML4R?.BUN> <game-root>
//!              <cooked-dir> <fingerprint-hex>

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../collision_source.rs"]
mod collision_source;
#[path = "../cook_driver.rs"]
mod cook_driver;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../drivable_sections.rs"]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../dyno_rollers.rs"]
mod dyno_rollers;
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
#[allow(dead_code)]
#[path = "../region_scenes.rs"]
mod region_scenes;
#[path = "../residency_policy.rs"]
mod residency_policy;
#[path = "../route_network.rs"]
mod route_network;
#[path = "../scenery_groups.rs"]
mod scenery_groups;
#[path = "../scenery_woosh.rs"]
mod scenery_woosh;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../texture_anim.rs"]
mod texture_anim;
#[path = "../texture_scroll.rs"]
mod texture_scroll;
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

use record_cook::Wants;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;

const USAGE: &str = "Usage: worldsweep <textures|races|placed|twice|polygons|barriers|moving> <L4R?.BUN> <STREAML4R?.BUN> <game-root> \
     <cooked-dir> <fingerprint-hex>";

type Error = Box<dyn std::error::Error>;

/// A triangle's key: its three corners' bits, whichever corner is first.
fn key(p: &[[f32; 3]; 3]) -> u64 {
    let mut corners = p.map(|c| c.map(|v| (v + 0.0).to_bits()));
    corners.sort_unstable();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for value in corners.iter().flatten() {
        hash = (hash ^ u64::from(*value)).wrapping_mul(0x0000_0100_0000_01b3);
        hash ^= hash >> 29;
    }
    hash
}

/// A region as the sweep takes it.
struct Region {
    bundle: Vec<u8>,
    stream: Vec<u8>,
    directory: track_streamer::TrackStreamer,
    files: cook_driver::CookedFiles,
    game: String,
}

impl Region {
    fn records(&self) -> impl Iterator<Item = (usize, record_cook::CookedRecord)> + '_ {
        (0..self.directory.records.len()).filter_map(|record| {
            let bytes = self.files.record(record)?;
            Some((
                record,
                record_cook::decode_record_wants(&bytes, self.files.fingerprint(), Wants::ALL)
                    .unwrap_or_else(|error| panic!("record {record}: {error}")),
            ))
        })
    }

    fn name(&self, record: usize) -> &str {
        self.directory
            .record(record)
            .map_or("?", |record| record.name.as_str())
    }
}

fn batch_points(record: &record_cook::CookedRecord, at: usize) -> Vec<[f32; 3]> {
    let batch = &record.retained.batches[at];
    let range = batch.vertex_offset..batch.vertex_offset + batch.vertex_count;
    if batch.texture.is_some() {
        record.retained.textured_vertices[range]
            .iter()
            .map(|v| [v.x, v.y, v.z])
            .collect()
    } else {
        record.retained.colored_vertices[range]
            .iter()
            .map(|v| [v.x, v.y, v.z])
            .collect()
    }
}

/// Every solid of the stream by its hash, the first record's.
fn solids(region: &Region) -> Result<HashMap<u32, world::SolidSummary>, Error> {
    let mut solids = HashMap::new();
    for record in region.directory.payload_records() {
        for solid in world::inspect_solids(record.stream_slice(&region.stream)?)? {
            solids.entry(solid.hash).or_insert(solid);
        }
    }
    Ok(solids)
}

fn textures(region: &Region) -> Result<(), Error> {
    let stream_path = env::args().nth(3).unwrap_or_default();
    let y0 = region_cook::read_y0(&region.directory, &stream_path)?;
    let banks = region_cook::read_auxiliary_banks(&region.directory, &stream_path)?;
    let (global, notes) = region_cook::load_global_texture_packs(&region.game);
    for note in notes {
        println!("global: {note}");
    }
    // Every pack's bytes for a hash, the load's own order first.
    let mut state = HashMap::<u32, (u8, u8, String)>::new();
    let mut rejected = BTreeMap::<String, usize>::new();
    let mut packs = 0;
    let mut note = |what: &str, bytes: &[u8], state: &mut HashMap<u32, (u8, u8, String)>| {
        let Ok(tpk) = world_tpk::parse_world_tpk(bytes) else {
            return;
        };
        packs += 1;
        for entry in &tpk.entries {
            state
                .entry(entry.hash)
                .or_insert((entry.blend, entry.alpha_test, entry.name.clone()));
        }
        for entry in &tpk.rejected {
            *rejected.entry(format!("{what}: {entry:?}")).or_default() += 1;
        }
    };
    note("Y0", &y0, &mut state);
    for bank in &banks {
        note("bank", bank, &mut state);
    }
    for bank in &global {
        note("global", bank, &mut state);
    }
    for record in region.directory.payload_records() {
        note(
            &record.name,
            record.stream_slice(&region.stream)?,
            &mut state,
        );
    }
    println!("{packs} packs, {} textures; rejected entries:", state.len());
    for (what, count) in &rejected {
        println!("  {count} {what}");
    }

    let banks = banks.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let global = global.iter().map(Vec::as_slice).collect::<Vec<_>>();
    let mut untextured = Vec::<(usize, u64, usize)>::new();
    let mut wrong = BTreeMap::<String, usize>::new();
    let (mut records, mut refs, mut bad, mut batches, mut tris) = (0, 0, 0, 0usize, 0usize);
    let mut passes = [0usize; 4];
    for (record, cooked) in region.records() {
        records += 1;
        refs += cooked.texture_refs.len();
        match record_cook::resolve_textures(&cooked, &y0, &banks, &global) {
            Err(error) => {
                bad += 1;
                println!("record {record} {}: {error}", region.name(record));
            }
            Ok(resolved) => {
                for (reference, texture) in cooked.texture_refs.iter().zip(&resolved) {
                    let Some(texture) = texture else { continue };
                    if texture.width != reference.width
                        || texture.height != reference.height
                        || texture.format != reference.format
                    {
                        println!(
                            "record {record}: {} is {}x{} {:?}, cooked as {}x{} {:?}",
                            reference.name,
                            texture.width,
                            texture.height,
                            texture.format,
                            reference.width,
                            reference.height,
                            reference.format
                        );
                    }
                }
            }
        }
        for (at, batch) in cooked.retained.batches.iter().enumerate() {
            batches += 1;
            tris += batch.triangle_count;
            let Some(slot) = batch.texture else {
                for corner in batch_points(&cooked, at).chunks_exact(3) {
                    untextured.push((
                        record,
                        key(&[corner[0], corner[1], corner[2]]),
                        usize::from(batch.alpha_mode),
                    ));
                }
                continue;
            };
            let Some(reference) = cooked.texture_refs.get(slot) else {
                *wrong
                    .entry(format!("record {record}: slot {slot} of no texture"))
                    .or_default() += batch.triangle_count;
                continue;
            };
            let Some((blend, test, name)) = state.get(&reference.hash) else {
                *wrong
                    .entry(format!("{} in no pack", reference.name))
                    .or_default() += batch.triangle_count;
                continue;
            };
            let pack = world_semantics::PackBlend {
                blend: *blend,
                alpha_test: *test,
            };
            let translucent = world_semantics::translucent_texture(reference.hash);
            if pack.alpha_mode() as u8 != batch.alpha_mode {
                *wrong
                    .entry(format!(
                        "{name}: blend {blend} test {test}, cooked for pass {}",
                        batch.alpha_mode
                    ))
                    .or_default() += batch.triangle_count;
            }
            if matches!(blend, 1 | 3 | 4) != translucent {
                *wrong
                    .entry(format!("{name}: blend {blend}, translucent {translucent}"))
                    .or_default() += batch.triangle_count;
            }
            passes[match blend {
                0 if *test == 1 => 1,
                0 => 0,
                2 => 3,
                _ => 2,
            }] += batch.triangle_count;
        }
    }
    println!(
        "{records} records, {refs} texture slots, {bad} records whose textures do not resolve\n\
         {batches} batches, {tris} triangles: opaque {}, alpha-tested {}, drawn over {}, added {}, \
         untextured {}",
        passes[0],
        passes[1],
        passes[2],
        passes[3],
        untextured.len()
    );
    println!("against the packs' bytes:");
    for (what, count) in &wrong {
        println!("  {count:6} {what}");
    }

    // Whose the untextured faces are.
    let mut owners = BTreeMap::<String, (usize, HashSet<usize>)>::new();
    let wanted = untextured
        .iter()
        .map(|&(record, key, pass)| (key, (record, pass)))
        .collect::<HashMap<_, _>>();
    let solids = solids(region)?;
    let mut found = HashSet::new();
    for record in region.directory.payload_records() {
        let bytes = record.stream_slice(&region.stream)?;
        for container in 0..world::scenery_container_count(bytes)? {
            let section = world::inspect_section(bytes, container)?;
            for placed in &section.instances {
                let Some(def) = section.scenery_defs.get(usize::from(placed.info_index)) else {
                    continue;
                };
                for hash in [def.solid_hash, def.normal_hash] {
                    let Some(solid) = solids.get(&hash) else {
                        continue;
                    };
                    for range in &solid.material_ranges {
                        if state.contains_key(&range.texture_hash) {
                            continue;
                        }
                        for corners in solid.index_data
                            [range.index_offset..range.index_offset + range.index_count]
                            .chunks_exact(3)
                        {
                            let p = [0, 1, 2].map(|k| {
                                world_scene::transform_scene_position(
                                    solid.vertex_data[usize::from(corners[k])].position,
                                    placed.position,
                                    placed.rotation,
                                )
                            });
                            let key = key(&p);
                            if let Some(&(owner, pass)) = wanted.get(&key) {
                                if found.insert(key) {
                                    let entry = owners
                                        .entry(format!(
                                            "{} material {:08X} pass {pass}",
                                            def.name, range.texture_hash
                                        ))
                                        .or_default();
                                    entry.0 += 1;
                                    entry.1.insert(owner);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    println!(
        "untextured faces: {} of {} found, by solid:",
        found.len(),
        wanted.len()
    );
    for (what, (count, records)) in &owners {
        let mut records = records
            .iter()
            .map(|&record| region.name(record).to_string())
            .collect::<Vec<_>>();
        records.sort();
        records.truncate(8);
        println!("  {count:6} {what} in {}", records.join(" "));
    }
    Ok(())
}

/// One instance of a switched group.
struct Member {
    section: u16,
    instance: usize,
    name: String,
    flags: u16,
    /// Its triangles as placed, and with its local X axis turned.
    keys: [Vec<u64>; 2],
    /// Its solid's light markers' types.
    markers: Vec<u32>,
    position: [f32; 3],
}

fn races(region: &Region) -> Result<(), Error> {
    let scenery = scenery_groups::SceneryGroups::parse(&region.bundle)?;
    let barriers = race_barriers::RaceBarriers::build(&region.bundle, Some(&scenery))?;
    let solids = solids(region)?;
    let mut marker_solids = HashMap::new();
    for record in region.directory.payload_records() {
        world_flares::parse_marker_solids(record.stream_slice(&region.stream)?, &mut marker_solids);
    }

    // The cook's switched faces, by the tag they stand under.
    let mut cooked = HashMap::<u64, Vec<u16>>::new();
    let mut walls = BTreeMap::<u16, usize>::new();
    for (_, record) in region.records() {
        for (at, batch) in record.retained.batches.iter().enumerate() {
            // The high meshes: a cook holds the normal ones beside them,
            // drawn in their place at the lower World Detail.
            if batch.lod == world_scene::LOD_NORMAL {
                continue;
            }
            for corner in batch_points(&record, at).chunks_exact(3) {
                cooked
                    .entry(key(&[corner[0], corner[1], corner[2]]))
                    .or_default()
                    .push(batch.barrier);
            }
        }
        for triangle in &record.physics {
            if triangle.barrier != 0 {
                *walls.entry(triangle.barrier).or_default() += 1;
            }
        }
    }

    // Every member, and every instance a backward race turns round.
    let mut member_of = HashMap::<(u16, u16), Vec<&str>>::new();
    for group in &scenery.groups {
        for (section, instance) in scenery.instances(&group.name) {
            member_of
                .entry((section, instance))
                .or_default()
                .push(group.name.as_str());
        }
    }
    let mut members = Vec::<Member>::new();
    let mut nowhere = BTreeMap::<String, usize>::new();
    for record in region.directory.payload_records() {
        let bytes = record.stream_slice(&region.stream)?;
        for container in 0..world::scenery_container_count(bytes)? {
            let section = world::inspect_section(bytes, container)?;
            let number = section.section_number as u16;
            for (index, placed) in section.instances.iter().enumerate() {
                let grouped = member_of.get(&(number, index as u16));
                if placed.flags & 0x20C == 0
                    && !grouped.is_some_and(|names| names.iter().any(|&n| n != "SMOKEABLE"))
                {
                    continue;
                }
                let Some(def) = section.scenery_defs.get(usize::from(placed.info_index)) else {
                    continue;
                };
                let Some(solid) = solids
                    .get(&def.solid_hash)
                    .or_else(|| solids.get(&def.normal_hash))
                else {
                    *nowhere.entry(def.name.clone()).or_default() += 1;
                    continue;
                };
                let mut turned = placed.rotation;
                turned[0] = turned[0].map(|axis| -axis);
                let keys = [placed.rotation, turned].map(|rotation| {
                    solid
                        .index_data
                        .chunks_exact(3)
                        .map(|corners| {
                            key(&[0, 1, 2].map(|k| {
                                world_scene::transform_scene_position(
                                    solid.vertex_data[usize::from(corners[k])].position,
                                    placed.position,
                                    rotation,
                                )
                            }))
                        })
                        .collect::<Vec<_>>()
                });
                members.push(Member {
                    section: number,
                    instance: index,
                    name: def.name.clone(),
                    flags: placed.flags,
                    keys,
                    markers: marker_solids
                        .get(&def.solid_hash)
                        .map(|solid| solid.markers.iter().map(|&(kind, _)| kind).collect())
                        .unwrap_or_default(),
                    position: placed.position,
                });
            }
        }
    }
    println!(
        "{} tracks, {} switched or turned instances; solids nowhere: {nowhere:?}",
        barriers.tracks.len(),
        members.len()
    );
    let mut runs = Vec::<(String, Vec<String>, bool)>::new();
    for &track in &barriers.tracks {
        for backward in [false, true] {
            runs.push((
                format!("{track} {}", if backward { "backward" } else { "forward" }),
                race_barriers::group_names(track).to_vec(),
                backward,
            ));
        }
    }
    if region.directory.records.len() > 100 {
        for stage in 0..=5 {
            for own in [false, true] {
                if own && stage > 0 {
                    continue;
                }
                runs.push((
                    format!("free roam stage {stage} own car {own}"),
                    race_barriers::setup_names(4000, false, stage, own, 1, 0),
                    false,
                ));
            }
        }
    }
    let mut missing_ever = BTreeMap::<String, (usize, String)>::new();
    let mut wrong_ever = BTreeMap::<String, (usize, String)>::new();
    let mut twice_ever = BTreeMap::<String, (usize, String)>::new();
    for (label, names, backward) in &runs {
        let on = barriers.on_names(names, *backward);
        let (mut expected, mut missing, mut wrong) = (0, 0, 0);
        // How often each face should stand: two groups place the same solid
        // on the same spot, so a hidden member's faces can stand as another's.
        let mut owed = HashMap::<u64, (usize, &str)>::new();
        let mut markers = BTreeMap::<u32, usize>::new();
        for member in &members {
            let grouped = member_of
                .get(&(member.section, member.instance as u16))
                .map_or(&[][..], Vec::as_slice);
            let mut flags = member.flags;
            if grouped
                .iter()
                .any(|name| names.iter().any(|wanted| wanted == name))
            {
                flags &= !0x10;
            }
            let hidden = flags & (0x12 | if *backward { 0x04 } else { 0x08 }) != 0;
            let turned = *backward && member.flags & 0x200 != 0;
            let stands = |keys: &[u64]| {
                keys.iter()
                    .filter(|key| {
                        cooked
                            .get(key)
                            .is_some_and(|tags| tags.iter().any(|&tag| on.stands(tag)))
                    })
                    .count()
            };
            let here = stands(&member.keys[usize::from(turned)]);
            if !hidden {
                for &face in &member.keys[usize::from(turned)] {
                    owed.entry(face).or_insert((0, member.name.as_str())).0 += 1;
                }
            }
            let all = member.keys[0].len();
            let place = || {
                format!(
                    "first {label}, section {} at ({:.0}, {:.0}) flags {:04X} groups {}",
                    member.section,
                    member.position[0],
                    member.position[1],
                    member.flags,
                    grouped.join(" ")
                )
            };
            if hidden {
                if here * 2 > all {
                    wrong += 1;
                    let entry = wrong_ever
                        .entry(member.name.clone())
                        .or_insert_with(|| (0, place()));
                    entry.0 += 1;
                }
                continue;
            }
            expected += 1;
            if here < all {
                missing += 1;
                let entry = missing_ever
                    .entry(format!("{} ({here} of {all} faces)", member.name))
                    .or_insert_with(|| (0, place()));
                entry.0 += 1;
            }
            if member.flags & 0x10 != 0 {
                for &kind in &member.markers {
                    *markers.entry(kind).or_default() += 1;
                }
            }
        }
        let mut extra = 0;
        for (face, &(owed, name)) in &owed {
            let standing = cooked
                .get(face)
                .map_or(0, |tags| tags.iter().filter(|&&tag| on.stands(tag)).count());
            if standing > owed {
                extra += 1;
                let entry = twice_ever
                    .entry(format!("{name} {standing} for {owed}"))
                    .or_insert_with(|| (0, format!("first {label}")));
                entry.0 += 1;
            }
        }
        let walls = walls
            .iter()
            .filter(|&(&tag, _)| on.stands(tag))
            .map(|(_, count)| count)
            .sum::<usize>();
        println!(
            "{label}: {expected} stand, {missing} missing, {wrong} that should not, \
             {extra} faces twice; {walls} wall triangles; the switched instances' light markers {markers:?}"
        );
    }
    println!("missing:");
    for (name, (count, place)) in &missing_ever {
        println!("  {count:5} {name}: {place}");
    }
    println!("faces standing more often than placed:");
    for (name, (count, place)) in &twice_ever {
        println!("  {count:5} {name}: {place}");
    }
    println!("standing and hidden by the original:");
    for (name, (count, place)) in &wrong_ever {
        println!("  {count:5} {name}: {place}");
    }
    Ok(())
}

/// The faces two cooked records both hold, or one holds twice, by the solid
/// the stream places there and by how the copies are tagged.
fn twice(region: &Region) -> Result<(), Error> {
    let mut held = HashMap::<u64, Vec<(usize, u16, u8, Option<u16>)>>::new();
    let mut faces = 0usize;
    for (record, cooked) in region.records() {
        for (at, batch) in cooked.retained.batches.iter().enumerate() {
            if batch.lod == world_scene::LOD_NORMAL {
                continue;
            }
            for corner in batch_points(&cooked, at).chunks_exact(3) {
                faces += 1;
                held.entry(key(&[corner[0], corner[1], corner[2]]))
                    .or_default()
                    .push((record, batch.barrier, batch.alpha_mode, batch.prop));
            }
        }
    }
    held.retain(|_, copies| copies.len() > 1);
    let solids = solids(region)?;
    let mut placed_by = HashMap::<u64, Vec<(String, u16, u16)>>::new();
    for record in region.directory.payload_records() {
        let bytes = record.stream_slice(&region.stream)?;
        for container in 0..world::scenery_container_count(bytes)? {
            let section = world::inspect_section(bytes, container)?;
            for placed in &section.instances {
                let Some(def) = section.scenery_defs.get(usize::from(placed.info_index)) else {
                    continue;
                };
                let Some(solid) = solids.get(&def.solid_hash) else {
                    continue;
                };
                for corners in solid.index_data.chunks_exact(3) {
                    let at = key(&[0, 1, 2].map(|k| {
                        world_scene::transform_scene_position(
                            solid.vertex_data[usize::from(corners[k])].position,
                            placed.position,
                            placed.rotation,
                        )
                    }));
                    if held.contains_key(&at) {
                        placed_by.entry(at).or_default().push((
                            def.name.clone(),
                            section.section_number as u16,
                            placed.flags,
                        ));
                    }
                }
            }
        }
    }
    println!(
        "{faces} faces cooked, {} spots with more than one",
        held.len()
    );
    let mut kinds = BTreeMap::<String, (usize, String)>::new();
    for (at, copies) in &held {
        let placers = placed_by.get(at).map_or(&[][..], Vec::as_slice);
        // Placed as often as cooked: the map's own.
        let own = placers.len() >= copies.len();
        let one = copies.iter().all(|copy| copy.0 == copies[0].0);
        let tags = copies.iter().map(|copy| copy.1).collect::<BTreeSet<_>>();
        let name = placers.first().map_or("?", |placer| placer.0.as_str());
        let entry = kinds
            .entry(format!(
                "{} {name}: {} cooked, {} placed, {}, {}",
                if own { "placed" } else { "EXTRA" },
                copies.len(),
                placers.len(),
                if one { "one record" } else { "two records" },
                if tags.len() == 1 {
                    "one tag"
                } else {
                    "tags apart"
                }
            ))
            .or_insert_with(|| {
                let copy = copies[0];
                (
                    0,
                    format!(
                        "{} {} tags {tags:04X?} passes {:?} props {:?} flags {:04X?} sections {:?}",
                        region.name(copy.0),
                        region.name(copies[1].0),
                        copies.iter().map(|copy| copy.2).collect::<Vec<_>>(),
                        copies.iter().map(|copy| copy.3).collect::<Vec<_>>(),
                        placers.iter().map(|placer| placer.2).collect::<Vec<_>>(),
                        placers.iter().map(|placer| placer.1).collect::<Vec<_>>()
                    ),
                )
            });
        entry.0 += 1;
    }
    let mut kinds = kinds.into_iter().collect::<Vec<_>>();
    kinds.sort_by_key(|(name, (count, _))| (name.starts_with("placed"), std::cmp::Reverse(*count)));
    for (what, (count, place)) in kinds.iter().take(60) {
        println!("  {count:6} {what}: {place}");
    }
    Ok(())
}

/// Every polygon of the stream's collision against its record's physics:
/// what no car meets, by its flags, its group and its slope.
fn polygons(region: &Region) -> Result<(), Error> {
    let mut classes = BTreeMap::<String, (usize, usize, String)>::new();
    let (mut total, mut without) = (0usize, Vec::new());
    for record in region.directory.payload_records() {
        let bytes = record.stream_slice(&region.stream)?;
        let Ok(collision) = world_collision::parse_world_collision(bytes) else {
            continue;
        };
        let held = region
            .files
            .record(record.index)
            .and_then(|bytes| {
                record_cook::decode_record_wants(&bytes, region.files.fingerprint(), Wants::PHYSICS)
                    .ok()
            })
            .map(|cooked| cooked.physics);
        let Some(physics) = held else {
            if !collision.polygons.is_empty() {
                without.push(format!("{} {}", record.name, collision.polygons.len()));
            }
            continue;
        };
        let mut cooked = HashMap::<u64, (bool, bool, u16)>::new();
        for triangle in &physics {
            if triangle.original_collision {
                cooked.insert(
                    key(&triangle.p),
                    (
                        triangle.drive_surface,
                        triangle.body_collision,
                        triangle.barrier,
                    ),
                );
            }
        }
        for polygon in &collision.polygons {
            for triangle in polygon.triangles() {
                total += 1;
                let [a, b, c] = triangle;
                let e = |p: [f32; 3], q: [f32; 3]| [q[0] - p[0], q[1] - p[1], q[2] - p[2]];
                let (u, v) = (e(a, b), e(a, c));
                let n = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                let slope = if length < 1e-6 {
                    "no area"
                } else {
                    match (n[2] / length).abs() {
                        up if up < 0.1 => "upright",
                        up if up < 0.5 => "steep",
                        _ => "ground",
                    }
                };
                let is = match cooked.get(&key(&triangle)) {
                    None => "NOT COOKED".to_string(),
                    Some((drive, body, barrier)) => format!(
                        "drive {drive} body {body} {}",
                        if *barrier == 0 { "always" } else { "switched" }
                    ),
                };
                let entry = classes
                    .entry(format!(
                        "flags {:02X}xx group {} {slope}: {is}",
                        polygon.flags >> 8,
                        if polygon.surface & 0xFF == 0 {
                            "0"
                        } else {
                            "n"
                        },
                    ))
                    .or_insert_with(|| {
                        (
                            0,
                            0,
                            format!(
                                "{} at ({:.0}, {:.0}, {:.0}) flags {:04X} surface {:04X}",
                                record.name, a[0], a[1], a[2], polygon.flags, polygon.surface
                            ),
                        )
                    });
                entry.0 += 1;
            }
        }
    }
    println!("{total} collision triangles in the stream");
    if !without.is_empty() {
        println!("records with collision and no cook: {}", without.join(", "));
    }
    for (what, (count, _, place)) in &classes {
        println!("  {count:6} {what}: first {place}");
    }
    Ok(())
}

/// Every texture that moves (a scroll row, a flipbook) in the region's
/// stream, its bundle, the global packs and the shops' sets, against the
/// packs the boot takes the rows of, and whether anything cooked binds it.
fn moving(region: &Region) -> Result<(), Error> {
    let stream_path = env::args().nth(3).unwrap_or_default();
    let y0 = region_cook::read_y0(&region.directory, &stream_path)?;
    let (global, _) = region_cook::load_global_texture_packs(&region.game);
    let code = std::path::Path::new(&stream_path)
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or_default()
        .trim_start_matches("STREAM")
        .to_string();
    let beside = texture_anim::records_beside_y0(&code);
    let mut taken = Vec::new();
    texture_scroll::collect(&y0, &mut taken);
    for bytes in &global {
        texture_scroll::collect(bytes, &mut taken);
    }
    let mut played = texture_anim::parse(&y0);
    let mut files = vec![("bundle".to_string(), region.bundle.clone())];
    for record in region.directory.payload_records() {
        let bytes = record.stream_slice(&region.stream)?.to_vec();
        if beside.contains(&record.name.as_str()) {
            texture_scroll::collect(&bytes, &mut taken);
            played.extend(texture_anim::parse(&bytes));
        }
        files.push((record.name.clone(), bytes));
    }
    for folder in ["GLOBAL", "FRONTEND", "FRONTEND/PLATFORMS"] {
        for file in std::fs::read_dir(format!("{}/{folder}", region.game))? {
            let path = file?.path();
            if path.is_file() {
                let raw = std::fs::read(&path)?;
                files.push((
                    format!(
                        "{folder}/{}",
                        path.file_name().unwrap_or_default().display()
                    ),
                    gizmo_nfs::compression::decompress(&raw).unwrap_or(raw),
                ));
            }
        }
    }
    let mut bound = HashMap::<u32, BTreeSet<String>>::new();
    for (index, cooked) in region.records() {
        for reference in &cooked.texture_refs {
            bound
                .entry(reference.hash)
                .or_default()
                .insert(region.name(index).to_string());
        }
    }
    let used = |hash: u32| {
        bound
            .get(&hash)
            .map_or("bound by nothing cooked".to_string(), |names| {
                format!(
                    "bound in {}",
                    names.iter().take(8).cloned().collect::<Vec<_>>().join(" ")
                )
            })
    };
    println!(
        "{code}: {} rows and {} flipbooks taken",
        taken.len(),
        played.len()
    );
    for (name, bytes) in &files {
        let mut rows = Vec::new();
        texture_scroll::collect(bytes, &mut rows);
        for (hash, texture, scroll) in rows {
            let as_taken = taken.iter().find(|row| row.0 == hash);
            let what = match as_taken {
                Some(row) if row.2 == scroll => "taken",
                Some(_) => "TAKEN APART",
                None => "NOT TAKEN",
            };
            println!(
                "  {what} row {name} {texture} {hash:08X} {scroll:?}: {}",
                used(hash)
            );
        }
        for animation in texture_anim::parse(bytes) {
            let what = match played.iter().find(|held| held.base == animation.base) {
                Some(held) if *held == animation => "taken",
                Some(_) => "TAKEN APART",
                None => "NOT TAKEN",
            };
            println!(
                "  {what} flipbook {name} {} {:08X} {} at {}: {}",
                animation.name,
                animation.base,
                animation.frames.len(),
                animation.fps,
                used(animation.base)
            );
        }
    }
    Ok(())
}

/// Each run's barriers: the collision that stands against what is drawn
/// within three metres of it, and the drawn barriers against the collision.
fn barriers(region: &Region) -> Result<(), Error> {
    const CELL: f32 = 3.0;
    let cell = |x: f32, y: f32| ((x / CELL).floor() as i32, (y / CELL).floor() as i32);
    let around = |x: f32, y: f32| {
        let (cx, cy) = cell(x, y);
        (-1..=1).flat_map(move |dx| (-1..=1).map(move |dy| (cx + dx, cy + dy)))
    };
    // A face's points no further apart than a metre and a half.
    let points = |p: &[[f32; 3]; 3]| {
        let length = |a: [f32; 3], b: [f32; 3]| (a[0] - b[0]).hypot(a[1] - b[1]);
        let steps = (length(p[0], p[1])
            .max(length(p[0], p[2]))
            .max(length(p[1], p[2]))
            / 1.5)
            .ceil()
            .clamp(1.0, 60.0) as usize;
        let mut out = Vec::new();
        for i in 0..=steps {
            for j in 0..=steps - i {
                let (u, v) = (i as f32 / steps as f32, j as f32 / steps as f32);
                out.push(std::array::from_fn::<f32, 3, _>(|k| {
                    p[0][k] + (p[1][k] - p[0][k]) * u + (p[2][k] - p[0][k]) * v
                }));
            }
        }
        out
    };
    let scenery = scenery_groups::SceneryGroups::parse(&region.bundle)?;
    let barriers = race_barriers::RaceBarriers::build(&region.bundle, Some(&scenery))?;
    // What is drawn by cell: a switched face's tag, or 0 for the upright
    // faces that always stand; its height. The collision likewise.
    let mut drawn = HashMap::<(i32, i32), BTreeSet<(u16, i32)>>::new();
    let mut solid = HashMap::<(i32, i32), BTreeSet<u16>>::new();
    let mut walls = Vec::<(u16, usize, [f32; 3])>::new();
    let mut faces = Vec::<(u16, usize, [f32; 3])>::new();
    for (index, record) in region.records() {
        for (at, batch) in record.retained.batches.iter().enumerate() {
            if batch.lod == world_scene::LOD_NORMAL {
                continue;
            }
            for corner in batch_points(&record, at).chunks_exact(3) {
                let p = [corner[0], corner[1], corner[2]];
                let e = |k: usize| [p[k][0] - p[0][0], p[k][1] - p[0][1], p[k][2] - p[0][2]];
                let (u, v) = (e(1), e(2));
                let n = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                let upright = n[2].abs() < 0.5 * (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if !upright {
                    continue;
                }
                for q in points(&p) {
                    drawn
                        .entry(cell(q[0], q[1]))
                        .or_default()
                        .insert((batch.barrier, (q[2] / 2.0).floor() as i32));
                }
                if race_barriers::switched(batch.barrier) {
                    faces.push((
                        batch.barrier,
                        index,
                        std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0),
                    ));
                }
            }
        }
        for triangle in &record.physics {
            let up = {
                let [a, b, c] = triangle.p;
                let (u, v) = (
                    [b[0] - a[0], b[1] - a[1], b[2] - a[2]],
                    [c[0] - a[0], c[1] - a[1], c[2] - a[2]],
                );
                let n = [
                    u[1] * v[2] - u[2] * v[1],
                    u[2] * v[0] - u[0] * v[2],
                    u[0] * v[1] - u[1] * v[0],
                ];
                (n[2] / (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt().max(1e-9)).abs()
            };
            if !triangle.original_collision || !triangle.body_collision || up > 0.5 {
                continue;
            }
            for q in points(&triangle.p) {
                solid
                    .entry(cell(q[0], q[1]))
                    .or_default()
                    .insert(triangle.barrier);
                if race_barriers::switched(triangle.barrier) {
                    walls.push((triangle.barrier, index, q));
                }
            }
        }
    }
    let mut runs = (0..=5)
        .map(|stage| {
            (
                format!("free roam at stage {stage}"),
                race_barriers::setup_names(4000, false, stage, true, 1, 0),
                false,
            )
        })
        .collect::<Vec<_>>();
    for track in race_barriers::tracks(&region.bundle, Some(&scenery)) {
        if track == race_barriers::FREE_ROAM_TRACK {
            continue;
        }
        for backward in [false, true] {
            runs.push((
                format!("{track}{}", if backward { " backward" } else { "" }),
                race_barriers::setup_names(track, true, 0, false, 1, 0),
                backward,
            ));
        }
    }
    let (mut unseen, mut open) = (BTreeMap::new(), BTreeMap::new());
    let (mut stood, mut shown) = (0usize, 0usize);
    for (who, names, backward) in &runs {
        let on = barriers.on_names(names, *backward);
        for &(tag, record, q) in walls.iter().filter(|(tag, ..)| on.stands(*tag)) {
            stood += 1;
            let level = (q[2] / 2.0).floor() as i32;
            let near = |all: bool| {
                around(q[0], q[1]).any(|at| {
                    drawn.get(&at).is_some_and(|held| {
                        held.iter().any(|&(tag, z)| {
                            (z - level).abs() <= 2
                                && on.stands(tag)
                                && (all || race_barriers::switched(tag))
                        })
                    })
                })
            };
            if !near(false) {
                let entry = unseen
                    .entry((region.name(record).to_string(), tag, near(true)))
                    .or_insert_with(|| (0usize, q, BTreeSet::new()));
                entry.0 += 1;
                entry.2.insert(who.clone());
            }
        }
        for &(tag, record, q) in faces.iter().filter(|(tag, ..)| on.stands(*tag)) {
            shown += 1;
            if !around(q[0], q[1]).any(|at| {
                solid
                    .get(&at)
                    .is_some_and(|held| held.iter().any(|&tag| on.stands(tag)))
            }) {
                let entry = open
                    .entry((region.name(record).to_string(), tag, false))
                    .or_insert_with(|| (0usize, q, BTreeSet::new()));
                entry.0 += 1;
                entry.2.insert(who.clone());
            }
        }
    }
    println!(
        "{} runs, {stood} points of standing barrier collision, {shown} drawn barrier faces",
        runs.len()
    );
    for (what, list) in [
        ("collision with no barrier drawn within 3 m", &unseen),
        ("barriers drawn with no collision within 3 m", &open),
    ] {
        println!("{what}: {} places", list.len());
        for ((record, tag, other), (count, q, who)) in list {
            println!(
                "  {record} tag {tag:04X}{} {count} from [{:.0}, {:.0}, {:.0}]: {}",
                if *other {
                    " (something else drawn there)"
                } else {
                    ""
                },
                q[0],
                q[1],
                q[2],
                who.iter().take(4).cloned().collect::<Vec<_>>().join(", ")
            );
        }
    }
    Ok(())
}

fn placed(region: &Region) -> Result<(), Error> {
    let spot = |kind: i8, p: [f32; 3]| (kind, p.map(|v| (v * 20.0).round() as i32));
    let mut marker_solids = HashMap::new();
    let mut names = HashMap::<u32, String>::new();
    for record in region.directory.payload_records() {
        let bytes = record.stream_slice(&region.stream)?;
        world_flares::parse_marker_solids(bytes, &mut marker_solids);
        for solid in world::inspect_solids(bytes)? {
            names.entry(solid.hash).or_insert(solid.name.clone());
        }
    }
    let mut kinds = BTreeMap::<u32, usize>::new();
    for solid in marker_solids.values() {
        for &(kind, _) in &solid.markers {
            *kinds.entry(kind).or_default() += 1;
        }
    }
    println!(
        "{} solids with light markers, by marker type {kinds:?}",
        marker_solids.len()
    );

    // The cook's.
    let mut cooked = HashMap::<(i8, [i32; 3]), usize>::new();
    let mut cooked_kinds = BTreeMap::<i8, usize>::new();
    let (mut cooked_lamps, mut effects) = (0, Vec::new());
    let mut records = 0;
    for (record, held) in region.records() {
        records += 1;
        for flare in &held.flares {
            *cooked.entry(spot(flare.kind, flare.position)).or_default() += 1;
            *cooked_kinds.entry(flare.kind).or_default() += 1;
        }
        cooked_lamps += held.lamps.len();
        effects.extend(
            world_effects::placements(&held.effects)
                .into_iter()
                .map(|placement| (record, placement)),
        );
    }
    let twice = cooked.values().filter(|&&count| count > 1).count();
    println!("{records} records cooked; flares by kind {cooked_kinds:?}, {twice} spots twice");

    // The stream's.
    let mut lights = BTreeMap::<String, usize>::new();
    let mut flares = BTreeMap::<i8, (usize, usize)>::new();
    let mut lamps = 0;
    let mut placements = 0;
    let mut owed = HashMap::<(i8, [i32; 3]), String>::new();
    let mut lost = BTreeMap::<String, (usize, String)>::new();
    let mut hidden = BTreeMap::<String, usize>::new();
    for record in region.directory.payload_records() {
        let bytes = record.stream_slice(&region.stream)?;
        for flare in world_flares::parse_flares(bytes) {
            let entry = flares.entry(flare.kind).or_default();
            entry.0 += 1;
            if !cooked.contains_key(&spot(flare.kind, flare.position)) {
                entry.1 += 1;
            }
            if world_flares::layers(flare.kind).is_empty() {
                println!("  flare kind {} has no layers", flare.kind);
            }
        }
        lamps += record_cook::car_lamps(bytes).len();
        for light in world_lights::parse_world_lights(bytes) {
            *lights.entry(format!("{:08X}", light.kind)).or_default() += 1;
        }
        placements += world_effects::raw_placements(bytes).len() / world_effects::PLACEMENT_BYTES;
        for container in 0..world::scenery_container_count(bytes)? {
            let section = world::inspect_section(bytes, container)?;
            for placed in &section.instances {
                let Some(def) = section.scenery_defs.get(usize::from(placed.info_index)) else {
                    continue;
                };
                let Some(solid) = marker_solids.get(&def.solid_hash) else {
                    continue;
                };
                if placed.flags & 0x12 != 0 {
                    *hidden
                        .entry(format!("{} flags {:04X}", def.name, placed.flags & 0x1F))
                        .or_default() += 1;
                    continue;
                }
                for flare in world_flares::marker_flares(solid, placed.position, placed.rotation) {
                    let at = spot(flare.kind, flare.position);
                    owed.insert(at, def.name.clone());
                    if !cooked.contains_key(&at) {
                        let entry = lost.entry(def.name.clone()).or_insert_with(|| {
                            (
                                0,
                                format!(
                                    "first {} at ({:.0}, {:.0}, {:.0}) flags {:04X}",
                                    record.name,
                                    placed.position[0],
                                    placed.position[1],
                                    placed.position[2],
                                    placed.flags
                                ),
                            )
                        });
                        entry.0 += 1;
                    }
                }
            }
        }
    }
    println!("lamp flares in the stream by kind (all, not in the cook): {flares:?}");
    let markers = cooked.keys().filter(|(kind, _)| *kind >= 10).count();
    println!(
        "marker flares: {} owed, {} spots cooked, {} cooked and not owed",
        owed.len(),
        markers,
        cooked
            .keys()
            .filter(|at| at.0 >= 10 && !owed.contains_key(*at))
            .count()
    );
    for (name, (count, place)) in &lost {
        println!("  lost {count:5} {name}: {place}");
    }
    println!("marker solids' instances the player's view hides: {hidden:?}");
    println!("lights by kind {lights:?}; car lamps {lamps} in the stream, {cooked_lamps} cooked");

    // The emitters.
    let definitions = world_effects::parse_definitions(&region.bundle);
    let (global, _) = region_cook::load_global_texture_packs(&region.game);
    println!(
        "{} emitter definitions, {placements} emitters in the stream, {} cooked",
        definitions.len(),
        effects.len()
    );
    let mut emitters = BTreeMap::<String, (usize, BTreeSet<String>)>::new();
    for (record, placement) in &effects {
        let what = match definitions
            .iter()
            .find(|definition| definition.name_hash == placement.definition)
        {
            None => format!("{:08X} NO DEFINITION", placement.definition),
            Some(definition) => format!(
                "{} texture {} {}",
                definition.name,
                definition.texture_name,
                match world_texture_decode::find_blend_in_packs(&global, definition.texture_hash) {
                    Some(blend) => format!("blend {blend}"),
                    None => "NOT FOUND".to_string(),
                }
            ),
        };
        let entry = emitters
            .entry(format!(
                "{what} state {} group {:08X}",
                placement.state, placement.group
            ))
            .or_default();
        entry.0 += 1;
        entry.1.insert(region.name(*record).to_string());
    }
    for (what, (count, records)) in &emitters {
        let records = records.iter().take(8).cloned().collect::<Vec<_>>();
        println!("  {count:5} {what} in {}", records.join(" "));
    }
    Ok(())
}

fn main() -> Result<(), Error> {
    let args = env::args().skip(1).collect::<Vec<_>>();
    if args.len() < 6 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let bundle = fs::read(&args[1])?;
    let region = Region {
        directory: track_streamer::parse_track_streamer(&bundle)?,
        stream: fs::read(&args[2])?,
        files: cook_driver::CookedFiles::open(&args[4], &args[5], &args[1])?,
        game: args[3].clone(),
        bundle,
    };
    match args[0].as_str() {
        "textures" => textures(&region),
        "races" => races(&region),
        "placed" => placed(&region),
        "twice" => twice(&region),
        "polygons" => polygons(&region),
        "barriers" => barriers(&region),
        "moving" => moving(&region),
        other => Err(format!("no mode {other}\n{USAGE}").into()),
    }
}
