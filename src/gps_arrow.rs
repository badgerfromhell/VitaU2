//! The GPS's arrow (item 71, research note O5c,
//! `tools/research-open/OPEN.md`): `MARKER_GPS_AID` (`0x43825817`), a solid of
//! `GLOBAL/InGameCommon.bun`, 158 vertices and 82 triangles in two materials,
//! `ARROW_MARKERA` drawn opaque and `SFX_NEONBARA` added (their packs' own
//! bytes, `0x5BCC30`).
//!
//! `0x5F3CB0` draws it in free roam while the guidance has a route: in
//! front of the camera and pointing at the route's point the look ahead
//! reaches (`0x419D20`, `gps::ahead`). `0x5EAC90` places it at `r = cos(h)
//! x 10` metres from the eye, `h` half the view's angle, at the camera's
//! `(0, sin(a) r, cos(a) r)`, `a = -h / 2`, in a frame that runs right,
//! down and forward (`0x5BA9A0`): above the view's centre, not below. It
//! turns its third axis away from that point: `D = (P - target) / |P -
//! target|`, `R = (0, 0, 1) x D`, `U = D x R`, each normalised, `(1, 0, 0)`
//! for a zero length.
//!
//! The textures are grey: the arrow's blue is its vertex colours, which
//! the default world shader it takes (`0x5C58A0`'s row of mask 0, inferred
//! the world's) doubles over the texture. The runtime's retained draw has
//! no colour per vertex, so each material takes its vertices' mean.
//!
//! Ours: the trigonometry is the library's where the original has its
//! polynomials (`0x43C390`, `0x43C370`).

use crate::car_materials::bstring_hash;
use crate::region_geometry::SourceTri;
use crate::world_semantics::WorldAlphaMode;

/// The arrow's solid.
pub const MARKER: &str = "MARKER_GPS_AID";

/// The arrow's faces, the textures their slots name, and each slot's mean
/// vertex colour as stored (RGB, 128 the shader's 1 before its doubling).
pub struct Arrow {
    pub triangles: Vec<SourceTri>,
    pub slots: Vec<u32>,
    pub tints: Vec<[u8; 3]>,
}

/// The arrow out of `InGameCommon.bun`, each texture's pass from `mode`.
pub fn build(bundle: &[u8], mode: &dyn Fn(u32) -> WorldAlphaMode) -> Result<Arrow, String> {
    let parts = gizmo_nfs::parse_geometry(bundle).map_err(|error| error.to_string())?;
    let part = parts
        .iter()
        .find(|part| part.name.eq_ignore_ascii_case(MARKER))
        .ok_or_else(|| format!("no {MARKER}"))?;
    let mut slots: Vec<u32> = Vec::new();
    let mut sums: Vec<([u64; 3], u64)> = Vec::new();
    let mut triangles = Vec::new();
    for material in &part.materials {
        let hash = material.hash.0;
        let slot = slots.iter().position(|&s| s == hash).unwrap_or_else(|| {
            slots.push(hash);
            sums.push(([0; 3], 0));
            slots.len() - 1
        });
        let alpha = mode(hash);
        let end = material.index_offset + material.index_count;
        let Some(run) = part.indices.get(material.index_offset..end) else {
            continue;
        };
        for tri in run.chunks_exact(3) {
            let index = |k: usize| tri[k] as usize;
            if (0..3).any(|k| index(k) >= part.positions.len()) {
                continue;
            }
            // The stored colour, whole: the draw doubles it as the world's
            // shaders do, and the slot's mean is its tint.
            let stored = |k: usize| {
                part.colours
                    .get(index(k))
                    .copied()
                    .unwrap_or([128, 128, 128, 255])
            };
            for k in 0..3 {
                let c = stored(k);
                let (sum, count) = &mut sums[slot];
                for channel in 0..3 {
                    sum[channel] += u64::from(c[channel]);
                }
                *count += 1;
            }
            let colour = |k: usize| {
                let c = stored(k);
                (u32::from(c[0]) << 16) | (u32::from(c[1]) << 8) | u32::from(c[2])
            };
            let vertex_light = [colour(0), colour(1), colour(2)];
            triangles.push(SourceTri {
                tint: 0x00FF_FFFF,
                light: crate::world_lights::face_light(vertex_light),
                vertex_light,
                p: [0, 1, 2].map(|k| part.positions[index(k)]),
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
                barrier: 0,
                lod: 0,
                section: 0,
                precull: crate::region_geometry::NO_PRECULL,
                cube_hidden: false,
            });
        }
    }
    let tints = sums
        .iter()
        .map(|(sum, count)| sum.map(|total| (total / (*count).max(1)) as u8))
        .collect();
    Ok(Arrow {
        triangles,
        slots,
        tints,
    })
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `0x43CF10`: a zero vector normalises to `(1, 0, 0)`.
fn normalise(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 0.0 {
        v.map(|c| c / length)
    } else {
        [1.0, 0.0, 0.0]
    }
}

/// The arrow's place in front of a camera (`0x5EAC90`): `fov_degrees` the
/// view's stored angle, the eye and the camera's axes in the world.
pub fn place(fov_degrees: f32, eye: [f32; 3], up: [f32; 3], forward: [f32; 3]) -> [f32; 3] {
    let half = (fov_degrees * 0.5).to_radians();
    let radius = half.cos() * 10.0;
    // `a = -trunc(h / 2)` on the original's u16 turn; the offset's second
    // axis points down the view, so a negative `a` is up.
    let turn = -(half * 0.5);
    let (sin, cos) = turn.sin_cos();
    let (down, ahead) = (sin * radius, cos * radius);
    std::array::from_fn(|axis| eye[axis] - up[axis] * down + forward[axis] * ahead)
}

/// The arrow's model matrix, column-major as the world's draws take it: its
/// axes `R`, `U`, `D` and its place `P` (`0x5EAC90`).
pub fn matrix(position: [f32; 3], target: [f32; 3]) -> [f32; 16] {
    let d = normalise(sub(position, target));
    let r = normalise(cross([0.0, 0.0, 1.0], d));
    let u = normalise(cross(d, r));
    [
        r[0],
        r[1],
        r[2],
        0.0,
        u[0],
        u[1],
        u[2],
        0.0,
        d[0],
        d[1],
        d[2],
        0.0,
        position[0],
        position[1],
        position[2],
        1.0,
    ]
}

/// The arrow's name hash, as `0x5F3E10` binds it.
pub fn marker_hash() -> u32 {
    bstring_hash(MARKER)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arrow_is_the_researchs_solid() {
        let Ok(bundle) = std::fs::read("../nfsu2/GLOBAL/InGameCommon.bun") else {
            return;
        };
        let arrow = build(&bundle, &|_| WorldAlphaMode::OpaqueOrCutout).unwrap();
        assert_eq!(arrow.triangles.len(), 82);
        assert_eq!(arrow.slots, vec![0x985C_190C, 0x1E23_2D55]);
        assert_eq!(marker_hash(), 0x4382_5817);
        // Grey textures, blue vertices: each slot's mean is blue, its red
        // well under its blue.
        assert_eq!(arrow.tints.len(), 2);
        for [r, g, b] in &arrow.tints {
            assert!(*b > 150 && *r < 70 && *g > 60, "{:?}", arrow.tints);
        }
    }

    #[test]
    fn the_arrow_sits_ahead_and_above_and_turns_from_its_target() {
        // A chase view's 71.52 degrees: `cos(35.76) x 10` ahead, turned up
        // by 17.88 degrees, the original's negative angle in its
        // right-down-forward frame.
        let p = place(71.52, [0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0]);
        let radius = 35.76f32.to_radians().cos() * 10.0;
        assert!((p[0] - radius * 17.88f32.to_radians().cos()).abs() < 1e-4);
        assert!((p[2] - radius * 17.88f32.to_radians().sin()).abs() < 1e-4);
        assert!(p[2] > 2.4, "{p:?}");
        // A target straight ahead: its third axis points back at the eye's
        // side, its first across, its second up.
        let m = matrix([10.0, 0.0, 0.0], [110.0, 0.0, 0.0]);
        assert_eq!([m[8], m[9], m[10]], [-1.0, 0.0, 0.0]);
        assert_eq!([m[0], m[1], m[2]], [0.0, -1.0, 0.0]);
        assert_eq!([m[4], m[5], m[6]], [0.0, 0.0, 1.0]);
        // A zero length normalises to (1, 0, 0).
        assert_eq!(normalise([0.0; 3]), [1.0, 0.0, 0.0]);
    }
}
