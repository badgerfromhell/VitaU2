//! Which texture does every material run inside a lamp part actually bind,
//! and over what UV range does it read it?
//!
//! Reported from hardware after v47: there is branding on the tail light.
//! The lamp lens and shell are bound by a name derived from the part
//! (`car_materials::lamp_texture_name`), but that is only a **fallback**.
//! `player_car::append_part` takes the run's own `0x00134012` hash first and
//! falls back to the derived name only when that hash resolves nowhere:
//!
//! ```text
//! let texture = texture_slots.get(&material.hash).copied().or_else(|| {
//!     let name = car_materials::lamp_texture_name(&part.name, surface)?;
//!     ...
//! });
//! ```
//!
//! So a run sitting inside a `BRAKELIGHT` part that carries a resolvable
//! texture hash of its own binds that, whatever the lamp naming says. A v43
//! entry found `240SX_BADGING` (128x64) binding to `240SX_KIT00_TRUNK_A`,
//! and `lamp_texture_name` documents that half of a split tail light rides
//! on the boot lid (`_TR`, `_TRUN`, `_TRUNK`). If the badging run and the
//! tail light's trunk half share a part, that is the branding.
//!
//! The UV bounds are here for the other candidate: a run whose UVs span the
//! whole 0..1 of a texture whose art only occupies a corner will drag the
//! rest of the sheet across the lens. The chrome ring is the known case of
//! the opposite, a whole run at one UV speck.
//!
//! Usage:
//!   lampuvprobe <CARS dir> <GLOBALB.BUN> [CAR ...]
//!
//! With no car names, every car folder that parses is censused and only the
//! lamp parts that bind something unexpected are printed.

#![allow(dead_code)]

#[path = "../car_body.rs"]
mod car_body;
#[allow(dead_code)]
#[path = "../car_carbon.rs"]
mod car_carbon;
#[allow(dead_code)]
#[path = "../car_damage.rs"]
mod car_damage;
#[path = "../car_decals.rs"]
mod car_decals;
#[allow(dead_code)]
#[path = "../car_hood.rs"]
mod car_hood;
#[path = "../car_hull.rs"]
#[allow(dead_code)]
mod car_hull;
#[path = "../car_light.rs"]
#[allow(dead_code)]
mod car_light;
#[allow(dead_code)]
#[path = "../car_lod.rs"]
mod car_lod;
#[path = "../car_markers.rs"]
mod car_markers;
#[path = "../car_materials.rs"]
mod car_materials;
#[path = "../car_openings.rs"]
#[allow(dead_code)]
mod car_openings;
#[path = "../car_paint.rs"]
mod car_paint;
#[path = "../car_parts_db.rs"]
mod car_parts_db;
#[allow(dead_code)]
#[path = "../car_rating.rs"]
mod car_rating;
#[path = "../car_rims.rs"]
mod car_rims;
#[path = "../car_suspension.rs"]
mod car_suspension;
#[path = "../car_trunk_audio.rs"]
#[allow(dead_code)]
mod car_trunk_audio;
#[path = "../car_vinyls.rs"]
mod car_vinyls;
#[path = "../geometry_pieces.rs"]
mod geometry_pieces;
#[allow(dead_code)]
#[path = "../language.rs"]
mod language;
#[path = "../player_car.rs"]
mod player_car;
#[path = "../shop_prices.rs"]
mod shop_prices;
#[path = "../sky.rs"]
#[allow(dead_code)]
mod sky;
#[allow(dead_code)]
#[path = "../world_anim.rs"]
mod world_anim;
#[path = "../world_texture_decode.rs"]
#[allow(dead_code)]
mod world_texture_decode;
#[path = "../world_tpk.rs"]
#[allow(dead_code)]
mod world_tpk;

use car_materials::SurfaceClass;
use std::collections::{BTreeMap, BTreeSet};
use std::env;
use std::fs;

/// Part names whose runs are worth reporting.
const LAMP_TOKENS: [&str; 3] = ["BRAKELIGHT", "HEADLIGHT", "TRUNK"];

struct Run {
    part: String,
    surface: SurfaceClass,
    triangles: usize,
    /// What the run's own `0x00134012` hash resolved to, if anything.
    by_hash: Option<String>,
    /// What `lamp_texture_name` would have asked for, and whether it exists.
    by_name: Option<(String, bool)>,
    u: (f32, f32),
    v: (f32, f32),
    /// Per-triangle UV boxes, for runs short enough that a stretched atlas
    /// and a correctly mapped one can be told apart by eye.
    per_triangle: Vec<((f32, f32), (f32, f32))>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = env::args().skip(1);
    let usage = "Usage: lampuvprobe <CARS dir> <GLOBALB.BUN> [CAR ...]";
    let cars_dir = args.next().ok_or(usage)?;
    let globalb_path = args.next().ok_or(usage)?;
    let wanted = args.map(|a| a.to_ascii_uppercase()).collect::<Vec<_>>();

    // The surface class has to come from the material table, keyed on the
    // run's `0x00134013` shader hash, exactly as `append_part` does it.
    // Guessing it from the part name is what made the first version of this
    // probe report every run as a reflector and answer nothing: the lens and
    // the shell live in the same part and are told apart only here.
    let globalb = fs::read(&globalb_path)?;

    let mut folders = fs::read_dir(&cars_dir)?
        .filter_map(|entry| entry.ok())
        .filter(|entry| entry.path().is_dir())
        .map(|entry| entry.file_name().to_string_lossy().to_string())
        .collect::<Vec<_>>();
    folders.sort();
    if !wanted.is_empty() {
        folders.retain(|name| wanted.contains(&name.to_ascii_uppercase()));
    }

    let mut total_parts = 0usize;
    let mut total_runs = 0usize;
    let mut suspicious = 0usize;

    for car in &folders {
        let geometry_path = format!("{cars_dir}/{car}/GEOMETRY.BIN");
        let textures_path = format!("{cars_dir}/{car}/TEXTURES.BIN");
        let (Ok(geometry_bytes), Ok(texture_bytes)) =
            (fs::read(&geometry_path), fs::read(&textures_path))
        else {
            continue;
        };
        let Ok(parts) = gizmo_nfs::parse_geometry(&geometry_bytes) else {
            continue;
        };
        let car_index = car_suspension::car_index(&globalb, car).unwrap_or_default();
        let materials = player_car::MaterialLookup::new(Some(&globalb), car_index);

        // Every texture in the pack, by hash, so a run's own hash can be
        // named rather than just counted. The directory carries no name, so
        // each entry is decoded for it; a car pack is a few dozen textures
        // and this is a probe.
        let Ok(directory) = gizmo_nfs::Tpk::directory(&texture_bytes) else {
            continue;
        };
        let mut by_hash = BTreeMap::new();
        let mut present = BTreeSet::new();
        for entry in &directory {
            present.insert(entry.hash);
            if let Ok(texture) = gizmo_nfs::Tpk::decode_one(&texture_bytes, entry) {
                by_hash.insert(
                    entry.hash,
                    format!("{} {}x{}", texture.name, texture.width, texture.height),
                );
            }
        }

        let mut runs = Vec::<Run>::new();
        for part in &parts {
            let upper = part.name.to_ascii_uppercase();
            if !LAMP_TOKENS.iter().any(|token| upper.contains(token)) {
                continue;
            }
            total_parts += 1;
            for material in &part.materials {
                let end = material.index_offset.saturating_add(material.index_count);
                let Some(indices) = part.indices.get(material.index_offset..end) else {
                    continue;
                };
                if indices.is_empty() {
                    continue;
                }
                total_runs += 1;

                // The surface class the runtime assigns, from the material
                // table on the run's shader hash. This is what decides lens
                // (`_GLASS_OFF`) against shell (`_OFF`) inside one part.
                let (surface, _) =
                    materials.describe(material.shader.0, gizmo_nfs::group_of(&part.name));

                let mut u = (f32::MAX, f32::MIN);
                let mut v = (f32::MAX, f32::MIN);
                let mut per_triangle = Vec::new();
                for corner in indices.chunks_exact(3) {
                    let mut tu = (f32::MAX, f32::MIN);
                    let mut tv = (f32::MAX, f32::MIN);
                    for &index in corner {
                        if let Some(uv) = part.uvs.get(index as usize) {
                            tu.0 = tu.0.min(uv[0]);
                            tu.1 = tu.1.max(uv[0]);
                            tv.0 = tv.0.min(uv[1]);
                            tv.1 = tv.1.max(uv[1]);
                        }
                    }
                    u.0 = u.0.min(tu.0);
                    u.1 = u.1.max(tu.1);
                    v.0 = v.0.min(tv.0);
                    v.1 = v.1.max(tv.1);
                    if indices.len() / 3 <= 8 {
                        per_triangle.push((tu, tv));
                    }
                }

                let resolved = by_hash.get(&material.hash).cloned();
                let fallback = car_materials::lamp_texture_name(&part.name, surface).map(|name| {
                    let hash = gizmo_nfs::AssetHash(car_materials::bstring_hash(&name));
                    let exists = present.contains(&hash);
                    (name, exists)
                });

                runs.push(Run {
                    part: part.name.clone(),
                    surface,
                    triangles: indices.len() / 3,
                    by_hash: resolved,
                    by_name: fallback,
                    u,
                    v,
                    per_triangle,
                });
            }
        }

        if runs.is_empty() {
            continue;
        }

        println!("\n=== {car} ===");
        for run in &runs {
            // What actually gets bound: the run's own hash wins.
            let bound = run.by_hash.clone().unwrap_or_else(|| match &run.by_name {
                Some((name, true)) => format!("{name} (by name)"),
                _ => "<nothing>".to_string(),
            });
            let expected = run
                .by_name
                .as_ref()
                .map(|(name, _)| name.as_str())
                .unwrap_or("<no lamp name>");
            let overridden = run.by_hash.is_some()
                && run
                    .by_name
                    .as_ref()
                    .is_some_and(|(name, exists)| *exists && !bound.starts_with(name.as_str()));
            if overridden {
                suspicious += 1;
            }
            println!(
                "  {:<30} {:>5} tris  binds {:<30} {}",
                run.part,
                run.triangles,
                bound,
                if overridden {
                    format!("OVERRIDES the lamp name {expected}")
                } else {
                    String::new()
                },
            );
            println!(
                "      surface {:?}  u [{:.3}, {:.3}]  v [{:.3}, {:.3}]  span {:.3} x {:.3}",
                run.surface,
                run.u.0,
                run.u.1,
                run.v.0,
                run.v.1,
                run.u.1 - run.u.0,
                run.v.1 - run.v.0,
            );
            // A run's bounding box cannot tell a correctly mapped atlas from
            // a stretched one: two quads reading two different corners of a
            // sprite sheet have the same box as one quad stretched over the
            // whole sheet. For short runs print each triangle so the two can
            // be told apart.
            if !run.per_triangle.is_empty() {
                for (index, (u, v)) in run.per_triangle.iter().enumerate() {
                    println!(
                        "        tri {:<3} u [{:.3}, {:.3}]  v [{:.3}, {:.3}]",
                        index, u.0, u.1, v.0, v.1,
                    );
                }
            }
        }
    }

    println!(
        "\n{} lamp/trunk parts, {} material runs, {} runs whose own texture hash \
         overrides the lamp name",
        total_parts, total_runs, suspicious,
    );
    Ok(())
}
