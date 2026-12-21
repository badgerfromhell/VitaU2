//! The shops' sets (item 65): inside a shop the car stands on a turntable in
//! a small 3D set, `FRONTEND/PLATFORMS/<name>.BIN`, the same for every shop of
//! a kind (`tools/research-run44/GARAGE.md` section 2): a solid list in the
//! car's own format (`PLATFORMBASE`, `DISC01..03`, `BACKDROP`,
//! `BACKDROP_FLOOR`, and `LOCK` in the car lot) with the world's texture
//! packs, each vertex carrying its baked light.
//!
//! The car lot turns its three discs to swap cars; one car stands here, on
//! `DISC01`, at (0, 5.44) in the set; `DISC02` and `DISC03` stand at
//! (4.71, -2.72) and (-4.71, -2.72), the platform's three places
//! (`0x7F45AC`). *Corrected 2026-09-28*: this said the three were the same
//! disc at the same place, and the car stood at the set's origin, 5.4 m in
//! front of its disc and out of every view's frame (`garage_camera`). The
//! camera's views are `garage_views`; the set's lights are [`set_lights`].
//!
//! **The floor's solids** (`DISC01` and `BACKDROP_FLOOR`) carry the mesh
//! header's flag `0x40` (`0x00134900` word 3), which `0x5C58A0` reads into
//! the solid's effect: `IDI_WORLDREFLECT_FX`, `rgb = 2 t0 v0 + t1 (t0.a
//! v0.a)`, where `t1` is the room mirrored (`floor_reflection`). Their
//! faces are kept apart from the room's in [`ShopSet::floor_triangles`], and
//! every vertex keeps its alpha, the reflectivity: `0xAARRGGBB` in
//! `vertex_light`.

use crate::car_light::KeyLight;
use crate::floor_reflection;
use crate::region_geometry::SourceTri;
use crate::shops::ShopKind;
use crate::world_semantics::{PackBlend, WorldAlphaMode};
use crate::world_texture_decode::{self, DecodedWorldTexture};

/// The solids drawn in the frame: `0x4A7330(msg, 0)` draws `BACKDROP`,
/// `BACKDROP_FLOOR` and the discs (and the car lot's locks).
const DRAWN: [&str; 3] = ["DISC01", "BACKDROP", "BACKDROP_FLOOR"];

/// The solid drawn only in the floor's mirror: `0x4A7330(msg, 1)` draws
/// `BACKDROP` and `PLATFORMBASE` (`+0x70`, bound at `0x4A7190`) mirrored,
/// the base turned with the platform (`0x8363F0`); the frame's pass never
/// draws it. In every set it is the platform's side band, one opaque
/// material of 144 faces from 0.06 m under the floor to 0.08 to 0.20 m
/// over it.
pub const MIRRORED_ONLY: &str = "PLATFORMBASE";

/// The platform's three discs, which turn with the platform (`0x4A7330`;
/// GarageMain draws all three, `0x4EA900`): at (0, 5.4), (4.7, -2.7) and
/// (-4.7, -2.7) (`0x7F45AC`), a third of a turn apart about the set's
/// origin.
pub const DISCS: [&str; 3] = ["DISC01", "DISC02", "DISC03"];

/// Each solid's name and mesh header flags (`0x00134900` word 3, after its
/// leading filler), in file order, for the solids that have a mesh: what
/// `0x5C58A0` chooses a solid's effect by.
pub fn solid_flags(bytes: &[u8]) -> Vec<(String, u32)> {
    use gizmo_nfs::geometry::format::{MESH_HEADER, SOLID, SOLID_HEADER};
    let Ok(roots) = gizmo_nfs::chunk::ChunkNode::parse(bytes) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for top in &roots {
        for solid in top.find_all(SOLID) {
            let (Some(header), Some(mesh)) = (solid.find(SOLID_HEADER), solid.find(MESH_HEADER))
            else {
                continue;
            };
            let name = gizmo_nfs::geometry::part_name(header.data(bytes));
            let mesh = gizmo_nfs::geometry::skip_leading_filler(mesh.data(bytes));
            if let Ok(flags) =
                gizmo_nfs::geometry::mesh_field(mesh, floor_reflection::MESH_FLAGS_FIELD)
            {
                out.push((name, flags));
            }
        }
    }
    out
}

/// The set a shop of `kind` shows: the shop record's `+0x40` (`GARAGE.md`
/// 2.1).
/// The set whose packs a set also takes its textures from: the Car
/// Specialties set's walls are `PRTSHP_WALLS` (`30CCAB02`), which only the
/// Parts Shop's `PartsShop01.BIN` ships, so run 0058's `garage_set` drew them
/// without it. How the original has that pack loaded then is not traced.
pub fn borrows(name: &str) -> Option<&'static str> {
    match name {
        "AudioShop01" => Some("PartsShop01"),
        _ => None,
    }
}

pub fn set_for(kind: ShopKind) -> Option<&'static str> {
    Some(match kind {
        ShopKind::Garage => "Crib01",
        ShopKind::CarLot => "CarLot01",
        ShopKind::Performance => "PerfShop01",
        ShopKind::Body => "PartsShop01",
        ShopKind::Graphics => "PaintShop01",
        ShopKind::Specialties => "AudioShop01",
        _ => return None,
    })
}

/// The camera's class for a car (`0x4D82D0`, the type info's `+0x88A`): the
/// three SUVs take the wider views. Read here from the family `car_body`
/// excludes by, which names the same three (inferred to agree).
pub fn view_class(car: &str) -> usize {
    usize::from(["HUMMER", "NAVIGATOR", "ESCALADE"].contains(&car))
}

/// The front end's car lights (`FrontB.lzc` chunk `0x3B700`, loaded by
/// `0x48A280`, looked up by `0x48A2D0` with the set's name hashed in
/// capitals): three a set, in the in-game key lights' layout, which take
/// their place for the car in the set (`GARAGE.md` 2.3; the consumer,
/// `+0x904`, is not traced). Each record is the key, seven zero words and
/// three lights of a flag, two angles, a colour and a strength.
pub fn set_lights(frontb: &[u8]) -> Vec<(u32, [KeyLight; 3])> {
    const CHUNK: u32 = 0x0003_B700;
    const RECORD: usize = 0x74;
    let Some((payload, size)) = find_chunk(frontb, 0, frontb.len(), 0, CHUNK) else {
        return Vec::new();
    };
    let word = |at: usize| {
        frontb
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    let float = |at: usize| word(at).map(f32::from_bits);
    let mut out = Vec::new();
    for record in (payload..payload + size.saturating_sub(RECORD - 1)).step_by(RECORD) {
        let Some(key) = word(record) else {
            break;
        };
        let light = |index: usize| -> Option<KeyLight> {
            let at = record + 0x20 + index * 0x1C;
            Some(KeyLight {
                camera: word(at)? == 1,
                azimuth: float(at + 4)?,
                elevation: float(at + 8)?,
                rgb: [float(at + 12)?, float(at + 16)?, float(at + 20)?],
                intensity: float(at + 24)?,
            })
        };
        if let (Some(a), Some(b), Some(c)) = (light(0), light(1), light(2)) {
            out.push((key, [a, b, c]));
        }
    }
    out
}

/// The lights of the set `name` (`PartsShop01`).
pub fn lights_for(table: &[(u32, [KeyLight; 3])], name: &str) -> Option<[KeyLight; 3]> {
    let key = crate::car_materials::bstring_hash(&name.to_ascii_uppercase());
    table
        .iter()
        .find(|(hash, _)| *hash == key)
        .map(|(_, lights)| *lights)
}

fn find_chunk(
    bytes: &[u8],
    start: usize,
    end: usize,
    depth: u32,
    want: u32,
) -> Option<(usize, usize)> {
    if depth > 8 {
        return None;
    }
    let mut at = start;
    while at + 8 <= end {
        let id = u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?);
        let size = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?) as usize;
        let payload = at + 8;
        if payload + size > end {
            return None;
        }
        if id == want {
            return Some((payload, size));
        }
        if id & 0x8000_0000 != 0 && size != 0 {
            if let Some(found) = find_chunk(bytes, payload, payload + size, depth + 1, want) {
                return Some(found);
            }
        }
        at = payload + size;
    }
    None
}

/// A set, ready for `prepare_retained_world`: its faces with texture slots
/// into `textures`.
pub struct ShopSet {
    pub name: String,
    /// The room: the backdrop, drawn through `IDI_WORLD_FX`, and with
    /// [`ShopSet::platform_base`] what the room's reflection mirrors.
    pub triangles: Vec<SourceTri>,
    /// The platform's base ([`MIRRORED_ONLY`]): drawn in the floor's mirror
    /// alone, turned with the platform.
    pub platform_base: Vec<SourceTri>,
    /// The floor: `DISC01` and `BACKDROP_FLOOR`, the solids whose mesh flag
    /// `0x40` gives them `IDI_WORLDREFLECT_FX` (`0x5C58A0`). Their vertex
    /// alpha is the reflectivity.
    pub floor_triangles: Vec<SourceTri>,
    pub textures: Vec<DecodedWorldTexture>,
    /// Textures the faces name that neither its packs nor the global ones
    /// hold; those faces draw in their vertex colour alone.
    pub missing_textures: usize,
    /// Their hashes: three on the body shop's `BACKDROP` that no file in
    /// the install holds or names.
    pub missing: Vec<u32>,
    /// The top of `DISC01`, where the car's wheels stand: 0.16 m.
    pub disc_top: f32,
    /// `DISC01`'s centre in the set, where the original stands the car
    /// (`garage_camera::CAR_SPOT`, 3.8 cm from it).
    pub disc_centre: [f32; 2],
    /// Each of [`DISCS`]' faces apart, where they stand at rest, for a set
    /// whose platform turns (the showroom's); and whether each reflects.
    pub discs: [Vec<SourceTri>; 3],
    pub discs_reflect: [bool; 3],
    /// The floor without the discs (`BACKDROP_FLOOR`), for the same.
    pub floor_apart: Vec<SourceTri>,
}

/// A vertex colour as `0xAARRGGBB`: its alpha is the floor's reflectivity.
fn argb(colour: [u8; 4]) -> u32 {
    (u32::from(colour[3]) << 24)
        | (u32::from(colour[0]) << 16)
        | (u32::from(colour[1]) << 8)
        | u32::from(colour[2])
}

impl ShopSet {
    /// `global` is looked in after the set's own packs, as the original's
    /// lookup takes any loaded pack: the body shop's backdrop names
    /// `HEADLIGHTGLOW`, which only GLOBALB holds. `borrowed` is the set
    /// [`borrows`] names, its packs looked in after the set's own. `world`,
    /// the region's shared pool (`Y0`, `Location4\TempTextures.tpk`), loaded
    /// whenever the city is, last: the body shop's backdrop takes three of
    /// its textures from there (item 135).
    pub fn parse(
        name: &str,
        bytes: &[u8],
        borrowed: Option<&[u8]>,
        global: &[Vec<u8>],
        world: Option<&[u8]>,
    ) -> Result<Self, String> {
        let parts = gizmo_nfs::parse_geometry(bytes).map_err(|e| format!("{name}: {e}"))?;
        let mut packs = crate::region_cook::slice_tpk_containers(bytes);
        if let Some(borrowed) = borrowed {
            packs.extend(crate::region_cook::slice_tpk_containers(borrowed));
        }
        let mut textures = Vec::<DecodedWorldTexture>::new();
        let mut slots = std::collections::HashMap::<u32, Option<(usize, WorldAlphaMode)>>::new();
        let mut missing_textures = 0usize;
        let mut missing = Vec::new();
        let mut triangles = Vec::new();
        let mut floor_triangles = Vec::new();
        let mut platform_base = Vec::new();
        let flags = solid_flags(bytes);
        let disc_top = parts
            .iter()
            .find(|part| part.name.eq_ignore_ascii_case("DISC01"))
            .map_or(0.0, |part| part.bbox_max[2]);
        let disc_centre = parts
            .iter()
            .find(|part| part.name.eq_ignore_ascii_case("DISC01"))
            .map_or([0.0; 2], |part| {
                let centroid = gizmo_nfs::placement::part_centroid(part);
                let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
                let middle =
                    std::array::from_fn(|axis| 0.5 * (part.bbox_min[axis] + part.bbox_max[axis]));
                let placed = gizmo_nfs::placement::place_point(&part.transform, middle, apply);
                [placed[0], placed[1]]
            });
        let mut discs: [Vec<SourceTri>; 3] = Default::default();
        let mut discs_reflect = [false; 3];
        let mut floor_apart = Vec::new();
        for part in parts.iter().filter(|part| {
            DRAWN
                .iter()
                .chain(&DISCS)
                .chain(&[MIRRORED_ONLY])
                .any(|drawn| part.name.eq_ignore_ascii_case(drawn))
        }) {
            let disc = DISCS
                .iter()
                .position(|disc| part.name.eq_ignore_ascii_case(disc));
            let drawn = DRAWN
                .iter()
                .any(|drawn| part.name.eq_ignore_ascii_case(drawn));
            let mirrored_only = part.name.eq_ignore_ascii_case(MIRRORED_ONLY);
            let centroid = gizmo_nfs::placement::part_centroid(part);
            let apply = gizmo_nfs::placement::should_place(&part.transform, &centroid);
            let place =
                |point: [f32; 3]| gizmo_nfs::placement::place_point(&part.transform, point, apply);
            let reflective = flags
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&part.name))
                .is_some_and(|(_, flags)| floor_reflection::reflects(*flags));
            if let Some(disc) = disc {
                discs_reflect[disc] = reflective;
            }
            let into = if reflective {
                &mut floor_triangles
            } else {
                &mut triangles
            };
            for material in &part.materials {
                let hash = material.hash.0;
                let slot = *slots.entry(hash).or_insert_with(|| {
                    let found = packs
                        .iter()
                        .chain(global)
                        .map(Vec::as_slice)
                        .chain(world)
                        .find_map(|pack| {
                            let tpk = crate::world_tpk::parse_world_tpk(pack).ok()?;
                            let entry = tpk.entry(hash)?;
                            let texture =
                                world_texture_decode::decode_world_texture(pack, &tpk, entry)
                                    .ok()?;
                            let mode = PackBlend {
                                blend: entry.blend,
                                alpha_test: entry.alpha_test,
                            }
                            .alpha_mode();
                            Some((texture, mode))
                        });
                    match found {
                        Some((texture, mode)) => {
                            textures.push(texture);
                            Some((textures.len() - 1, mode))
                        }
                        None => {
                            missing_textures += 1;
                            missing.push(hash);
                            None
                        }
                    }
                });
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
                            .map_or(0x0080_8080, argb)
                    };
                    let vertex_light = [colour(0), colour(1), colour(2)];
                    let tri = SourceTri {
                        tint: 0x00FF_FFFF,
                        light: crate::world_lights::face_light(vertex_light),
                        vertex_light,
                        p: [0, 1, 2].map(|k| place(part.positions[index(k)])),
                        uv: [0, 1, 2].map(|k| part.uvs.get(index(k)).copied().unwrap_or([0.0; 2])),
                        texture: slot.map(|(slot, _)| slot),
                        base_color: [128, 128, 128],
                        car_surface: None,
                        preserve_alpha: slot
                            .is_some_and(|(_, mode)| mode != WorldAlphaMode::OpaqueOrCutout),
                        alpha_mode: slot.map_or(WorldAlphaMode::OpaqueOrCutout, |(_, mode)| mode)
                            as u8,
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
                    };
                    if let Some(disc) = disc {
                        discs[disc].push(tri.clone());
                    } else if reflective && drawn {
                        floor_apart.push(tri.clone());
                    }
                    if mirrored_only {
                        platform_base.push(tri);
                    } else if drawn {
                        into.push(tri);
                    }
                }
            }
        }
        if triangles.is_empty() && floor_triangles.is_empty() {
            return Err(format!("{name}: no faces"));
        }
        Ok(Self {
            name: name.to_string(),
            triangles,
            platform_base,
            floor_triangles,
            textures,
            missing_textures,
            missing,
            disc_top,
            disc_centre,
            discs,
            discs_reflect,
            floor_apart,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The Car Specialties set draws every texture it names once it takes
    /// the Parts Shop's packs too: `PRTSHP_WALLS` is only there.
    #[test]
    fn the_specialties_set_borrows_its_walls() {
        const PLATFORMS: &str = "../nfsu2/FRONTEND/PLATFORMS";
        let (Ok(bytes), Some(lender)) = (
            std::fs::read(format!("{PLATFORMS}/AudioShop01.BIN")),
            borrows("AudioShop01"),
        ) else {
            return;
        };
        let Ok(borrowed) = std::fs::read(format!("{PLATFORMS}/{lender}.BIN")) else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let alone = ShopSet::parse("AudioShop01", &bytes, None, &global, None).expect("the set");
        assert_eq!(alone.missing, [0x30CC_AB02]);
        let set =
            ShopSet::parse("AudioShop01", &bytes, Some(&borrowed), &global, None).expect("the set");
        assert!(set.missing.is_empty(), "{:08X?}", set.missing);
        assert_eq!(set.textures.len(), alone.textures.len() + 1);
    }

    /// The body shop's set: its four drawn solids, textured out of its own
    /// packs, `DISC01` where the car stands.
    #[test]
    fn the_body_shops_set_reads() {
        let Ok(bytes) = std::fs::read("../nfsu2/FRONTEND/PLATFORMS/PartsShop01.BIN") else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let set = ShopSet::parse("PartsShop01", &bytes, None, &global, None).expect("the set");
        let faces = set.triangles.len() + set.floor_triangles.len();
        assert!(faces > 4000, "{faces} faces");
        if !global.is_empty() {
            // `HEADLIGHTGLOW` from GLOBALB; three backdrop textures are the
            // city's (v57's `garage_set` said "missing 4").
            assert_eq!(set.missing, [0xB81F_130B, 0xF91D_2588, 0x1FF1_71DF]);
            // Item 135: they are Bayview's shared pool's, `Y0`, the first
            // record of every region's stream (`tpkfind`).
            if let Ok(l4ra) = std::fs::read("../nfsu2/TRACKS/L4RA.BUN") {
                let directory =
                    crate::track_streamer::parse_track_streamer(&l4ra).expect("L4RA's directory");
                let world =
                    crate::region_cook::read_y0(&directory, "../nfsu2/TRACKS/STREAML4RA.BUN")
                        .expect("Y0");
                let whole = ShopSet::parse("PartsShop01", &bytes, None, &global, Some(&world))
                    .expect("the set");
                assert!(whole.missing.is_empty(), "{:08X?}", whole.missing);
                assert_eq!(whole.textures.len(), set.textures.len() + 3);
            }
        }
        assert!(set.textures.len() > 10, "{} textures", set.textures.len());
        let textured = set
            .triangles
            .iter()
            .chain(&set.floor_triangles)
            .filter(|t| t.texture.is_some())
            .count();
        assert!(textured * 10 > faces * 9, "{textured} textured");
        assert!(
            (set.disc_top - 0.16).abs() < 0.01,
            "disc top {}",
            set.disc_top
        );
        // The car stands on it, as `0x4A6670` stands it, not at the origin.
        let spot = crate::garage_camera::CAR_SPOT;
        assert!(
            (set.disc_centre[0] - spot[0]).abs() < 0.05
                && (set.disc_centre[1] - spot[1]).abs() < 0.05,
            "disc at {:?}",
            set.disc_centre
        );
        assert_eq!(set_for(ShopKind::Body), Some("PartsShop01"));
        assert_eq!(view_class("HUMMER"), 1);
        assert_eq!(view_class("240SX"), 0);
    }

    /// The set lights as GARAGE.md 2.3 reads them: the body shop's three
    /// white lights, and the garage's first with its flag clear.
    #[test]
    fn the_sets_lights_read() {
        let Ok(raw) = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc") else {
            return;
        };
        let frontb = gizmo_nfs::compression::decompress(&raw).expect("FrontB decompresses");
        let table = set_lights(&frontb);
        assert_eq!(table.len(), 10);
        let parts = lights_for(&table, "PartsShop01").expect("the body shop's");
        assert!(parts
            .iter()
            .all(|light| light.camera && light.rgb == [1.0; 3]));
        assert_eq!((parts[0].azimuth, parts[0].elevation), (149.0, 100.0));
        assert!((parts[0].intensity - 0.3).abs() < 1e-6);
        assert!((parts[1].intensity - 0.55).abs() < 1e-6);
        let crib = lights_for(&table, "Crib01").expect("the garage's");
        assert!(!crib[0].camera && crib[1].camera);
        assert!((crib[0].rgb[2] - 0.75).abs() < 1e-6);
    }

    /// The showroom's three discs apart, each round its place in
    /// `0x7F45AC` (within 0.1 m) and reflecting as the floor does; the
    /// floor without them `BACKDROP_FLOOR` alone, the floor less `DISC01`.
    #[test]
    fn the_showroom_s_discs_stand_apart() {
        let Ok(bytes) = std::fs::read("../nfsu2/FRONTEND/PLATFORMS/Showroom.BIN") else {
            return;
        };
        let set = ShopSet::parse("Showroom", &bytes, None, &[], None).expect("the set");
        let spots = [[0.0f32, 5.4], [4.7, -2.7], [-4.7, -2.7]];
        for (disc, spot) in set.discs.iter().zip(spots) {
            assert!(!disc.is_empty());
            let (mut low, mut high) = ([f32::MAX; 2], [f32::MIN; 2]);
            for tri in disc {
                for p in tri.p {
                    for axis in 0..2 {
                        low[axis] = low[axis].min(p[axis]);
                        high[axis] = high[axis].max(p[axis]);
                    }
                }
            }
            for axis in 0..2 {
                let centre = 0.5 * (low[axis] + high[axis]);
                assert!((centre - spot[axis]).abs() < 0.1, "{centre} {spot:?}");
            }
        }
        assert_eq!(set.discs_reflect, [true; 3]);
        assert_eq!(
            set.floor_apart.len() + set.discs[0].len(),
            set.floor_triangles.len()
        );
    }

    /// Every set's floor solids, `DISC01` and `BACKDROP_FLOOR`, carry the
    /// mesh flag `0x5C58A0` gives `IDI_WORLDREFLECT_FX`, and its room, the
    /// backdrop and the platform's base, does not (`shoplightprobe`).
    #[test]
    fn the_floors_reflect_in_every_set() {
        const PLATFORMS: &str = "../nfsu2/FRONTEND/PLATFORMS";
        for name in [
            "AudioShop01",
            "CarLot01",
            "Crib01",
            "MegaloShop01",
            "PaintShop01",
            "PartsShop01",
            "PerfShop01",
            "Showroom",
        ] {
            let Ok(bytes) = std::fs::read(format!("{PLATFORMS}/{name}.BIN")) else {
                continue;
            };
            let flags = solid_flags(&bytes);
            let flag_of = |solid: &str| {
                flags
                    .iter()
                    .find(|(found, _)| found == solid)
                    .map(|(_, flags)| *flags)
            };
            assert!(
                flag_of("DISC01").is_some_and(floor_reflection::reflects),
                "{name}: DISC01 {:?}",
                flag_of("DISC01")
            );
            assert!(
                flag_of("BACKDROP_FLOOR").is_some_and(floor_reflection::reflects),
                "{name}: BACKDROP_FLOOR {:?}",
                flag_of("BACKDROP_FLOOR")
            );
            for room in ["BACKDROP", "PLATFORMBASE"] {
                if let Some(flags) = flag_of(room) {
                    assert!(!floor_reflection::reflects(flags), "{name}: {room}");
                }
            }
        }
    }

    /// `PLATFORMBASE` in every set: out of the room the frame draws, its
    /// 144 faces kept for the floor's mirror, one opaque material, the
    /// platform's side band about the floor (`0x4A7330`: the frame's pass
    /// draws `BACKDROP`, `BACKDROP_FLOOR` and the discs; the mirror's
    /// `BACKDROP` and `PLATFORMBASE`).
    #[test]
    fn the_platforms_base_is_drawn_only_in_the_mirror() {
        const PLATFORMS: &str = "../nfsu2/FRONTEND/PLATFORMS";
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        for name in [
            "AudioShop01",
            "CarLot01",
            "Crib01",
            "MegaloShop01",
            "PaintShop01",
            "PartsShop01",
            "PerfShop01",
            "Showroom",
        ] {
            let Ok(bytes) = std::fs::read(format!("{PLATFORMS}/{name}.BIN")) else {
                continue;
            };
            let set = ShopSet::parse(name, &bytes, None, &global, None).expect("the set");
            assert_eq!(set.platform_base.len(), 144, "{name}");
            assert!(
                set.platform_base
                    .iter()
                    .all(|tri| tri.alpha_mode == WorldAlphaMode::OpaqueOrCutout as u8
                        && tri.texture.is_some()
                        && tri.p.iter().all(|p| (-0.07..0.21).contains(&p[2]))),
                "{name}"
            );
            // None of its faces is left in the room's.
            let first = &set.platform_base[0];
            assert!(!set.triangles.iter().any(|tri| tri.p == first.p), "{name}");
        }
    }

    /// The Graphics Shop's set split by effect: the floor's 840 faces
    /// (`DISC01` 480, `BACKDROP_FLOOR` 360) apart from the room's 2,735
    /// (`BACKDROP`) and the platform's base's 144, which only the mirror
    /// draws; 3,719 as `garage_set` logs, and every vertex keeping its
    /// alpha: the floor's 0 to 50, the disc's 115 and 0 to 115, the
    /// platform's 0.
    #[test]
    fn the_graphics_shops_floor_keeps_its_reflectivity() {
        const PATH: &str = "../nfsu2/FRONTEND/PLATFORMS/PaintShop01.BIN";
        let Ok(bytes) = std::fs::read(PATH) else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let set = ShopSet::parse("PaintShop01", &bytes, None, &global, None).expect("the set");
        assert_eq!(set.floor_triangles.len(), 840);
        assert_eq!(set.triangles.len(), 2735);
        assert_eq!(set.platform_base.len(), 144);
        let alpha = |tri: &SourceTri, vertex: usize| (tri.vertex_light[vertex] >> 24) as u8;
        let floor_alphas = set
            .floor_triangles
            .iter()
            .flat_map(|tri| (0..3).map(move |v| alpha(tri, v)))
            .collect::<Vec<_>>();
        assert!(floor_alphas.iter().all(|&a| a <= 115), "the floor's alpha");
        assert!(floor_alphas.contains(&115), "the disc's top");
        assert!(floor_alphas.iter().filter(|&&a| a > 0 && a <= 50).count() > 500);
        // The platform's base is not reflective; the room's walls are
        // opaque and carry no reflection since their effect is the world's.
        assert!(set
            .platform_base
            .iter()
            .all(|tri| (0..3).all(|v| alpha(tri, v) == 0)));
        // The colours the light pass multiplies by are untouched.
        let tri = &set.floor_triangles[0];
        assert_eq!(tri.light, crate::world_lights::face_light(tri.vertex_light));
    }
}
