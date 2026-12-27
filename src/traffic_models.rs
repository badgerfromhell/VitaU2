//! The traffic's models (item 84, `tools/research-traffic/TRAFFIC.md` T1.4
//! to T1.6): each traffic car's `CARS/<CAR>/GEOMETRY.BIN`, 60 to 79 KB of
//! five solids, `<CAR>_BODY_A`, `_B`, `_C` (three levels of detail) and
//! `<CAR>_TIRE_FRONT_A`, `_B`, with two marker chunks holding the lamps. The
//! body binds `<CAR>_SKIN1`, `CARBOTTOM`, `WINDOW_TRAFFIC` and `DRIVER`, the
//! tyre `<CAR>_SKIN1` and `TIREBACK`; the skins `<CAR>_SKIN1` to `_SKIN<n>`
//! are in `CARS/TEXTURES.BIN` and the rest in GLOBALB. The car's own
//! `TEXTURES.BIN` is empty.
//!
//! A mesh a level of detail (R6, `tools/research-races/RACES.md`): the body
//! `<CAR>_BODY_A` to `_D` (`0x634800`'s letter by the index; no traffic
//! model has a `_D`, and the bus and fire truck no `_C`), where its file has
//! it: the original's draw reads no matrix out of a solid (`0x5C5930`), and
//! what the headers carry are the modellers' poses, the bus's of determinant
//! 25.9, the parcel van's B and C rolled onto their side; and the tyre at
//! each wheel by the stock descriptors' aliases, `TIRE_FRONT_A` at level 0 and
//! `TIRE_FRONT_B` past it (descriptors 1551 to 1579: A, B, B, B), seated as
//! the player's are (`player_car`), and fixed (ours: the original turns and
//! steers them). A level whose body is absent keeps its tyres (`0x616740`:
//! the body's draw is skipped, the wheels' looked up apart). Texture slot 0 stands for the skin,
//! which each car's draw fills with the one it wears: `<CAR>_SKIN<k>` bound
//! in `<CAR>_SKIN1`'s place (ours; where the original swaps it is not
//! traced, T1.5).

use crate::car_materials::bstring_hash;
use crate::region_geometry::SourceTri;
use crate::world_semantics::WorldAlphaMode;

/// A model's mesh.
#[derive(Clone)]
pub struct Mesh {
    pub triangles: Vec<SourceTri>,
    /// The texture each slot names; slot 0 is `<CAR>_SKIN1`, the skin's
    /// place.
    pub slots: Vec<u32>,
    /// Its faces' box, in the car's frame.
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// The lamps on the body (T1.6): each marker's name hash, seat and the
    /// way it shines, forward for a headlamp and back for a brake lamp
    /// (ours: the markers' own frames are not read), in the car's frame.
    pub lamps: Vec<(u32, [f32; 3], [f32; 3])>,
    /// Levels 1 to 3 (B, C, D), each its body (none at D) and its tyres;
    /// level 0 is [`Mesh::triangles`].
    pub lower: [Vec<SourceTri>; 3],
    /// The material (`0x134013`) most of A's body in the skin is made of,
    /// and its faces, corners and texture coordinates, for the car's light
    /// (`traffic_look::tint`, `traffic_look::brightness`).
    pub paint: u32,
    pub painted: Vec<([[f32; 3]; 3], [[f32; 2]; 3])>,
}

/// The tyre a level draws (descriptors 1551 to 1579, variant 0): the wheel's
/// index is the companion level held to 2 (`0x617835`), and its names are
/// `TIRE_FRONT_A`, then `TIRE_FRONT_B` at 1 and 2.
pub const TYRES: [&str; 4] = [
    "TIRE_FRONT_A",
    "TIRE_FRONT_B",
    "TIRE_FRONT_B",
    "TIRE_FRONT_B",
];

/// The mesh level (0 to 3) a car of projected size `size` draws, or none
/// (R6, `0x6162E0` at High detail, no debug overrides): by the projected
/// size, nothing under 4, the body skipped at D.
pub fn level(size: i32) -> Option<usize> {
    let lod = crate::racer_look::lod(&crate::racer_look::LodInput {
        racer: false,
        size,
        high_detail: true,
        special: false,
        override_body: -1,
        override_companion: -1,
        ..crate::racer_look::LodInput::default()
    });
    if !lod.draw {
        return None;
    }
    lod.body.map(|body| body.clamp(0, 3) as usize)
}

/// The name a skin's texture has: `4DR_SEDAN_SKIN3`.
pub fn skin_name(car: &str, skin: u8) -> String {
    format!("{car}_SKIN{skin}")
}

/// The name of a car's shadow on the ground (`0x638190`), in the same pack.
pub fn shadow_name(car: &str) -> String {
    format!("{car}_SHADOWIG")
}

/// The faces' light: the solid's vertex colour, held to the world pass's
/// neutral (the pass doubles it; ours).
fn light(colour: [u8; 4]) -> u32 {
    let c = |channel: u8| u32::from(channel.min(0x80));
    (c(colour[0]) << 16) | (c(colour[1]) << 8) | c(colour[2])
}

/// `car`'s mesh out of its geometry, its wheels at `wheels` (each x, the
/// record's lateral, radius and ride height), each texture's pass from
/// `mode`.
pub fn build(
    car: &str,
    geometry: &[u8],
    wheels: &[[f32; 4]; 4],
    mode: &dyn Fn(u32) -> WorldAlphaMode,
) -> Result<Mesh, String> {
    let parts = gizmo_nfs::parse_geometry(geometry).map_err(|error| format!("{car}: {error}"))?;
    let find = |suffix: &str| {
        let name = format!("{car}_{suffix}");
        parts
            .iter()
            .find(move |part| part.name.eq_ignore_ascii_case(&name))
    };
    let body_name = format!("{car}_BODY_A");
    let body = find("BODY_A").ok_or_else(|| format!("{car}: no {body_name}"))?;
    let bodies = [Some(body), find("BODY_B"), find("BODY_C"), find("BODY_D")];
    let tyres = TYRES.map(find);
    let mut slots = vec![bstring_hash(&skin_name(car, 1))];
    let mut triangles = Vec::new();
    let mut add = |part: &gizmo_nfs::NfsMeshPart,
                   place: &dyn Fn([f32; 3]) -> [f32; 3],
                   triangles: &mut Vec<SourceTri>| {
        for material in &part.materials {
            let hash = material.hash.0;
            let slot = match slots.iter().position(|&slot| slot == hash) {
                Some(slot) => slot,
                None => {
                    slots.push(hash);
                    slots.len() - 1
                }
            };
            let alpha = if slot == 0 {
                WorldAlphaMode::OpaqueOrCutout
            } else {
                mode(hash)
            };
            let end = material.index_offset + material.index_count;
            let Some(run) = part.indices.get(material.index_offset..end) else {
                continue;
            };
            for tri in run.chunks_exact(3) {
                let index = |k: usize| tri[k] as usize;
                if (0..3).any(|k| index(k) >= part.positions.len()) {
                    continue;
                }
                let colour = |k: usize| {
                    part.colours
                        .get(index(k))
                        .copied()
                        .map_or(0x0080_8080, light)
                };
                let vertex_light = [colour(0), colour(1), colour(2)];
                triangles.push(SourceTri {
                    tint: 0x00FF_FFFF,
                    light: crate::world_lights::face_light(vertex_light),
                    vertex_light,
                    p: [0, 1, 2].map(|k| place(part.positions[index(k)])),
                    uv: [0, 1, 2].map(|k| part.uvs.get(index(k)).copied().unwrap_or([0.0; 2])),
                    texture: Some(slot),
                    base_color: [128, 128, 128],
                    car_surface: None,
                    preserve_alpha: alpha != WorldAlphaMode::OpaqueOrCutout,
                    alpha_mode: alpha as u8,
                    backdrop: false,
                    drive_surface: false,
                    drive_surface_priority: 0,
                    body_collision: false,
                    body_one_sided: false,
                    body_ledge_departure: false,
                    collision_source: 0,
                    original_collision: false,
                    route_partition: false,
                    prop: None,
                    anim_part: None,
                    lod: 0,
                    barrier: 0,
                    section: 0,
                    precull: crate::region_geometry::NO_PRECULL,
                    cube_hidden: false,
                });
            }
        }
    };
    let mut lower: [Vec<SourceTri>; 3] = Default::default();
    for (level, (body, tyre)) in bodies.iter().zip(&tyres).enumerate() {
        let out = if level == 0 {
            &mut triangles
        } else {
            &mut lower[level - 1]
        };
        if let Some(body) = body {
            add(body, &|point| point, out);
        }
        let Some(tyre) = tyre else {
            continue;
        };
        let centre: [f32; 3] =
            std::array::from_fn(|axis| 0.5 * (tyre.bbox_min[axis] + tyre.bbox_max[axis]));
        let source_radius = ((tyre.bbox_max[0] - tyre.bbox_min[0]) * 0.5)
            .max((tyre.bbox_max[2] - tyre.bbox_min[2]) * 0.5)
            .max(0.001);
        let width = (tyre.bbox_max[1] - tyre.bbox_min[1]).abs();
        for wheel in wheels {
            let [x, lateral, radius, ride_height] = *wheel;
            let scale = radius / source_radius;
            let lateral_at = crate::player_car::wheel_contact_lateral(lateral, width * scale);
            let side = crate::player_car::wheel_mesh_lateral_scale(lateral_at);
            let seat = move |point: [f32; 3]| {
                [
                    x + (point[0] - centre[0]) * scale,
                    lateral_at + (point[1] - centre[1]) * scale * side,
                    ride_height + (point[2] - centre[2]) * scale,
                ]
            };
            add(tyre, &seat, out);
        }
    }
    if triangles.is_empty() {
        return Err(format!("{car}: no faces"));
    }
    let mut low = [f32::INFINITY; 3];
    let mut high = [f32::NEG_INFINITY; 3];
    for triangle in &triangles {
        for point in triangle.p {
            for axis in 0..3 {
                low[axis] = low[axis].min(point[axis]);
                high[axis] = high[axis].max(point[axis]);
            }
        }
    }
    let markers = crate::car_markers::parse_markers(geometry);
    let headlamps = [
        bstring_hash("LEFT_HEADLIGHT"),
        bstring_hash("RIGHT_HEADLIGHT"),
    ];
    let brake_lamps = [
        bstring_hash("LEFT_BRAKELIGHT"),
        bstring_hash("RIGHT_BRAKELIGHT"),
    ];
    let lamps = markers
        .iter()
        .filter(|marker| marker.solid.eq_ignore_ascii_case(&body_name))
        .filter_map(|marker| {
            let direction = if headlamps.contains(&marker.hash) {
                [1.0, 0.0, 0.0]
            } else if brake_lamps.contains(&marker.hash) {
                [-1.0, 0.0, 0.0]
            } else {
                return None;
            };
            Some((marker.hash, marker.position(), direction))
        })
        .collect();
    let skin = slots[0];
    let paint = body
        .materials
        .iter()
        .max_by_key(|run| (run.hash.0 == skin, run.index_count))
        .map_or(0, |run| run.shader.0);
    let painted = body
        .materials
        .iter()
        .filter(|run| run.hash.0 == skin && run.shader.0 == paint)
        .filter_map(|run| {
            body.indices
                .get(run.index_offset..run.index_offset + run.index_count)
        })
        .flat_map(|run| run.chunks_exact(3))
        .filter_map(|tri| {
            let at = |k: usize| tri[k] as usize;
            let corner = |k: usize| body.positions.get(at(k)).copied();
            let texel = |k: usize| body.uvs.get(at(k)).copied();
            Some((
                [corner(0)?, corner(1)?, corner(2)?],
                [texel(0)?, texel(1)?, texel(2)?],
            ))
        })
        .collect();
    Ok(Mesh {
        triangles,
        slots,
        low,
        high,
        lamps,
        lower,
        paint,
        painted,
    })
}

/// A texture's pass out of the pack that holds it (`0x5BCC30`'s bytes), or
/// opaque when none does.
pub fn pack_mode(packs: &[impl AsRef<[u8]>], hash: u32) -> WorldAlphaMode {
    packs
        .iter()
        .find_map(|pack| {
            let tpk = crate::world_tpk::parse_world_tpk(pack.as_ref()).ok()?;
            let entry = tpk.entry(hash)?;
            Some(
                crate::world_semantics::PackBlend {
                    blend: entry.blend,
                    alpha_test: entry.alpha_test,
                }
                .alpha_mode(),
            )
        })
        .unwrap_or(WorldAlphaMode::OpaqueOrCutout)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CARS: &str = "../nfsu2/CARS";

    /// The 4-door sedan: its body and four tyres (the first level of detail
    /// of the tyre wears only the skin), the skin in slot 0, the
    /// glass and the underside from GLOBALB's names, its four headlamp and
    /// two brake-lamp seats on the body, the box a car's.
    #[test]
    fn the_sedan_builds() {
        let Ok(geometry) = std::fs::read(format!("{CARS}/4DR_SEDAN/GEOMETRY.BIN")) else {
            return;
        };
        let wheels = [
            [1.339, 0.824, 0.31, 0.1],
            [1.339, -0.824, 0.31, 0.1],
            [-1.323, -0.814, 0.31, 0.1],
            [-1.323, 0.814, 0.31, 0.1],
        ];
        let window = bstring_hash("WINDOW_TRAFFIC");
        let mesh = build("4DR_SEDAN", &geometry, &wheels, &|hash| {
            if hash == window {
                WorldAlphaMode::Blend
            } else {
                WorldAlphaMode::OpaqueOrCutout
            }
        })
        .expect("the sedan");
        assert!(mesh.triangles.len() > 400, "{} faces", mesh.triangles.len());
        assert_eq!(mesh.slots[0], bstring_hash("4DR_SEDAN_SKIN1"));
        for name in ["CARBOTTOM", "WINDOW_TRAFFIC", "DRIVER"] {
            assert!(mesh.slots.contains(&bstring_hash(name)), "{name}");
        }
        let forward = mesh.lamps.iter().filter(|lamp| lamp.2[0] > 0.0).count();
        assert_eq!((forward, mesh.lamps.len() - forward), (4, 2));
        let length = mesh.high[0] - mesh.low[0];
        assert!((4.0..5.5).contains(&length), "{length} m long");
        assert!(mesh
            .triangles
            .iter()
            .any(|t| t.alpha_mode == WorldAlphaMode::Blend as u8));
        // B and C each fewer faces than the one before; D the tyres alone,
        // the B tyre's four.
        let [b, c, d] = &mesh.lower;
        assert!(!d.is_empty() && d.len() % 4 == 0, "{} faces at D", d.len());
        assert!(mesh.triangles.len() > b.len() && b.len() > c.len() && c.len() > d.len());
    }

    /// The box of `faces`, or none when there are none.
    fn faces_box(faces: &[SourceTri]) -> Option<([f32; 3], [f32; 3])> {
        let mut points = faces.iter().flat_map(|face| face.p);
        let first = points.next()?;
        Some(points.fold((first, first), |(low, high), point| {
            (
                std::array::from_fn(|axis| low[axis].min(point[axis])),
                std::array::from_fn(|axis| high[axis].max(point[axis])),
            )
        }))
    }

    /// Every level's body stands where its A does (a mark of run
    /// 0204: the white delivery truck on its side): each B's and C's box,
    /// tyres included, within A's grown by 0.35 m, where the parcel van's B
    /// and C, by their own matrices, rolled onto their side (y to -2.16
    /// against A's -1.26) and the pickup's C onto its side and grown 1.3 to
    /// 1.8 times (y to 2.09 against A's 1.01).
    #[test]
    fn every_level_stands_where_its_a_does() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let mut built = Vec::new();
        for model in crate::traffic::models(&globalb) {
            let Ok(geometry) = std::fs::read(format!("{CARS}/{}/GEOMETRY.BIN", model.name)) else {
                continue;
            };
            let mesh = build(&model.name, &geometry, &model.wheels, &|_| {
                WorldAlphaMode::OpaqueOrCutout
            })
            .unwrap_or_else(|error| panic!("{error}"));
            for (level, faces) in mesh.lower[..2].iter().enumerate() {
                let letter = ["B", "C"][level];
                let Some((low, high)) = faces_box(faces) else {
                    continue;
                };
                for axis in 0..3 {
                    assert!(
                        low[axis] >= mesh.low[axis] - 0.35 && high[axis] <= mesh.high[axis] + 0.35,
                        "{} {letter} axis {axis}: {:.2}..{:.2} against A's {:.2}..{:.2}",
                        model.name,
                        low[axis],
                        high[axis],
                        mesh.low[axis],
                        mesh.high[axis]
                    );
                }
                let upright = match model.name.as_str() {
                    "PARCELVAN" => high[2] > 2.0 && low[1] >= -1.3 && high[1] <= 1.3,
                    "PICKUP" if letter == "C" => high[2] > 1.0 && low[1] >= -1.1 && high[1] <= 1.1,
                    _ => true,
                };
                assert!(upright, "{} {letter}: {low:.2?}..{high:.2?}", model.name);
            }
            built.push(model.name);
        }
        for name in ["PARCELVAN", "PICKUP"] {
            if std::path::Path::new(&format!("{CARS}/{name}/GEOMETRY.BIN")).exists() {
                assert!(built.iter().any(|model| model == name), "{name} not built");
            }
        }
    }

    /// R6's traffic levels: A to 40, B to 20, C to 10, D to 4, then none.
    #[test]
    fn a_traffic_car_takes_its_level_by_its_size() {
        let original: Vec<Option<usize>> = [100, 40, 39, 20, 19, 10, 9, 4, 3, 0]
            .iter()
            .map(|&size| level(size))
            .collect();
        let expected = [0, 0, 1, 1, 2, 2, 3, 3].map(Some);
        assert_eq!(original[..8], expected);
        assert_eq!(original[8..], [None, None]);
    }

    /// The faces each traffic model holds at each level and their box, tyres
    /// included (R6's census, by the port's build): `cargo test --release
    /// --bin pcdrive traffic_levels -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn traffic_levels_census() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let mut totals = [0usize; 4];
        for model in crate::traffic::models(&globalb) {
            let Ok(geometry) = std::fs::read(format!("{CARS}/{}/GEOMETRY.BIN", model.name)) else {
                continue;
            };
            let Ok(mesh) = build(&model.name, &geometry, &model.wheels, &|_| {
                WorldAlphaMode::OpaqueOrCutout
            }) else {
                continue;
            };
            let faces = [
                mesh.triangles.len(),
                mesh.lower[0].len(),
                mesh.lower[1].len(),
                mesh.lower[2].len(),
            ];
            for (total, count) in totals.iter_mut().zip(faces) {
                *total += count;
            }
            eprintln!(
                "{:12} A {:4} B {:4} C {:4} D {:4}",
                model.name, faces[0], faces[1], faces[2], faces[3]
            );
            let levels = [
                &mesh.triangles,
                &mesh.lower[0],
                &mesh.lower[1],
                &mesh.lower[2],
            ];
            for (letter, level) in ["A", "B", "C", "D"].iter().zip(levels) {
                if let Some((low, high)) = faces_box(level) {
                    eprintln!(
                        "{:12}   {letter} {:4} x {:6.2}..{:5.2} y {:6.2}..{:5.2} z {:6.2}..{:5.2}",
                        "",
                        level.len(),
                        low[0],
                        high[0],
                        low[1],
                        high[1],
                        low[2],
                        high[2]
                    );
                }
            }
        }
        eprintln!(
            "total        A {:4} B {:4} C {:4} D {:4}",
            totals[0], totals[1], totals[2], totals[3]
        );
    }

    /// Every traffic model's shadow is in `CARS/TEXTURES.BIN`, 128 by 64 and
    /// black with the silhouette in its alpha, as the player's cars'; and
    /// the material its body is lit through is in GLOBALB's table.
    #[test]
    fn every_model_has_its_shadow_and_its_paint() {
        let (Ok(pack), Ok(globalb)) = (
            std::fs::read(format!("{CARS}/TEXTURES.BIN")),
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
        ) else {
            return;
        };
        let directory = gizmo_nfs::Tpk::directory(&pack).expect("the car pack");
        let materials = crate::car_materials::parse_material_table(&globalb);
        let models = crate::traffic::models(&globalb);
        assert_eq!(models.len(), 15);
        for model in &models {
            let hash = bstring_hash(&shadow_name(&model.name));
            let entry = directory
                .iter()
                .find(|entry| entry.hash.0 == hash)
                .unwrap_or_else(|| panic!("{}: no shadow", model.name));
            let texture = gizmo_nfs::Tpk::decode_one(&pack, entry).expect("the shadow");
            assert_eq!((texture.width, texture.height), (128, 64), "{}", model.name);
            let texels = || texture.rgba.chunks_exact(4);
            assert!(
                texels().all(|t| t[0] < 16 && t[1] < 16 && t[2] < 16),
                "{}",
                model.name
            );
            let alpha = |x: usize, y: usize| texture.rgba[(y * 128 + x) * 4 + 3];
            assert!(alpha(64, 32) > 128, "{}: clear in the middle", model.name);
            assert!(alpha(0, 0) < 64, "{}: dark in the corner", model.name);
            let geometry = std::fs::read(format!("{CARS}/{}/GEOMETRY.BIN", model.name)).unwrap();
            let mesh = build(&model.name, &geometry, &model.wheels, &|_| {
                WorldAlphaMode::OpaqueOrCutout
            })
            .unwrap();
            assert!(
                materials.iter().any(|material| material.hash == mesh.paint),
                "{}: {:08X}",
                model.name,
                mesh.paint
            );
            assert!(mesh.painted.len() > 100, "{}", model.name);
        }
    }

    /// Every skin a traffic record names is in `CARS/TEXTURES.BIN`.
    #[test]
    fn the_skins_are_in_the_car_pack() {
        let (Ok(pack), Ok(globalb)) = (
            std::fs::read(format!("{CARS}/TEXTURES.BIN")),
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
        ) else {
            return;
        };
        let directory = gizmo_nfs::Tpk::directory(&pack).expect("the car pack");
        let hashes: Vec<u32> = directory.iter().map(|entry| entry.hash.0).collect();
        let models = crate::traffic::models(&globalb);
        let mut skins = 0;
        for model in &models {
            for &skin in &model.skins {
                assert!(
                    hashes.contains(&bstring_hash(&skin_name(&model.name, skin))),
                    "{} {skin}",
                    model.name
                );
                skins += 1;
            }
        }
        assert_eq!(skins, 76);
    }
}
