//! What is actually at a world XY?
//!
//! Every hardware report so far has had the same shape: "at roughly here, the
//! car got stuck / something was purple / a light cone stopped me". Turning
//! that into a change meant guessing which object was meant, because the run
//! log names an object only when the chassis happens to touch it.
//!
//! This probe takes world XY points and prints the whole vertical stack at
//! each one — every rendered triangle whose footprint contains the point, with
//! its height, its up-normal, the drive-surface priority and collision role
//! the runtime would give it, the owning object and mesh, and whether its
//! material's texture resolved. The texture column is the one the "purple
//! textures" reports need: an unresolved hash is exactly what renders in the
//! missing-material colour.
//!
//! Texture resolution here matches the runtime, global packs included, so an
//! unresolved hash in this output is unresolved on hardware too.
//!
//! The stack also carries the original `0x34134` collision, which is never
//! rendered. Leaving it out made "0 surfaces" ambiguous between a hole in the
//! world and a hole only in the *visible* world, and those want opposite
//! fixes. Its rows are marked `ORIGINAL COLLISION` and carry the drive
//! priority the backing rule would actually give them on hardware.
//!
//! Usage:
//!   deckprobe <L4RA.BUN> <STREAML4RA.BUN> <GLOBAL dir> <record> <x,y> [x,y ...]
//!
//! `record` is a directory record name (`J12`) or index, or `at` for the
//! record whose rectangle holds the first point: the record a Teleport
//! target has to name. Every point's own record is printed either way.
//! Points are world coordinates as the run log writes them.

#![allow(dead_code)]

#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../track_region.rs"]
mod track_region;
#[path = "../track_streamer.rs"]
mod track_streamer;
#[path = "../vita_residency.rs"]
mod vita_residency;
#[path = "../vita_stream.rs"]
mod vita_stream;
#[path = "../vita_supplements.rs"]
mod vita_supplements;
#[path = "../world.rs"]
mod world;
#[path = "../world_collision.rs"]
mod world_collision;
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

use std::collections::BTreeMap;
use std::env;
use std::fs;

/// Must match `CHUNK_TPK_CONTAINER` in main.rs.
const TPK_CONTAINER: u32 = 0xB330_0000;

/// Matches PLAYTEST_RESIDENCY_MARGIN in main.rs, which is what the boot region
/// uses. Streamed regions use 48; `margin=<metres>` overrides this so a probe
/// can be run against the set the car actually had.
const DEFAULT_RESIDENCY_MARGIN: f32 = 64.0;

/// Matches ORIGINAL_COLLISION_BACKING_TOLERANCE in main.rs.
const ORIGINAL_COLLISION_BACKING_TOLERANCE: f32 = 1.0;

/// Past this the surface counts as a wall rather than a deck: 0.35 is about
/// 70 degrees from flat, so a steep ramp stays a deck and a building side
/// does not.
const WALL_UP_LIMIT: f32 = 0.35;
/// How close a wall's nearest vertex has to be to the point to be worth
/// naming. A car is under 2 m wide, so 4 m catches what the chassis can
/// reach without listing the whole street.
const WALL_RADIUS: f32 = 4.0;
/// How many of them to print. Sorted nearest first, so this is a cut-off and
/// not a sample.
const WALL_REPORT: usize = 12;

/// The packs main.rs loads, by file name within the GLOBAL directory.
const GLOBAL_PACKS: [&str; 3] = ["GLOBALB.BUN", "InGameCommon.bun", "GlobalTexturesNA.bin"];

struct Hit {
    height: f32,
    up: f32,
    object: String,
    mesh: String,
    texture: Option<String>,
    texture_hash: u32,
    drive_priority: u8,
    collision: Option<world_semantics::BodyCollisionRole>,
    alpha_mode: world_semantics::WorldAlphaMode,
    /// An original-collision polygon: present in physics, never drawn.
    original: bool,
}

/// One triangle of original `0x34134` collision, carrying the verdict the
/// runtime backing rule would give it.
struct OriginalTri {
    p: [[f32; 3]; 3],
    drive: bool,
    surface: u16,
    flags: u16,
    /// A 0x0200 route/stream barrier, which the runtime excludes entirely.
    barrier: bool,
}

/// Places a triangle exactly as the runtime does, winding fix included.
///
/// Without the winding restore a mirrored instance's normal points the wrong
/// way, so the probe would report a wall facing inward and a floor as a
/// ceiling - and it would disagree with the runtime about a tenth of the
/// world's structural faces, which is the worst possible property for the tool
/// used to diagnose the runtime.
fn place_triangle(
    corners: &[&world::WorldVertex],
    object: &world_scene::SceneObject,
    determinant: f32,
) -> [[f32; 3]; 3] {
    let mut points: [[f32; 3]; 3] = std::array::from_fn(|corner| {
        world_scene::transform_scene_position(
            corners[corner].position,
            object.position,
            object.rotation,
        )
    });
    let mut uvs = [[0.0f32; 2]; 3];
    world_scene::preserve_winding_after_transform(&mut points, &mut uvs, determinant);
    points
}

fn triangle_normal(p: &[[f32; 3]; 3]) -> [f32; 3] {
    let ab = [p[1][0] - p[0][0], p[1][1] - p[0][1], p[1][2] - p[0][2]];
    let ac = [p[2][0] - p[0][0], p[2][1] - p[0][1], p[2][2] - p[0][2]];
    [
        ab[1] * ac[2] - ab[2] * ac[1],
        ab[2] * ac[0] - ab[0] * ac[2],
        ab[0] * ac[1] - ab[1] * ac[0],
    ]
}

fn up_component(p: &[[f32; 3]; 3]) -> f32 {
    let n = triangle_normal(p);
    let length = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if length <= 0.000_1 {
        0.0
    } else {
        n[2] / length
    }
}

/// Keeps only the TPK containers from a global pack, as main.rs does.
fn tpk_blocks(bytes: &[u8]) -> Vec<Vec<u8>> {
    let mut blocks = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bytes.len() {
        let id = u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap());
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let Some(end) = (at + 8).checked_add(size) else {
            break;
        };
        if end > bytes.len() {
            break;
        }
        if id == TPK_CONTAINER {
            blocks.push(bytes[at..end].to_vec());
        }
        at = end;
    }
    blocks
}

fn parse_point(text: &str) -> Option<[f32; 2]> {
    let (x, y) = text.split_once(',')?;
    Some([x.trim().parse().ok()?, y.trim().parse().ok()?])
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage =
        "Usage: deckprobe <L4RA.BUN> <STREAML4RA.BUN> <GLOBAL dir> <record> <x,y> [x,y ...]";
    let l4ra_path = args.next().ok_or(usage)?;
    let stream_path = args.next().ok_or(usage)?;
    let global_dir = args.next().ok_or(usage)?;
    let record_text = args.next().ok_or(usage)?;
    let mut points = Vec::<[f32; 2]>::new();
    let mut name_filters = Vec::<String>::new();
    let mut residency_margin = DEFAULT_RESIDENCY_MARGIN;
    // The original data stops the player leaving the intended surface with
    // 0x0200 barrier polygons, which the runtime drops because they are
    // extruded through the whole world height and would wall in free roam.
    // Where the car falls into nothing, the question is whether the original
    // simply never let it get there, so the barriers have to be visible to a
    // probe even though they are absent from physics.
    let mut show_barriers = false;
    // Does the original collision shadow the rendered road? If it does, it is
    // the surface the original game drives on and ours is the copy.
    let mut coverage = false;
    // How steep the road the car is meant to drive on actually gets. The
    // wheel solver stands on anything from |up| >= 0.28, which is a 74 degree
    // face; raising that needs a number taken from the hills and ramps rather
    // than guessed.
    let mut slopes = false;
    for arg in args {
        if arg == "barriers" {
            show_barriers = true;
            continue;
        }
        if arg == "coverage" {
            coverage = true;
            continue;
        }
        if arg == "slopes" {
            slopes = true;
            coverage = true;
            continue;
        }
        if let Some(value) = arg.strip_prefix("margin=") {
            residency_margin = value.parse().map_err(|_| "margin must be a number")?;
            continue;
        }
        match arg.strip_prefix("name=") {
            Some(needle) => name_filters.push(needle.to_ascii_uppercase()),
            None => points.push(parse_point(&arg).ok_or("could not parse a point as x,y")?),
        }
    }
    if points.is_empty() && name_filters.is_empty() && !coverage {
        return Err(usage.into());
    }

    let directory_bytes = fs::read(&l4ra_path)?;
    let stream_bytes = fs::read(&stream_path)?;
    let directory = track_streamer::parse_track_streamer(&directory_bytes)?;

    // Bayview, or the test tracks' Region G by its bundle's name.
    let residency = vita_residency::VitaResidencyIndex::build_range(
        &directory,
        &stream_path,
        track_region::for_bundle(&l4ra_path).primary.clone(),
    )?;
    let target = if record_text.eq_ignore_ascii_case("at") {
        let first = points.first().ok_or("`at` needs a point")?;
        residency
            .target_record_at_position(*first)
            .ok_or("no record holds the first point")?
    } else {
        directory
            .records
            .iter()
            .position(|record| record.name.eq_ignore_ascii_case(&record_text))
            .or_else(|| record_text.parse::<usize>().ok())
            .ok_or("record not found")?
    };
    for point in &points {
        match residency.target_record_at_position(*point) {
            Some(index) => println!(
                "({:.2}, {:.2}) lies in record {} {}",
                point[0],
                point[1],
                index,
                directory
                    .records
                    .get(index)
                    .map_or("?", |record| record.name.as_str())
            ),
            None => println!("({:.2}, {:.2}) lies in no record", point[0], point[1]),
        }
    }

    let record = directory
        .record(target)
        .ok_or("record index out of range")?;

    // Compose the region the way the runtime composes it: every record whose
    // bounds overlap the target, plus the supplemental scenery sections for
    // those bounds. A single record is not what the car drives on — the
    // trainyard flatbeds are supplemental scenery, so a one-record region
    // reports bare terrain where the car is plainly resting on a rail car.
    let resident = residency.overlap_record_indices_with_margin(target, residency_margin)?;
    let target_bounds = residency
        .section(target)
        .ok_or("target record has no bounds")?
        .bounds();

    let mut resident_payloads = Vec::<(usize, Vec<u8>)>::new();
    for &index in &resident {
        let Some(candidate) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = candidate.stream_slice(&stream_bytes) else {
            continue;
        };
        resident_payloads.push((index, bytes.to_vec()));
    }

    let supplements = vita_supplements::VitaSupplementIndex::build(&directory, &stream_path)?
        .load_for_bounds(&directory, &stream_path, target_bounds, residency_margin)?;

    // `Y0` is the shared texture record, read from the stream exactly as the
    // runtime reads it since v29.
    let y0 = directory
        .records
        .iter()
        .position(|record| record.name.eq_ignore_ascii_case("Y0"))
        .and_then(|index| directory.record(index))
        .and_then(|record| record.stream_slice(&stream_bytes).ok())
        .ok_or("Y0 record not found in the stream")?;

    // Auxiliary records hold solid definitions that scenery in a topology
    // record only references by hash — the trainyard flatbeds among them. A
    // region built without these silently drops those objects, which reads as
    // "nothing is here" when the runtime can plainly see it.
    let mut auxiliary_owned = Vec::<Vec<u8>>::new();
    for index in 0..directory.records.len() {
        let Some(candidate) = directory.record(index) else {
            continue;
        };
        let Ok(bytes) = candidate.stream_slice(&stream_bytes) else {
            continue;
        };
        if world_topology::parse_topology_header(bytes).is_ok() {
            continue;
        }
        // Not every non-topology record is a solid bank — Y0 is a texture
        // pack, and at least one record's chunk tree does not parse as
        // solids at all. Keep the ones that do rather than failing the whole
        // region for a record this query may not even need.
        if world::inspect_solids(bytes).is_err() {
            continue;
        }
        auxiliary_owned.push(bytes.to_vec());
    }
    let auxiliary: Vec<&[u8]> = auxiliary_owned.iter().map(Vec::as_slice).collect();

    let mut global_owned = Vec::<Vec<u8>>::new();
    for pack in GLOBAL_PACKS {
        let path = format!("{}/{}", global_dir.trim_end_matches(['/', '\\']), pack);
        match fs::read(&path) {
            Ok(bytes) => global_owned.extend(tpk_blocks(&bytes)),
            Err(error) => eprintln!("warning: {path}: {error}"),
        }
    }
    let global: Vec<&[u8]> = global_owned.iter().map(Vec::as_slice).collect();

    // A record holds several scenery containers, not one. Reading only
    // container 0 gave a region a tenth the size of the real one — 5,531
    // triangles against the 66,401 the run log reports for the same record —
    // so objects like the trainyard flatbeds were simply absent.
    let mut region_inputs = Vec::<(&[u8], usize)>::new();
    for (_, bytes) in &resident_payloads {
        let count = world::scenery_container_count(bytes)?;
        for scenery_index in 0..count {
            region_inputs.push((&bytes[..], scenery_index));
        }
    }
    for supplement in &supplements {
        for &scenery_index in &supplement.scenery_indices {
            region_inputs.push((&supplement.bytes[..], scenery_index));
        }
    }

    let region = world_region::build_world_region_with_global_textures(
        &region_inputs,
        y0,
        &auxiliary,
        &global,
    )?;

    // The original 0x34134 collision is never rendered, so a query that walks
    // only meshes cannot tell a hole in the world from a hole in the *visible*
    // world - and those two want opposite fixes. Build it the way main.rs
    // does, backing rule included, so the verdict here is the hardware one.
    let mut visible_drive = Vec::<[[f32; 3]; 3]>::new();
    let mut visible_all = Vec::<([[f32; 3]; 3], usize)>::new();
    let mut visible_drive_flag = Vec::<bool>::new();
    let mut visible_owner = Vec::<String>::new();
    for (section_index, section) in region.sections.iter().enumerate() {
        for object in &section.objects {
            let Some(mesh) = section.meshes.get(object.mesh_index) else {
                continue;
            };
            for range in &mesh.materials {
                let texture = region
                    .texture_for_section(section_index, range.texture_hash)
                    .map(|texture| texture.name.as_str());
                let object_mesh = format!("{} {}", object.scenery_name, mesh.name);
                let drivable = surface_height::drive_surface_priority(&object_mesh, texture) > 0;
                let end = range.index_offset.saturating_add(range.index_count);
                let Some(indices) = mesh.indices.get(range.index_offset..end) else {
                    continue;
                };
                let owner = if coverage {
                    visible_owner.push(object.scenery_name.clone());
                    visible_owner.len() - 1
                } else {
                    0
                };
                for triple in indices.chunks_exact(3) {
                    let Some(corners) = triple
                        .iter()
                        .map(|index| mesh.vertices.get(*index as usize))
                        .collect::<Option<Vec<_>>>()
                    else {
                        continue;
                    };
                    let placed: [[f32; 3]; 3] = place_triangle(
                        &corners,
                        object,
                        world_scene::rotation_determinant(object.rotation),
                    );
                    if drivable {
                        visible_drive.push(placed);
                    }
                    if coverage {
                        visible_all.push((placed, owner));
                        visible_drive_flag.push(drivable);
                    }
                }
            }
        }
    }
    let backing = drive_backing::RenderedDriveBacking::build(visible_drive.iter().copied());

    let mut original = Vec::<OriginalTri>::new();
    let mut original_polygons = 0usize;
    for bytes in resident_payloads
        .iter()
        .map(|(_, bytes)| bytes.as_slice())
        .chain(
            supplements
                .iter()
                .map(|supplement| supplement.bytes.as_slice()),
        )
    {
        let Ok(collision) = world_collision::parse_world_collision(bytes) else {
            continue;
        };
        for polygon in collision.polygons.iter().filter(|polygon| {
            polygon.visible_in_free_roam() || (show_barriers && !polygon.visible_in_free_roam())
        }) {
            let barrier = !polygon.visible_in_free_roam();
            if !barrier {
                original_polygons += 1;
            }
            for points in polygon.triangles() {
                let centroid = [
                    (points[0][0] + points[1][0] + points[2][0]) / 3.0,
                    (points[0][1] + points[1][1] + points[2][1]) / 3.0,
                    (points[0][2] + points[1][2] + points[2][2]) / 3.0,
                ];
                let drive = !barrier
                    && up_component(&points).abs() >= 0.28
                    && backing.allows_drive_surface(centroid, ORIGINAL_COLLISION_BACKING_TOLERANCE);
                original.push(OriginalTri {
                    p: points,
                    drive,
                    surface: polygon.surface,
                    flags: polygon.flags,
                    barrier,
                });
            }
        }
    }

    println!("NFSU2 DECK PROBE");
    println!("================");
    println!("Target record: {} ({})", record.name, target);
    println!(
        "Resident records: {} ({})",
        resident.len(),
        resident
            .iter()
            .filter_map(|index| directory.record(*index).map(|r| r.name.clone()))
            .collect::<Vec<_>>()
            .join(" ")
    );
    println!("Supplemental sections: {}", supplements.len());
    println!("Residency margin: {residency_margin:.0} m");
    println!("Auxiliary solid banks: {}", auxiliary.len());
    println!("Global TPK containers: {}", global.len());
    // Compare this against the `region_activate` line for the same record in a
    // run log. A large mismatch means the probe is not seeing what the car
    // drove on, and its answers are about a different world.
    println!(
        "Region: {} sections, {} objects, {} triangles",
        region.sections.len(),
        region
            .sections
            .iter()
            .map(|section| section.objects.len())
            .sum::<usize>(),
        region
            .sections
            .iter()
            .flat_map(|section| section.objects.iter())
            .filter_map(|object| region
                .sections
                .iter()
                .find_map(|section| section.meshes.get(object.mesh_index)))
            .map(|mesh| mesh.indices.len() / 3)
            .sum::<usize>(),
    );

    // The runtime accepts an original polygon as drivable from |up| >= 0.28,
    // which is a face tilted 74 degrees off horizontal - a cliff rather than a
    // ramp. Splitting the accepted set by tilt says how much of it a stricter
    // threshold would remove.
    let accepted_flat = original
        .iter()
        .filter(|triangle| triangle.drive && up_component(&triangle.p).abs() >= 0.9)
        .count();
    let accepted_total = original.iter().filter(|triangle| triangle.drive).count();
    println!(
        "Original collision: {} polygons, {} triangles, {} accepted as drivable ({} flat at |up| >= 0.9, {} sloped){}",
        original_polygons,
        original.iter().filter(|triangle| !triangle.barrier).count(),
        accepted_total,
        accepted_flat,
        accepted_total - accepted_flat,
        if show_barriers {
            format!(
                ", plus {} excluded 0x0200 barrier triangles",
                original.iter().filter(|triangle| triangle.barrier).count()
            )
        } else {
            String::new()
        },
    );

    if slopes {
        let mut buckets = [(0usize, 0.0f64); 20];
        let mut steep = BTreeMap::<String, (usize, f32)>::new();
        let mut total_area = 0.0f64;
        for (index, (triangle, owner)) in visible_all.iter().enumerate() {
            let _ = index;
            let normal = triangle_normal(triangle);
            let length =
                (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2]).sqrt();
            if length <= 0.000_1 {
                continue;
            }
            // Only the faces the runtime treats as road: a building wall is
            // not evidence about how steep a ramp gets.
            if !visible_drive_flag[index] {
                continue;
            }
            let up = (normal[2] / length).abs();
            let area = (length / 2.0) as f64;
            total_area += area;
            let bucket = ((up * 20.0) as usize).min(19);
            buckets[bucket].0 += 1;
            buckets[bucket].1 += area;
            if up < 0.90 {
                if let Some(name) = visible_owner.get(*owner) {
                    let entry = steep.entry(name.clone()).or_insert((0, 1.0f32));
                    entry.0 += 1;
                    entry.1 = entry.1.min(up);
                }
            }
        }
        println!();
        println!("How steep the rendered drive surfaces get, by area:");
        println!(
            "  {:>12}  {:>9}  {:>12}  {:>8}  {:>9}",
            "|up|", "degrees", "triangles", "area m2", "share"
        );
        let mut cumulative = 0.0f64;
        for (bucket, (count, area)) in buckets.iter().enumerate().rev() {
            if *count == 0 {
                continue;
            }
            cumulative += area;
            let low = bucket as f32 / 20.0;
            println!(
                "  {:>5.2}-{:<6.2}  {:>9.1}  {:>12}  {:>8.0}  {:>8.3}%  (>= this: {:.3}%)",
                low,
                (bucket + 1) as f32 / 20.0,
                low.acos().to_degrees(),
                count,
                area,
                100.0 * area / total_area.max(1.0),
                100.0 * cumulative / total_area.max(1.0),
            );
        }
        let mut ranked: Vec<(&String, &(usize, f32))> = steep.iter().collect();
        ranked.sort_by_key(|(_, entry)| std::cmp::Reverse(entry.0));
        println!();
        println!("  drive-surface objects with faces steeper than |up| 0.90:");
        for (name, (count, worst)) in ranked.iter().take(14) {
            println!("    x{count:<5} worst |up| {worst:.3}  {name}");
        }
        println!();
    }

    if coverage {
        // Asked of every rendered road triangle: is there an original
        // collision polygon at the same place? The answer says whether
        // 0x34134 is the game's drivable surface or an extra layer beside it.
        let collision_index = drive_backing::RenderedDriveBacking::build(
            original
                .iter()
                .filter(|triangle| !triangle.barrier)
                .map(|triangle| triangle.p),
        );
        let mut road = 0usize;
        let mut shadowed = [0usize; 3];
        let mut uncovered = 0usize;
        for triangle in &visible_drive {
            let centroid = [
                (triangle[0][0] + triangle[1][0] + triangle[2][0]) / 3.0,
                (triangle[0][1] + triangle[1][1] + triangle[2][1]) / 3.0,
                (triangle[0][2] + triangle[1][2] + triangle[2][2]) / 3.0,
            ];
            road += 1;
            match collision_index.nearest_height(centroid) {
                Some(height) => {
                    let gap = (height - centroid[2]).abs();
                    for (slot, limit) in [0.25f32, 1.0, 4.0].into_iter().enumerate() {
                        if gap <= limit {
                            shadowed[slot] += 1;
                        }
                    }
                }
                None => uncovered += 1,
            }
        }
        println!();
        println!("Does the original collision shadow the rendered drive surfaces?");
        println!("  rendered drive triangles      {road}");
        for (slot, limit) in [0.25f32, 1.0, 4.0].into_iter().enumerate() {
            println!(
                "  collision within {limit:>4} m        {} ({:.1}%)",
                shadowed[slot],
                100.0 * shadowed[slot] as f32 / road.max(1) as f32,
            );
        }
        println!(
            "  no collision at that XY       {uncovered} ({:.1}%)",
            100.0 * uncovered as f32 / road.max(1) as f32
        );

        // The 0x34137 grid validates X and Y and says nothing about Z, so a
        // wrong height decode would survive every check so far and would look
        // exactly like this: collision in the right place on the map and at
        // the wrong altitude. Pair each flat collision triangle with the
        // lowest rendered drive surface under it and see whether the two
        // differ by an offset, a scale, or nothing.
        let road_index = drive_backing::RenderedDriveBacking::build(visible_drive.iter().copied());
        let mut gaps = Vec::<f32>::new();
        let mut ratios = Vec::<f32>::new();
        for triangle in original.iter().filter(|triangle| !triangle.barrier) {
            if up_component(&triangle.p).abs() < 0.985 {
                continue;
            }
            let centroid = [
                (triangle.p[0][0] + triangle.p[1][0] + triangle.p[2][0]) / 3.0,
                (triangle.p[0][1] + triangle.p[1][1] + triangle.p[2][1]) / 3.0,
                (triangle.p[0][2] + triangle.p[1][2] + triangle.p[2][2]) / 3.0,
            ];
            // Asking at the bottom of the world returns the lowest surface at
            // that XY, which is the ground rather than an overpass, and does
            // not bias the answer toward the height being tested.
            let Some(road) = road_index.nearest_height([centroid[0], centroid[1], -10_000.0])
            else {
                continue;
            };
            gaps.push(centroid[2] - road);
            if road.abs() > 2.0 {
                ratios.push(centroid[2] / road);
            }
        }
        gaps.sort_by(f32::total_cmp);
        ratios.sort_by(f32::total_cmp);
        let at = |values: &[f32], fraction: f32| {
            values
                .get(((values.len() as f32 - 1.0) * fraction) as usize)
                .copied()
                .unwrap_or(f32::NAN)
        };
        println!();
        println!("Flat collision against the lowest rendered drive surface below it:");
        println!("  pairs                         {}", gaps.len());
        println!(
            "  height difference  p10 {:7.2}  median {:7.2}  p90 {:7.2} m",
            at(&gaps, 0.10),
            at(&gaps, 0.50),
            at(&gaps, 0.90),
        );
        println!(
            "  within 0.25 m {:5.1}%   within 1 m {:5.1}%   within 4 m {:5.1}%",
            100.0 * gaps.iter().filter(|gap| gap.abs() <= 0.25).count() as f32
                / gaps.len().max(1) as f32,
            100.0 * gaps.iter().filter(|gap| gap.abs() <= 1.0).count() as f32
                / gaps.len().max(1) as f32,
            100.0 * gaps.iter().filter(|gap| gap.abs() <= 4.0).count() as f32
                / gaps.len().max(1) as f32,
        );
        println!(
            "  height ratio       p10 {:7.3}  median {:7.3}  p90 {:7.3}",
            at(&ratios, 0.10),
            at(&ratios, 0.50),
            at(&ratios, 0.90),
        );

        // The same question against the art as a whole. If the flat collision
        // tracks rendered geometry that simply is not road - rooftops,
        // canopies, the tops of walls - the gap collapses here even though it
        // stayed wide above, and the owning objects name what it is tracking.
        let mut art_cells = BTreeMap::<(i32, i32), Vec<usize>>::new();
        for (index, (triangle, _)) in visible_all.iter().enumerate() {
            let mut span = [(0i32, 0i32); 2];
            for axis in 0..2 {
                let low = triangle
                    .iter()
                    .fold(f32::INFINITY, |low, point| low.min(point[axis]));
                let high = triangle
                    .iter()
                    .fold(f32::NEG_INFINITY, |high, point| high.max(point[axis]));
                span[axis] = ((low / 16.0).floor() as i32, (high / 16.0).floor() as i32);
            }
            for x in span[0].0..=span[0].1 {
                for y in span[1].0..=span[1].1 {
                    art_cells.entry((x, y)).or_default().push(index);
                }
            }
        }
        let mut art_gaps = Vec::<f32>::new();
        let mut owners = BTreeMap::<&str, usize>::new();
        for triangle in original.iter().filter(|triangle| !triangle.barrier) {
            if up_component(&triangle.p).abs() < 0.985 {
                continue;
            }
            let centroid = [
                (triangle.p[0][0] + triangle.p[1][0] + triangle.p[2][0]) / 3.0,
                (triangle.p[0][1] + triangle.p[1][1] + triangle.p[2][1]) / 3.0,
                (triangle.p[0][2] + triangle.p[1][2] + triangle.p[2][2]) / 3.0,
            ];
            let cell = (
                (centroid[0] / 16.0).floor() as i32,
                (centroid[1] / 16.0).floor() as i32,
            );
            let Some(bucket) = art_cells.get(&cell) else {
                continue;
            };
            let mut best: Option<(f32, usize)> = None;
            for &index in bucket {
                let (art, owner) = &visible_all[index];
                let Some(height) =
                    surface_height::triangle_height_at_xy(art, [centroid[0], centroid[1]])
                else {
                    continue;
                };
                let gap = height - centroid[2];
                if best.is_none_or(|(previous, _)| gap.abs() < previous.abs()) {
                    best = Some((gap, *owner));
                }
            }
            let Some((gap, owner)) = best else {
                continue;
            };
            art_gaps.push(gap);
            if gap.abs() <= 0.5 {
                if let Some(name) = visible_owner.get(owner) {
                    *owners.entry(name.as_str()).or_default() += 1;
                }
            }
        }
        // Averaging over the whole set hides whatever structure the flags
        // carry. Cut the flat collision by flag bit and by material, and ask
        // each slice the same question: does it sit on the rendered road? A
        // slice that does is a ground layer; one that does not is something
        // else wearing the same chunk.
        let mut by_flag = BTreeMap::<String, (usize, usize)>::new();
        for triangle in original.iter().filter(|triangle| !triangle.barrier) {
            if up_component(&triangle.p).abs() < 0.985 {
                continue;
            }
            let centroid = [
                (triangle.p[0][0] + triangle.p[1][0] + triangle.p[2][0]) / 3.0,
                (triangle.p[0][1] + triangle.p[1][1] + triangle.p[2][1]) / 3.0,
                (triangle.p[0][2] + triangle.p[1][2] + triangle.p[2][2]) / 3.0,
            ];
            let Some(road) = road_index.nearest_height([centroid[0], centroid[1], -10_000.0])
            else {
                continue;
            };
            let near = (centroid[2] - road).abs() <= 1.0;
            let mut labels = Vec::<String>::new();
            for bit in 0..16u32 {
                if triangle.flags & (1 << bit) as u16 != 0 {
                    labels.push(format!("flag 0x{:04X}", 1u32 << bit));
                }
            }
            if labels.is_empty() {
                labels.push("no flags".to_string());
            }
            labels.push(format!("surface 0x{:04X}", triangle.surface & 0x00FF));
            for label in labels {
                let entry = by_flag.entry(label).or_default();
                entry.0 += 1;
                entry.1 += usize::from(near);
            }
        }
        println!();
        println!("Flat collision within 1 m of the rendered road, by flag:");
        let mut rows: Vec<(&String, &(usize, usize))> = by_flag.iter().collect();
        rows.sort_by_key(|(_, counts)| std::cmp::Reverse(counts.0));
        for (label, (total, near)) in rows.iter().take(14) {
            println!(
                "  {label:<16} {:6} triangles, {:5.1}% on the road",
                total,
                100.0 * *near as f32 / (*total).max(1) as f32,
            );
        }

        art_gaps.sort_by(f32::total_cmp);
        println!();
        println!("Flat collision against rendered geometry of any kind:");
        println!("  pairs                         {}", art_gaps.len());
        println!(
            "  height difference  p10 {:7.2}  median {:7.2}  p90 {:7.2} m",
            at(&art_gaps, 0.10),
            at(&art_gaps, 0.50),
            at(&art_gaps, 0.90),
        );
        println!(
            "  within 0.25 m {:5.1}%   within 1 m {:5.1}%   within 4 m {:5.1}%",
            100.0 * art_gaps.iter().filter(|gap| gap.abs() <= 0.25).count() as f32
                / art_gaps.len().max(1) as f32,
            100.0 * art_gaps.iter().filter(|gap| gap.abs() <= 1.0).count() as f32
                / art_gaps.len().max(1) as f32,
            100.0 * art_gaps.iter().filter(|gap| gap.abs() <= 4.0).count() as f32
                / art_gaps.len().max(1) as f32,
        );
        let mut ranked: Vec<(&&str, &usize)> = owners.iter().collect();
        ranked.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
        if !ranked.is_empty() {
            println!("  sitting within 0.5 m of:");
            for (name, count) in ranked.iter().take(10) {
                println!("    x{count:<5} {name}");
            }
        }
        println!();
    }

    // A scenery instance whose solid definition never resolved contributes no
    // triangles at all, so the probe would report bare ground where an object
    // plainly exists. Say so rather than letting it look like empty space.
    let unresolved_definitions: Vec<&(u32, String)> = region
        .sections
        .iter()
        .flat_map(|section| section.unresolved_definitions.iter())
        .collect();
    // And where the instances that referenced them would have been. This is
    // the only place the data says where an `ANM_*` group sits, because an
    // animation group has no solid and so never becomes a `SceneObject`.
    let unresolved_instances: Vec<&(String, [f32; 3])> = region
        .sections
        .iter()
        .flat_map(|section| section.unresolved_instances.iter())
        .collect();
    if !unresolved_instances.is_empty() {
        println!(
            "Instances dropped for want of a solid: {}",
            unresolved_instances.len()
        );
        for (name, position) in &unresolved_instances {
            println!(
                "  {:<34} at {:>9.1} {:>9.1} {:>8.2}",
                name, position[0], position[1], position[2]
            );
        }
        println!();
    }
    if !unresolved_definitions.is_empty() {
        println!(
            "Unresolved solid definitions: {} (these render and collide as nothing)",
            unresolved_definitions.len()
        );
        for (hash, name) in unresolved_definitions.iter().take(12) {
            println!("  {hash:08X} {name}");
        }
    }
    println!();

    // `name=SUBSTRING` answers the other half of the question: where is this
    // object, and what does its geometry look like? A drivable deck with no
    // horizontal face is invisible to a point query but very much present.
    for needle in &name_filters {
        println!("objects matching {needle}:");
        let mut found = 0usize;
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                if !object.scenery_name.to_ascii_uppercase().contains(needle) {
                    continue;
                }
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    // No mesh is not necessarily a fault: an `ANM_*` instance
                    // is an animation group rather than geometry, and its
                    // position is where the thing it drives belongs. Report it.
                    println!(
                        "  {:<34} (no mesh)  at {:.1} {:.1} {:.2}  flags {:04X}  \
                         hierarchy_key {:08X}  radius {:.1}  solid {:08X}",
                        object.scenery_name,
                        object.position[0],
                        object.position[1],
                        object.position[2],
                        object.flags,
                        object.hierarchy_key,
                        object.radius,
                        object.solid_hash,
                    );
                    continue;
                };
                let section_index_unused = ();
                let _ = section_index_unused;
                let mut bounds = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
                let mut horizontal = 0usize;
                let mut vertical = 0usize;
                for triple in mesh.indices.chunks_exact(3) {
                    let Some(corners) = triple
                        .iter()
                        .map(|index| mesh.vertices.get(*index as usize))
                        .collect::<Option<Vec<_>>>()
                    else {
                        continue;
                    };
                    let placed: [[f32; 3]; 3] = place_triangle(
                        &corners,
                        object,
                        world_scene::rotation_determinant(object.rotation),
                    );
                    for point in &placed {
                        for axis in 0..3 {
                            bounds.0[axis] = bounds.0[axis].min(point[axis]);
                            bounds.1[axis] = bounds.1[axis].max(point[axis]);
                        }
                    }
                    if up_component(&placed).abs() > 0.5 {
                        horizontal += 1;
                    } else {
                        vertical += 1;
                    }
                }
                // Solid vertices carry a colour the runtime currently
                // discards for textured draws. Where a family of objects
                // shares one texture and differs only here, this column is
                // the only place the difference lives. Reported per material
                // range, because the fixture body and the beam it carries are
                // different materials and averaging them says nothing.
                found += 1;
                for range in &mesh.materials {
                    let texture = region
                        .texture_for_section(section_index, range.texture_hash)
                        .map(|texture| texture.name.clone());
                    let alpha = world_semantics::world_alpha_mode(
                        &object.scenery_name,
                        &mesh.name,
                        texture.as_deref(),
                        range.shader,
                        range.flags,
                    );
                    let end = range.index_offset.saturating_add(range.index_count);
                    let Some(indices) = mesh.indices.get(range.index_offset..end) else {
                        continue;
                    };
                    let mut colours = BTreeMap::<u32, usize>::new();
                    for index in indices {
                        if let Some(vertex) = mesh.vertices.get(*index as usize) {
                            *colours.entry(vertex.colour).or_default() += 1;
                        }
                    }
                    let mut ranked: Vec<(&u32, &usize)> = colours.iter().collect();
                    ranked.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
                    let palette = ranked
                        .iter()
                        .take(3)
                        .map(|(colour, count)| format!("{:08X}x{count}", colour))
                        .collect::<Vec<_>>()
                        .join(" ");
                    println!(
                        "      {:<7} {:<24} {palette}",
                        match alpha {
                            world_semantics::WorldAlphaMode::Blend => "blend",
                            world_semantics::WorldAlphaMode::Cutout => "cutout",
                            world_semantics::WorldAlphaMode::OpaqueOrCutout => "opaque",
                        },
                        texture.unwrap_or_else(|| format!("{:08X}", range.texture_hash)),
                    );
                }
                println!(
                    "  {:<34} x {:.1}..{:.1}  y {:.1}..{:.1}  z {:.2}..{:.2}  horizontal={} vertical={}",
                    object.scenery_name,
                    bounds.0[0],
                    bounds.1[0],
                    bounds.0[1],
                    bounds.1[1],
                    bounds.0[2],
                    bounds.1[2],
                    horizontal,
                    vertical,
                );
                // The per-instance fields the scene carries beside the mesh.
                // `hierarchy_key` is the LOD-group candidate: if the detailed
                // mill parts and the impostor shell share one, an LOD rule can
                // pick between them and item 35 has an answer.
                println!(
                    "      flags {:04X}  hierarchy_key {:08X}  radius {:.1}  preculler {}  solid {:08X}",
                    object.flags,
                    object.hierarchy_key,
                    object.radius,
                    object.preculler_index,
                    object.solid_hash,
                );
            }
        }
        if found == 0 {
            println!("  none in this region");
        }
        println!();
    }

    // `unresolved` is the whole-region form of the per-point texture column:
    // every material binding with no texture behind it, which is exactly what
    // renders in the missing-material colour. This is the list the "purple
    // things" reports need.
    if name_filters.iter().any(|needle| needle == "UNRESOLVED") {
        let mut by_hash = BTreeMap::<u32, (BTreeMap<String, usize>, usize)>::new();
        let mut total_bindings = 0usize;
        let mut resolved_bindings = 0usize;
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for range in &mesh.materials {
                    total_bindings += 1;
                    if region
                        .texture_for_section(section_index, range.texture_hash)
                        .is_some()
                    {
                        resolved_bindings += 1;
                        continue;
                    }
                    let entry = by_hash.entry(range.texture_hash).or_default();
                    *entry.0.entry(object.scenery_name.clone()).or_default() += 1;
                    entry.1 += range.index_count / 3;
                }
            }
        }
        println!(
            "material bindings: {total_bindings}, resolved {resolved_bindings}, unresolved {}",
            total_bindings - resolved_bindings
        );
        for (hash, (owners, triangles)) in &by_hash {
            println!("  {hash:08X}  {triangles} triangles");
            let mut owners: Vec<_> = owners.iter().collect();
            owners.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
            for (name, count) in owners.iter().take(6) {
                println!("      x{count:<4} {name}");
            }
        }
        println!();
    }

    // `census` asks whether triangle winding can be trusted: if drive-surface
    // materials are overwhelmingly wound up-facing, then a downward normal
    // genuinely means a ceiling and can be rejected. If the split is near
    // even, winding carries no information and the unsigned test is all the
    // data supports.
    // `name=WALLS`: every object in the resident set that the body-collision
    // rule accepts, with its footprint and its largest near-vertical face.
    //
    // This is the question both invisible walls raised. Run 0033's neon sign
    // was closed by refusing `NEON` in the name, and run 0034's mill cannot
    // be: `XB_TheMillA_1a_MD_00` is a 258 x 199 x 108 m impostor of the steel
    // mill carrying 568 triangles and one texture, and two of its faces pass
    // through the street at ground level. What separates it from a wall a car
    // can really hit is its size, so this prints the sizes.
    if name_filters.iter().any(|needle| needle == "WALLS") {
        struct Body {
            footprint: f32,
            height: f32,
            largest_wall: f32,
            walls: usize,
            decks: usize,
            /// min x, max x, min y, max y, min z, max z over the whole object.
            extent: [f32; 6],
        }
        let mut bodies = BTreeMap::<String, Body>::new();
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for range in &mesh.materials {
                    let texture = region
                        .texture_for_section(section_index, range.texture_hash)
                        .map(|texture| texture.name.as_str());
                    if world_semantics::body_collision_role(
                        &object.scenery_name,
                        &mesh.name,
                        texture,
                    )
                    .is_none()
                    {
                        continue;
                    }
                    let end = range.index_offset.saturating_add(range.index_count);
                    let Some(indices) = mesh.indices.get(range.index_offset..end) else {
                        continue;
                    };
                    let determinant = world_scene::rotation_determinant(object.rotation);
                    for triple in indices.chunks_exact(3) {
                        let Some(corners) = triple
                            .iter()
                            .map(|index| mesh.vertices.get(*index as usize))
                            .collect::<Option<Vec<_>>>()
                        else {
                            continue;
                        };
                        let placed = place_triangle(&corners, object, determinant);
                        let normal = triangle_normal(&placed);
                        let length =
                            (normal[0] * normal[0] + normal[1] * normal[1] + normal[2] * normal[2])
                                .sqrt();
                        if length <= 1e-6 {
                            continue;
                        }
                        let area = 0.5 * length;
                        let wall = (normal[2] / length).abs() < WALL_UP_LIMIT;
                        let entry =
                            bodies
                                .entry(object.scenery_name.clone())
                                .or_insert_with(|| Body {
                                    footprint: 0.0,
                                    height: 0.0,
                                    largest_wall: 0.0,
                                    walls: 0,
                                    decks: 0,
                                    extent: [
                                        f32::INFINITY,
                                        f32::NEG_INFINITY,
                                        f32::INFINITY,
                                        f32::NEG_INFINITY,
                                        f32::INFINITY,
                                        f32::NEG_INFINITY,
                                    ],
                                });
                        let span = |axis: usize| {
                            let lo = placed.iter().map(|c| c[axis]).fold(f32::INFINITY, f32::min);
                            let hi = placed
                                .iter()
                                .map(|c| c[axis])
                                .fold(f32::NEG_INFINITY, f32::max);
                            (lo, hi)
                        };
                        let (x0, x1) = span(0);
                        let (y0, y1) = span(1);
                        let (z0, z1) = span(2);
                        entry.footprint = entry.footprint.max((x1 - x0).max(y1 - y0));
                        entry.height = entry.height.max(z1 - z0);
                        // The whole object's extent, which is a different
                        // question from its widest single face: the mill's
                        // blocking faces are 27 m wide and the object they
                        // belong to is 258 m across.
                        entry.extent[0] = entry.extent[0].min(x0);
                        entry.extent[1] = entry.extent[1].max(x1);
                        entry.extent[2] = entry.extent[2].min(y0);
                        entry.extent[3] = entry.extent[3].max(y1);
                        entry.extent[4] = entry.extent[4].min(z0);
                        entry.extent[5] = entry.extent[5].max(z1);
                        if wall {
                            entry.walls += 1;
                            entry.largest_wall = entry.largest_wall.max(area);
                        } else {
                            entry.decks += 1;
                        }
                    }
                }
            }
        }
        let mut rows: Vec<_> = bodies.into_iter().collect();
        rows.sort_by(|a, b| b.1.height.total_cmp(&a.1.height));
        println!(
            "colliding objects in this region: {} (widest triangle span, then tallest)",
            rows.len()
        );
        println!(
            "{:>9} {:>7} {:>7} {:>9} {:>7} {:>6} {:>6}  object",
            "wall m2", "face m", "rise m", "object xy", "obj z", "walls", "decks"
        );
        for (name, body) in rows.iter().take(25) {
            println!(
                "{:>9.1} {:>7.1} {:>7.1} {:>9.1} {:>7.1} {:>6} {:>6}  {name}",
                body.largest_wall,
                body.footprint,
                body.height,
                (body.extent[1] - body.extent[0]).max(body.extent[3] - body.extent[2]),
                body.extent[5] - body.extent[4],
                body.walls,
                body.decks
            );
        }
        println!();
    }

    if name_filters.iter().any(|needle| needle == "CENSUS") {
        let mut up = 0usize;
        let mut down = 0usize;
        let mut steep = 0usize;
        let mut down_owners = BTreeMap::<String, usize>::new();
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for range in &mesh.materials {
                    let texture = region
                        .texture_for_section(section_index, range.texture_hash)
                        .map(|texture| texture.name.as_str());
                    let object_mesh = format!("{} {}", object.scenery_name, mesh.name);
                    if surface_height::drive_surface_priority(&object_mesh, texture) == 0 {
                        continue;
                    }
                    let end = range.index_offset.saturating_add(range.index_count);
                    let Some(indices) = mesh.indices.get(range.index_offset..end) else {
                        continue;
                    };
                    for triple in indices.chunks_exact(3) {
                        let Some(corners) = triple
                            .iter()
                            .map(|index| mesh.vertices.get(*index as usize))
                            .collect::<Option<Vec<_>>>()
                        else {
                            continue;
                        };
                        let placed: [[f32; 3]; 3] = place_triangle(
                            &corners,
                            object,
                            world_scene::rotation_determinant(object.rotation),
                        );
                        let up_value = up_component(&placed);
                        if up_value >= 0.28 {
                            up += 1;
                        } else if up_value <= -0.28 {
                            down += 1;
                            *down_owners.entry(object.scenery_name.clone()).or_default() += 1;
                        } else {
                            steep += 1;
                        }
                    }
                }
            }
        }
        let total = up + down + steep;
        println!("drive-surface triangles in this region: {total}");
        println!(
            "  up-facing   {up} ({:.1}%)",
            100.0 * up as f32 / total.max(1) as f32
        );
        println!(
            "  down-facing {down} ({:.1}%)",
            100.0 * down as f32 / total.max(1) as f32
        );
        println!(
            "  too steep   {steep} ({:.1}%)",
            100.0 * steep as f32 / total.max(1) as f32
        );
        let mut owners: Vec<_> = down_owners.into_iter().collect();
        owners.sort_by_key(|(_, count)| std::cmp::Reverse(*count));
        for (name, count) in owners.iter().take(15) {
            println!("    down-facing on {name}: {count}");
        }
        println!();
    }

    for point in &points {
        let mut hits = Vec::<Hit>::new();

        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for range in &mesh.materials {
                    let texture = region
                        .texture_for_section(section_index, range.texture_hash)
                        .map(|texture| texture.name.clone());
                    let object_mesh = format!("{} {}", object.scenery_name, mesh.name);
                    let drive_priority =
                        surface_height::drive_surface_priority(&object_mesh, texture.as_deref());
                    let collision = world_semantics::body_collision_role(
                        &object.scenery_name,
                        &mesh.name,
                        texture.as_deref(),
                    );
                    let alpha_mode = world_semantics::world_alpha_mode(
                        &object.scenery_name,
                        &mesh.name,
                        texture.as_deref(),
                        range.shader,
                        range.flags,
                    );

                    let end = range.index_offset.saturating_add(range.index_count);
                    let Some(indices) = mesh.indices.get(range.index_offset..end) else {
                        continue;
                    };
                    for triple in indices.chunks_exact(3) {
                        let Some(points) = triple
                            .iter()
                            .map(|index| mesh.vertices.get(*index as usize))
                            .collect::<Option<Vec<_>>>()
                        else {
                            continue;
                        };
                        let placed: [[f32; 3]; 3] = place_triangle(
                            &points,
                            object,
                            world_scene::rotation_determinant(object.rotation),
                        );
                        let Some(height) = surface_height::triangle_height_at_xy(&placed, *point)
                        else {
                            continue;
                        };
                        hits.push(Hit {
                            height,
                            up: up_component(&placed),
                            object: object.scenery_name.clone(),
                            mesh: mesh.name.clone(),
                            texture: texture.clone(),
                            texture_hash: range.texture_hash,
                            drive_priority,
                            collision,
                            alpha_mode,
                            original: false,
                        });
                    }
                }
            }
        }

        let rendered = hits.len();
        for triangle in &original {
            let Some(height) = surface_height::triangle_height_at_xy(&triangle.p, *point) else {
                continue;
            };
            hits.push(Hit {
                height,
                up: up_component(&triangle.p),
                object: if triangle.barrier {
                    "(EXCLUDED 0x0200 BARRIER)".to_string()
                } else {
                    "(ORIGINAL COLLISION)".to_string()
                },
                mesh: format!(
                    "surface {:04X} flags {:04X}",
                    triangle.surface, triangle.flags
                ),
                texture: None,
                texture_hash: 0,
                // An accepted original polygon gets priority 1 on hardware,
                // below visible pavement: it is a fallback under gaps in the
                // visible mesh rather than the preferred surface.
                drive_priority: u8::from(triangle.drive),
                collision: None,
                alpha_mode: world_semantics::WorldAlphaMode::OpaqueOrCutout,
                original: true,
            });
        }

        hits.sort_by(|a, b| b.height.total_cmp(&a.height));
        println!(
            "({:.2}, {:.2}): {} surfaces ({} rendered, {} original collision)",
            point[0],
            point[1],
            hits.len(),
            rendered,
            hits.len() - rendered,
        );
        if hits.is_empty() {
            println!("  nothing at this XY at all - no rendered mesh, no original collision");
            println!();
            continue;
        }
        println!(
            "  {:>8} {:>6} {:>5} {:>10} {:>6}  {:<34} {}",
            "z", "up", "drive", "collision", "alpha", "object", "texture"
        );
        for hit in &hits {
            println!(
                "  {:>8.3} {:>6.2} {:>5} {:>10} {:>6}  {:<34} {}",
                hit.height,
                hit.up,
                hit.drive_priority,
                match hit.collision {
                    Some(world_semantics::BodyCollisionRole::Structural) => "structural",
                    Some(world_semantics::BodyCollisionRole::Rail) => "rail",
                    Some(world_semantics::BodyCollisionRole::Prop) => "prop",
                    None => "-",
                },
                match hit.alpha_mode {
                    world_semantics::WorldAlphaMode::Blend => "blend",
                    world_semantics::WorldAlphaMode::Cutout => "cutout",
                    world_semantics::WorldAlphaMode::OpaqueOrCutout => "opaque",
                },
                hit.object,
                match (&hit.texture, hit.original) {
                    (Some(name), _) => name.clone(),
                    (None, true) => hit.mesh.clone(),
                    (None, false) => format!("UNRESOLVED {:08X}", hit.texture_hash),
                },
            );
        }

        // An unresolved hash renders in the missing-material colour, so this
        // is the answer to "what is the purple thing here".
        let mut unresolved = BTreeMap::<u32, (String, usize)>::new();
        for hit in hits
            .iter()
            .filter(|hit| hit.texture.is_none() && !hit.original)
        {
            let entry = unresolved
                .entry(hit.texture_hash)
                .or_insert_with(|| (hit.object.clone(), 0));
            entry.1 += 1;
        }
        if !unresolved.is_empty() {
            println!("  unresolved here:");
            for (hash, (object, count)) in &unresolved {
                println!("    {hash:08X} x{count} first on {object}");
            }
        }
        println!();

        // The stack above is a footprint test, and a wall has no footprint:
        // its three vertices project to a line, so `triangle_height_at_xy`
        // rejects it and a vertical surface is invisible to the report. Both
        // invisible walls found on hardware so far - the harbour neon in run
        // 0033 and the mill in run 0034 - were exactly that, so the question
        // "what is standing here" needs its own pass.
        //
        // Near-vertical is |up| below 0.35, which is past 70 degrees from
        // flat. The radius is on the nearest vertex, not the centroid, because
        // the mill's blocking triangles run from 45 m down to the road and
        // their centroids are 20 m in the air.
        // Both thresholds take an override, because the useful radius depends
        // on how big the suspect is: the mill's blocking triangle has its
        // first vertex 7 m away and 26 m up, so finding it wants a wide net,
        // and the default is tuned for "what is the car touching".
        let wall_radius = env::var("DECKPROBE_WALL_RADIUS")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(WALL_RADIUS);
        let wall_up_limit = env::var("DECKPROBE_WALL_UP")
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(WALL_UP_LIMIT);
        let mut walls = Vec::<(f32, f32, String, String, Option<String>, [[f32; 3]; 3])>::new();
        for (section_index, section) in region.sections.iter().enumerate() {
            for object in &section.objects {
                let Some(mesh) = section.meshes.get(object.mesh_index) else {
                    continue;
                };
                for range in &mesh.materials {
                    let texture = region
                        .texture_for_section(section_index, range.texture_hash)
                        .map(|texture| texture.name.clone());
                    let collision = world_semantics::body_collision_role(
                        &object.scenery_name,
                        &mesh.name,
                        texture.as_deref(),
                    );
                    let end = range.index_offset.saturating_add(range.index_count);
                    let Some(indices) = mesh.indices.get(range.index_offset..end) else {
                        continue;
                    };
                    for triple in indices.chunks_exact(3) {
                        let Some(corners) = triple
                            .iter()
                            .map(|index| mesh.vertices.get(*index as usize))
                            .collect::<Option<Vec<_>>>()
                        else {
                            continue;
                        };
                        let placed = place_triangle(
                            &corners,
                            object,
                            world_scene::rotation_determinant(object.rotation),
                        );
                        let up = up_component(&placed);
                        if up.abs() >= wall_up_limit {
                            continue;
                        }
                        // Nearest vertex, or zero when the face's own XY box
                        // covers the point. The vertex test alone misses a
                        // wall bigger than the radius: the mill's blocking
                        // faces span 131 m, so their corners are far outside
                        // any sane radius while the face itself runs straight
                        // through where the car stopped.
                        let inside = (0..2).all(|axis| {
                            let low = placed
                                .iter()
                                .map(|corner| corner[axis])
                                .fold(f32::INFINITY, f32::min);
                            let high = placed
                                .iter()
                                .map(|corner| corner[axis])
                                .fold(f32::NEG_INFINITY, f32::max);
                            point[axis] >= low && point[axis] <= high
                        });
                        let near = if inside {
                            0.0
                        } else {
                            placed
                                .iter()
                                .map(|corner| {
                                    ((corner[0] - point[0]).powi(2)
                                        + (corner[1] - point[1]).powi(2))
                                    .sqrt()
                                })
                                .fold(f32::INFINITY, f32::min)
                        };
                        if near > wall_radius {
                            continue;
                        }
                        walls.push((
                            near,
                            up,
                            format!(
                                "{}{}",
                                object.scenery_name,
                                match collision {
                                    Some(world_semantics::BodyCollisionRole::Structural) =>
                                        " [structural]",
                                    Some(world_semantics::BodyCollisionRole::Rail) => " [rail]",
                                    Some(world_semantics::BodyCollisionRole::Prop) => " [prop]",
                                    None => " [no collision]",
                                }
                            ),
                            mesh.name.clone(),
                            texture.clone(),
                            placed,
                        ));
                    }
                }
            }
        }
        walls.sort_by(|a, b| a.0.total_cmp(&b.0));
        println!(
            "  near-vertical surfaces within {wall_radius:.0} m (|up| < {wall_up_limit:.2}): {}",
            walls.len()
        );
        for (near, up, object, mesh, texture, placed) in walls.iter().take(WALL_REPORT) {
            println!(
                "    {near:>6.2} m  up {up:>5.2}  z {:>7.2}..{:>7.2}  span {:>6.1}  \
                 {object} / {mesh} / {}",
                placed
                    .iter()
                    .map(|corner| corner[2])
                    .fold(f32::INFINITY, f32::min),
                placed
                    .iter()
                    .map(|corner| corner[2])
                    .fold(f32::NEG_INFINITY, f32::max),
                (0..2)
                    .map(|axis| {
                        placed
                            .iter()
                            .map(|corner| corner[axis])
                            .fold(f32::NEG_INFINITY, f32::max)
                            - placed
                                .iter()
                                .map(|corner| corner[axis])
                                .fold(f32::INFINITY, f32::min)
                    })
                    .fold(0.0f32, f32::max),
                texture.clone().unwrap_or_else(|| "UNRESOLVED".to_string()),
            );
        }
        println!();
    }

    Ok(())
}
