//! What does the cook this tree makes hold that a cook on disk does not, and
//! what has it lost? (Before a cook is asked for: nothing is written.)
//!
//! Cooks a region in memory (`cook_driver::Inputs::cook_in_memory`), a
//! dozen records at once, and compares each record with its file in an older
//! cook's folder by what it holds rather than by its bytes, so a change of
//! batching alone shows no difference in the scene:
//!
//! - the drawn triangles, each its three corners, UVs and lights with its
//!   texture, pass, tint, scene, barrier, detail and the prop or part it
//!   belongs to;
//! - the physics triangles, every field of them;
//! - the flares, lamps, effects, props and animated parts.
//!
//! For each record that differs it prints the triangles gained and lost by
//! kind, and the batches, the file, the vertex and the texture bytes before
//! and after; then the totals, the largest records of both cooks, and how
//! the batches of each pass moved. `--where` lists where each record's
//! gained and lost triangles stand.
//!
//! Usage:
//!   cookdiff <L4R?.BUN> <STREAML4R?.BUN> <game-root> <old-cooked-dir>
//!            [--only C4,C97] [--jobs 12] [--where]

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
#[allow(dead_code)]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../dyno_rollers.rs"]
#[allow(dead_code)]
mod dyno_rollers;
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
#[path = "../scenery_woosh.rs"]
#[allow(dead_code)]
mod scenery_woosh;
#[path = "../sky.rs"]
mod sky;
#[path = "../smokeables.rs"]
mod smokeables;
#[path = "../surface_height.rs"]
mod surface_height;
#[path = "../texture_anim.rs"]
#[allow(dead_code)]
mod texture_anim;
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

use collision_source::CollisionSourceNames;
use record_cook::CookedRecord;
use region_geometry::PhysicsTri;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::env;
use std::fs;
use std::hash::{Hash, Hasher};
use std::path::Path;

const USAGE: &str = "Usage: cookdiff <L4R?.BUN> <STREAML4R?.BUN> <game-root> <old-cooked-dir> \
     [--only NAME,...] [--jobs N] [--where]";

/// A triangle's key and where it stands, for the count and the places.
struct Tri {
    key: u64,
    kind: String,
    centre: [f32; 3],
}

fn hashed(parts: impl Hash) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    parts.hash(&mut hasher);
    hasher.finish()
}

fn centre(p: &[[f32; 3]; 3]) -> [f32; 3] {
    std::array::from_fn(|k| (p[0][k] + p[1][k] + p[2][k]) / 3.0)
}

const PASSES: [&str; 3] = ["opaque", "cutout", "added"];

/// The drawn triangles of a record, the batch they are in left out.
fn drawn(cooked: &CookedRecord) -> Vec<Tri> {
    let mut out = Vec::with_capacity(cooked.render_triangle_count);
    for batch in &cooked.retained.batches {
        let texture = batch
            .texture
            .and_then(|slot| cooked.texture_refs.get(slot))
            .map(|texture| texture.hash);
        let state = hashed((
            texture,
            batch.alpha_mode,
            batch.backdrop,
            batch.tint,
            batch.prop,
            batch.anim_part,
            batch.barrier,
            batch.lod,
            batch.section,
            batch.cube_hidden,
        ));
        let range = batch.vertex_offset..batch.vertex_offset + batch.vertex_count;
        let kind = PASSES
            .get(usize::from(batch.alpha_mode))
            .unwrap_or(&"?")
            .to_string();
        if batch.texture.is_some() {
            let lights = &cooked.retained.vertex_lights[range.clone()];
            for (corners, light) in cooked.retained.textured_vertices[range]
                .chunks_exact(3)
                .zip(lights.chunks_exact(3))
            {
                let bits: Vec<[u32; 5]> = corners
                    .iter()
                    .map(|v| [v.x, v.y, v.z, v.u, v.v].map(f32::to_bits))
                    .collect();
                out.push(Tri {
                    key: hashed((state, bits, light)),
                    kind: kind.clone(),
                    centre: centre(&std::array::from_fn(|k| {
                        [corners[k].x, corners[k].y, corners[k].z]
                    })),
                });
            }
        } else {
            for corners in cooked.retained.colored_vertices[range].chunks_exact(3) {
                let bits: Vec<[u32; 4]> = corners
                    .iter()
                    .map(|v| [v.x.to_bits(), v.y.to_bits(), v.z.to_bits(), v.color])
                    .collect();
                out.push(Tri {
                    key: hashed((state, bits)),
                    kind: format!("{kind} untextured"),
                    centre: centre(&std::array::from_fn(|k| {
                        [corners[k].x, corners[k].y, corners[k].z]
                    })),
                });
            }
        }
    }
    out
}

/// The physics triangles, by what stands them.
fn solid(physics: &[PhysicsTri], names: &CollisionSourceNames) -> Vec<Tri> {
    physics
        .iter()
        .map(|t| {
            let kind = if t.original_collision {
                format!(
                    "original {:04X}{}",
                    t.collision_flags,
                    if t.body_collision { " wall" } else { "" }
                )
            } else if t.body_collision {
                "drawn wall".to_string()
            } else {
                "drawn ground".to_string()
            };
            Tri {
                key: hashed((
                    t.p.map(|corner| corner.map(f32::to_bits)),
                    (t.drive_surface, t.drive_surface_priority),
                    (t.body_collision, t.body_one_sided, t.body_ledge_departure),
                    (t.collision_source, names.lookup(t.collision_source)),
                    t.original_collision,
                    (t.collision_surface, t.collision_flags),
                    (t.collision_material, t.collision_reference_flags),
                    t.barrier,
                )),
                kind,
                centre: centre(&t.p),
            }
        })
        .collect()
}

/// What `new` has that `old` has not, repeats counted.
fn beyond<'a>(new: &'a [Tri], old: &[Tri]) -> Vec<&'a Tri> {
    let mut left = HashMap::<u64, usize>::new();
    for tri in old {
        *left.entry(tri.key).or_default() += 1;
    }
    new.iter()
        .filter(|tri| match left.get_mut(&tri.key) {
            Some(count) if *count > 0 => {
                *count -= 1;
                false
            }
            _ => true,
        })
        .collect()
}

fn kinds(tris: &[&Tri]) -> String {
    let mut count = BTreeMap::<&str, usize>::new();
    for tri in tris {
        *count.entry(&tri.kind).or_default() += 1;
    }
    count
        .iter()
        .map(|(kind, count)| format!("{count} {kind}"))
        .collect::<Vec<_>>()
        .join(", ")
}

/// The 32 m cells a list of triangles stands in, and how many in each.
fn places(tris: &[&Tri]) -> String {
    let mut cells = BTreeMap::<(i32, i32), (usize, [f32; 2])>::new();
    for tri in tris {
        let cell = cells
            .entry((
                (tri.centre[0] / 32.0).floor() as i32,
                (tri.centre[1] / 32.0).floor() as i32,
            ))
            .or_insert((0, [0.0; 2]));
        cell.0 += 1;
        cell.1[0] += tri.centre[0];
        cell.1[1] += tri.centre[1];
    }
    cells
        .values()
        .map(|(count, sum)| {
            format!(
                "{count} at ({:.0}, {:.0})",
                sum[0] / *count as f32,
                sum[1] / *count as f32
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// What a record costs.
#[derive(Clone, Default)]
struct Cost {
    file: usize,
    batches: [usize; 3],
    triangles: usize,
    vertex_bytes: usize,
    texture_bytes: usize,
    physics: usize,
    physics_bytes: usize,
}

impl Cost {
    fn of(cooked: &CookedRecord, file: usize) -> Self {
        let mut batches = [0; 3];
        for batch in &cooked.retained.batches {
            batches[usize::from(batch.alpha_mode).min(2)] += 1;
        }
        Self {
            file,
            batches,
            triangles: cooked.render_triangle_count,
            vertex_bytes: cooked.gpu_vertex_bytes(),
            texture_bytes: cooked
                .texture_refs
                .iter()
                .map(|t| cook_driver::uploaded_bytes(t.format, t.width, t.height))
                .sum(),
            physics: cooked.physics.len(),
            physics_bytes: cooked.physics_bytes(),
        }
    }

    fn memory(&self) -> usize {
        self.vertex_bytes + self.texture_bytes + self.physics_bytes
    }

    fn add(&mut self, other: &Cost) {
        self.file += other.file;
        for (sum, count) in self.batches.iter_mut().zip(other.batches) {
            *sum += count;
        }
        self.triangles += other.triangles;
        self.vertex_bytes += other.vertex_bytes;
        self.texture_bytes += other.texture_bytes;
        self.physics += other.physics;
        self.physics_bytes += other.physics_bytes;
    }
}

impl std::fmt::Display for Cost {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "file {} KiB, {} batches ({} opaque, {} cutout, {} added), {} triangles, \
             vertices {} KiB, textures {} KiB, {} physics ({} KiB)",
            self.file / 1024,
            self.batches.iter().sum::<usize>(),
            self.batches[0],
            self.batches[1],
            self.batches[2],
            self.triangles,
            self.vertex_bytes / 1024,
            self.texture_bytes / 1024,
            self.physics,
            self.physics_bytes / 1024
        )
    }
}

/// The old cook's fingerprint for this region: the one whose records are
/// most like `targets`.
fn old_fingerprint(dir: &str, targets: &[usize]) -> Option<u64> {
    let wanted: BTreeSet<usize> = targets.iter().copied().collect();
    let mut sets = HashMap::<u64, BTreeSet<usize>>::new();
    for entry in fs::read_dir(dir).ok()?.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let Some((record, hex)) = name
            .strip_suffix(".vrec")
            .and_then(|stem| stem.strip_prefix("rec-"))
            .and_then(|stem| stem.split_once('-'))
        else {
            continue;
        };
        if let (Ok(record), Ok(fingerprint)) =
            (record.parse::<usize>(), u64::from_str_radix(hex, 16))
        {
            sets.entry(fingerprint).or_default().insert(record);
        }
    }
    sets.into_iter()
        .max_by_key(|(_, set)| {
            1_000_000 * set.intersection(&wanted).count() / set.union(&wanted).count().max(1)
        })
        .map(|(fingerprint, _)| fingerprint)
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let mut positional = Vec::new();
    let (mut only, mut jobs, mut where_) = (Vec::<String>::new(), 12usize, false);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--only" => {
                only = args
                    .next()
                    .ok_or(USAGE)?
                    .split(',')
                    .map(|name| name.trim().to_uppercase())
                    .collect()
            }
            "--jobs" => jobs = args.next().ok_or(USAGE)?.parse()?,
            "--where" => where_ = true,
            _ => positional.push(arg),
        }
    }
    let [bundle, stream, game, old_dir] = positional.as_slice() else {
        return Err(USAGE.into());
    };
    let inputs = cook_driver::Inputs::load(
        track_region::for_bundle(bundle),
        Path::new(bundle),
        Path::new(stream),
        Path::new(game),
        &mut |line| println!("{line}"),
    )?;
    let targets = inputs.targets(None, &only, &mut |line| println!("{line}"));
    let all = inputs.targets(None, &[], &mut |_| {});
    let old = old_fingerprint(old_dir, &all).ok_or("no cook in the old folder")?;
    let memory = inputs.cook_in_memory(&targets, jobs)?;
    println!(
        "{} records cooked in memory as {:016X}, against {old:016X} in {old_dir}",
        memory.files.len(),
        memory.fingerprint
    );

    let mut total = [Cost::default(), Cost::default()];
    let mut largest = [Vec::new(), Vec::new()];
    let (mut same, mut scene_same) = (0, 0);
    let mut sums = [0usize; 4];
    for (&record, file) in &memory.files {
        let new = record_cook::decode_record(file, memory.fingerprint)?;
        let new_cost = Cost::of(&new, file.len());
        total[1].add(&new_cost);
        largest[1].push((new_cost.memory(), new.name.clone(), new_cost.clone()));
        let path = record_cook::record_path(old_dir, record, old);
        let Ok(bytes) = fs::read(&path) else {
            println!("{record} {}: not in the old cook; {new_cost}", new.name);
            continue;
        };
        let before = record_cook::decode_record(&bytes, old)?;
        let old_cost = Cost::of(&before, bytes.len());
        total[0].add(&old_cost);
        largest[0].push((old_cost.memory(), before.name.clone(), old_cost.clone()));

        let (now, then) = (drawn(&new), drawn(&before));
        let (gained, lost) = (beyond(&now, &then), beyond(&then, &now));
        let (walls, had) = (
            solid(&new.physics, &new.names),
            solid(&before.physics, &before.names),
        );
        let (stood, fell) = (beyond(&walls, &had), beyond(&had, &walls));
        for (sum, list) in sums.iter_mut().zip([&gained, &lost, &stood, &fell]) {
            *sum += list.len();
        }
        let mut others = Vec::new();
        for (name, differs) in [
            ("flares", new.flares != before.flares),
            ("lamps", new.lamps != before.lamps),
            ("effects", new.effects != before.effects),
            ("props", new.props != before.props),
            ("animated parts", new.anim_parts != before.anim_parts),
            ("rectangle", new.rect != before.rect),
        ] {
            if differs {
                others.push(name);
            }
        }
        if new.flares.len() != before.flares.len() {
            others.push("the flares' count");
        }
        let scene = gained.is_empty()
            && lost.is_empty()
            && stood.is_empty()
            && fell.is_empty()
            && others.is_empty();
        if scene {
            scene_same += 1;
            same +=
                usize::from(new_cost.batches == old_cost.batches && new_cost.file == old_cost.file);
            continue;
        }
        println!("{record} {}:", new.name);
        for (what, list) in [
            ("drawn, gained", &gained),
            ("drawn, lost", &lost),
            ("physics, gained", &stood),
            ("physics, lost", &fell),
        ] {
            if list.is_empty() {
                continue;
            }
            println!("    {what}: {}", kinds(list));
            if where_ {
                println!("        {}", places(list));
            }
        }
        if !others.is_empty() {
            println!("    differs: {}", others.join(", "));
        }
        if new.supplements != before.supplements {
            println!(
                "    supplements {:?}, were {:?}",
                new.supplements, before.supplements
            );
        }
        println!("    was {old_cost}\n    is  {new_cost}");
    }
    println!(
        "{scene_same} records hold the same scene and physics ({same} of them in as many batches \
         and bytes); triangles drawn: {} gained, {} lost; physics: {} gained, {} lost",
        sums[0], sums[1], sums[2], sums[3]
    );
    for (what, cost) in ["was", "is "].iter().zip(&total) {
        println!("total {what} {cost}");
    }
    for (what, list) in ["was", "is "].iter().zip(&mut largest) {
        list.sort_by(|a, b| b.0.cmp(&a.0));
        for (bytes, name, cost) in list.iter().take(3) {
            println!("largest {what} {name} {} KiB: {cost}", bytes / 1024);
        }
    }
    Ok(())
}
