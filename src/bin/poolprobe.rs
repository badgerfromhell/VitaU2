//! Where does the headlamps' pool land, and which of it does the runtime
//! light? (Items 57 and 92, the "dark spots" after run 0071.)
//!
//! At a place and heading out of a run log, this builds view 9's projector
//! as the runtime does (`headlight_pool::Projector`, the car's origin on the
//! ground plus the ride height given), reads the cooked records around it,
//! and weighs every world triangle the beam reaches: its area times the
//! pool's strength at its centre. The sums are split by the pass the
//! runtime draws the triangle in (opaque, cutout, blend, backdrop, props and
//! animated parts) and by whether the pool pass draws it
//! (`region_cook::batch_takes_light_pass`), so a surface that the beam
//! reaches and the pool leaves dark shows up by texture.
//!
//! Usage:
//!   poolprobe <cooked-dir> <fingerprint-hex> <game-root> <x> <y> <z> <heading-deg>
//!             [--origin-up 0.3] [--list 12]

#![allow(dead_code)]

#[path = "../car_light.rs"]
mod car_light;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[path = "../collision_source.rs"]
mod collision_source;
#[path = "../crc32.rs"]
mod crc32;
#[path = "../drivable_sections.rs"]
#[allow(dead_code)]
mod drivable_sections;
#[path = "../drive_backing.rs"]
mod drive_backing;
#[path = "../headlight_pool.rs"]
mod headlight_pool;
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

use record_cook::Wants;
use std::collections::BTreeMap;
use std::env;
use std::fs;

const USAGE: &str = "Usage: poolprobe <cooked-dir> <fingerprint-hex> <game-root> <x> <y> <z> \
<heading-deg> [--origin-up 0.3] [--list 12]";

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum Pass {
    Opaque,
    Cutout,
    Blend,
    Backdrop,
    Prop,
    AnimPart,
    Untextured,
}

#[derive(Default, Clone, Copy)]
struct Weight {
    triangles: usize,
    area: f32,
    lit: f32,
    upward_lit: f32,
}

impl Weight {
    fn add(&mut self, area: f32, lit: f32, upward: bool) {
        self.triangles += 1;
        self.area += area;
        self.lit += lit;
        if upward {
            self.upward_lit += lit;
        }
    }
}

fn main() {
    let args = env::args().skip(1).collect::<Vec<_>>();
    let mut positional = Vec::new();
    let mut origin_up = 0.3f32;
    let mut list = 12usize;
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        match arg.as_str() {
            "--origin-up" => origin_up = rest.next().and_then(|v| v.parse().ok()).expect(USAGE),
            "--list" => list = rest.next().and_then(|v| v.parse().ok()).expect(USAGE),
            other => positional.push(other.to_string()),
        }
    }
    if positional.len() != 7 {
        eprintln!("{USAGE}");
        std::process::exit(2);
    }
    let fingerprint = u64::from_str_radix(&positional[1], 16).expect("fingerprint hex");
    let number = |at: usize| positional[at].parse::<f32>().expect(USAGE);
    let (x, y, z, heading) = (number(3), number(4), number(5), number(6).to_radians());

    let (packs, _) = region_cook::load_global_texture_packs(&positional[2]);
    let hash = car_materials::bstring_hash("HEADLIGHTS");
    let (width, height, rgba) =
        world_texture_decode::find_argb_in_packs(&packs, hash).expect("HEADLIGHTS");
    let headlights =
        headlight_pool::Grey::from_rgba(usize::from(width), usize::from(height), &rgba, 0)
            .expect("HEADLIGHTS grey");
    let clip = headlight_pool::clip_image();

    // The log's position is the car's origin; `origin_up` puts it above the
    // ground the log's z was measured at, when that is the ground.
    let origin = [x, y, z + origin_up];
    let forward = [heading.cos(), heading.sin(), 0.0];
    let projector =
        headlight_pool::Projector::new(origin, forward, [0.0, 0.0, 1.0]).expect("projector");
    println!(
        "eye {:.2} {:.2} {:.2}, heading {:.1} degrees",
        projector.eye[0],
        projector.eye[1],
        projector.eye[2],
        heading.to_degrees()
    );

    let mut by_pass = BTreeMap::<(Pass, bool), Weight>::new();
    // Upward faces in the beam, for the census of surfaces stacked within a
    // few centimetres of each other (a decal on a road).
    let mut upward_faces = Vec::<([[f32; 3]; 3], String)>::new();
    let mut by_texture = BTreeMap::<(Pass, bool, String), Weight>::new();
    let mut records = 0usize;
    for record in 0..400usize {
        let Ok(bytes) = fs::read(record_cook::record_path(
            &positional[0],
            record,
            fingerprint,
        )) else {
            continue;
        };
        let Ok(cooked) = record_cook::decode_record_wants(&bytes, fingerprint, Wants::VISUAL)
        else {
            continue;
        };
        let (low, high) = cooked.rect;
        let reach = headlight_pool::REACH + 60.0;
        if x < low[0] - reach || x > high[0] + reach || y < low[1] - reach || y > high[1] + reach {
            continue;
        }
        records += 1;
        let world = &cooked.retained;
        for batch in &world.batches {
            if !projector.may_reach(batch.center, batch.radius) {
                continue;
            }
            let pass = if batch.texture.is_none() {
                Pass::Untextured
            } else if batch.backdrop {
                Pass::Backdrop
            } else if batch.prop.is_some() {
                Pass::Prop
            } else if batch.anim_part.is_some() {
                Pass::AnimPart
            } else if batch.alpha_mode == world_semantics::WorldAlphaMode::Blend as u8 {
                Pass::Blend
            } else if batch.alpha_mode == world_semantics::WorldAlphaMode::Cutout as u8 {
                Pass::Cutout
            } else {
                Pass::Opaque
            };
            let pooled = region_cook::batch_takes_light_pass(batch);
            let name = batch
                .texture
                .and_then(|slot| cooked.texture_refs.get(slot))
                .map_or("-".to_string(), |texture| texture.name.clone());
            let vertices = if batch.texture.is_some() {
                world
                    .textured_vertices
                    .get(batch.vertex_offset..batch.vertex_offset + batch.vertex_count)
                    .map(|span| span.iter().map(|v| [v.x, v.y, v.z]).collect::<Vec<_>>())
            } else {
                world
                    .colored_vertices
                    .get(batch.vertex_offset..batch.vertex_offset + batch.vertex_count)
                    .map(|span| span.iter().map(|v| [v.x, v.y, v.z]).collect::<Vec<_>>())
            };
            let Some(vertices) = vertices else {
                continue;
            };
            for tri in vertices.chunks_exact(3) {
                let (a, b, c) = (tri[0], tri[1], tri[2]);
                let ab = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
                let ac = [c[0] - a[0], c[1] - a[1], c[2] - a[2]];
                let n = [
                    ab[1] * ac[2] - ab[2] * ac[1],
                    ab[2] * ac[0] - ab[0] * ac[2],
                    ab[0] * ac[1] - ab[1] * ac[0],
                ];
                let twice = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
                if twice < 1e-6 {
                    continue;
                }
                let area = 0.5 * twice;
                let upward = (n[2] / twice).abs() > 0.8;
                // The strength at the corners and the centre, averaged.
                let centre: [f32; 3] = std::array::from_fn(|k| (a[k] + b[k] + c[k]) / 3.0);
                let lit = [a, b, c, centre]
                    .iter()
                    .map(|&p| headlight_pool::strength(&projector, &headlights, &clip, p))
                    .sum::<f32>()
                    / 4.0;
                if lit <= 0.0 {
                    continue;
                }
                if upward && pooled {
                    upward_faces.push(([a, b, c], name.clone()));
                }
                by_pass
                    .entry((pass, pooled))
                    .or_default()
                    .add(area, area * lit, upward);
                by_texture
                    .entry((pass, pooled, name.clone()))
                    .or_default()
                    .add(area, area * lit, upward);
            }
        }
    }
    println!("{records} records in reach");
    let total: f32 = by_pass.values().map(|w| w.lit).sum();
    println!("lit area {total:.1} m2 (area x strength)");
    for ((pass, pooled), weight) in &by_pass {
        println!(
            "  {:<10} {:<9} {:>6} triangles {:>8.1} m2, lit {:>7.1} ({:>5.1}%), upward {:>7.1}",
            format!("{pass:?}"),
            if *pooled { "pooled" } else { "not" },
            weight.triangles,
            weight.area,
            weight.lit,
            100.0 * weight.lit / total.max(1e-6),
            weight.upward_lit,
        );
    }
    // Stacks: on a 0.25 m grid over the beam's ground, the lit upward faces
    // over each point, and how many points hold two within 5 cm.
    let mut cells = std::collections::HashMap::<(i32, i32), Vec<(f32, usize)>>::new();
    for (face_index, (face, _)) in upward_faces.iter().enumerate() {
        let lo = [0, 1].map(|k| face.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min));
        let hi = [0, 1].map(|k| face.iter().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max));
        let (x0, y0) = ((lo[0] / 0.25).floor() as i32, (lo[1] / 0.25).floor() as i32);
        let (x1, y1) = ((hi[0] / 0.25).ceil() as i32, (hi[1] / 0.25).ceil() as i32);
        for cy in y0..=y1 {
            for cx in x0..=x1 {
                let q = [cx as f32 * 0.25 + 0.125, cy as f32 * 0.25 + 0.125];
                let [a, b, c] = *face;
                let d = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
                if d.abs() < 1e-9 {
                    continue;
                }
                let s = ((q[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (q[1] - a[1])) / d;
                let t = ((b[0] - a[0]) * (q[1] - a[1]) - (q[0] - a[0]) * (b[1] - a[1])) / d;
                if s < 0.0 || t < 0.0 || s + t > 1.0 {
                    continue;
                }
                let z = a[2] + s * (b[2] - a[2]) + t * (c[2] - a[2]);
                let p = [q[0], q[1], z];
                if headlight_pool::strength(&projector, &headlights, &clip, p) <= 0.0 {
                    continue;
                }
                cells.entry((cx, cy)).or_default().push((z, face_index));
            }
        }
    }
    let mut stacked = 0usize;
    let mut stack_pairs = BTreeMap::<(String, String), usize>::new();
    for faces in cells.values_mut() {
        faces.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut hit = false;
        for pair in faces.windows(2) {
            let gap = pair[1].0 - pair[0].0;
            if gap < 0.05 && pair[0].1 != pair[1].1 {
                hit = true;
                let below = upward_faces[pair[0].1].1.clone();
                let above = upward_faces[pair[1].1].1.clone();
                *stack_pairs.entry((above, below)).or_default() += 1;
            }
        }
        stacked += usize::from(hit);
    }
    println!(
        "{} lit ground points of 0.25 m, {} with two faces within 5 cm",
        cells.len(),
        stacked
    );
    let mut pairs = stack_pairs.into_iter().collect::<Vec<_>>();
    pairs.sort_by(|a, b| b.1.cmp(&a.1));
    for ((above, below), count) in pairs.iter().take(8) {
        println!("  {count:>6} {above} over {below}");
    }
    let mut ranked = by_texture.into_iter().collect::<Vec<_>>();
    ranked.sort_by(|a, b| b.1.lit.total_cmp(&a.1.lit));
    println!("the textures the pool reaches, most lit first:");
    for ((pass, pooled, name), weight) in ranked.iter().take(list) {
        println!(
            "  {:<24} {:<10} {:<6} lit {:>7.1} ({:>5.1}%), upward {:>7.1}",
            name,
            format!("{pass:?}"),
            if *pooled { "pooled" } else { "not" },
            weight.lit,
            100.0 * weight.lit / total.max(1e-6),
            weight.upward_lit,
        );
    }
}
