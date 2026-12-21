//! The headlamps' pool on the world (item 57, `IDI_WORLDHEADLIGHT_FX`):
//! the original adds `t1 t2 HeadlightColor` to a surface's vertex colour
//! before its doubling, `t1` the `HEADLIGHTS` texture projected from the car
//! and `t2` a clip texture by the distance along the beam
//! (`tools/research-run45/HEADLIGHT.md`).
//!
//! vita2d's programs take one texture, so the pool is drawn after the light
//! pass in three draws (`vita_texture_bridge.c`): the beam's batches' alpha
//! to 0, the pool's strength into the frame's alpha on a mesh laid over the
//! surfaces it falls on, and the batches again adding texel x tint x that
//! alpha. This module makes the mesh: the physics world's triangles in the
//! beam, cut until no edge is longer than [`MAX_EDGE`] so a strength taken
//! per vertex follows the beam's shape, each vertex carrying its strength.

/// The longest edge a cut triangle keeps, metres: the beam's texture is 128
/// by 64 over a few metres to tens of metres, and a vertex a metre apart
/// follows its falloff (ours).
pub const MAX_EDGE: f32 = 1.0;
/// Halvings a triangle may take before it is kept as it is.
const MAX_DEPTH: u32 = 7;

fn length(a: [f32; 3], b: [f32; 3]) -> f32 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
}

fn middle(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        (a[0] + b[0]) * 0.5,
        (a[1] + b[1]) * 0.5,
        (a[2] + b[2]) * 0.5,
    ]
}

/// `tri` cut in two across its longest edge until no edge is longer than
/// `max_edge`, into `out`.
pub fn subdivide(tri: [[f32; 3]; 3], max_edge: f32, out: &mut Vec<[[f32; 3]; 3]>) {
    split(tri, max_edge, MAX_DEPTH * 2, &|_| false, out);
}

/// As [`subdivide`], leaving out every part that `misses` says lies wholly
/// outside the beam as soon as it is cut off, before it is cut further
/// (item 92: a 20 m road triangle was cut to a metre whole, and most of it
/// weighed and thrown away, every frame).
pub fn subdivide_lit(
    tri: [[f32; 3]; 3],
    max_edge: f32,
    misses: &dyn Fn(&[[f32; 3]; 3]) -> bool,
    out: &mut Vec<[[f32; 3]; 3]>,
) {
    split(tri, max_edge, MAX_DEPTH * 2, misses, out);
}

fn split(
    tri: [[f32; 3]; 3],
    max_edge: f32,
    depth: u32,
    misses: &dyn Fn(&[[f32; 3]; 3]) -> bool,
    out: &mut Vec<[[f32; 3]; 3]>,
) {
    if misses(&tri) {
        return;
    }
    let edges = [
        length(tri[0], tri[1]),
        length(tri[1], tri[2]),
        length(tri[2], tri[0]),
    ];
    let (longest, &edge) = edges
        .iter()
        .enumerate()
        .max_by(|a, b| a.1.total_cmp(b.1))
        .expect("three edges");
    if edge <= max_edge || depth == 0 || !edge.is_finite() {
        out.push(tri);
        return;
    }
    let (a, b, c) = (tri[longest], tri[(longest + 1) % 3], tri[(longest + 2) % 3]);
    let m = middle(a, b);
    split([a, m, c], max_edge, depth - 1, misses, out);
    split([m, b, c], max_edge, depth - 1, misses, out);
}

/// A grey image sampled bilinearly, clamped at its edges, as a sampler set
/// to clamp reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Grey {
    pub width: usize,
    pub height: usize,
    pub texels: Vec<f32>,
}

impl Grey {
    /// From RGBA8 rows, one channel's worth: `channel` 0 to 3.
    pub fn from_rgba(width: usize, height: usize, rgba: &[u8], channel: usize) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() < width * height * 4 || channel > 3 {
            return None;
        }
        Some(Self {
            width,
            height,
            texels: (0..width * height)
                .map(|index| f32::from(rgba[index * 4 + channel]) / 255.0)
                .collect(),
        })
    }

    fn texel(&self, x: i64, y: i64) -> f32 {
        let x = x.clamp(0, self.width as i64 - 1) as usize;
        let y = y.clamp(0, self.height as i64 - 1) as usize;
        self.texels[y * self.width + x]
    }

    /// At `(u, v)`, texel centres at half-texel offsets.
    pub fn sample(&self, u: f32, v: f32) -> f32 {
        if !u.is_finite() || !v.is_finite() {
            return 0.0;
        }
        let x = u * self.width as f32 - 0.5;
        let y = v * self.height as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let top = self.texel(x0, y0) * (1.0 - fx) + self.texel(x0 + 1, y0) * fx;
        let bottom = self.texel(x0, y0 + 1) * (1.0 - fx) + self.texel(x0 + 1, y0 + 1) * fx;
        top * (1.0 - fy) + bottom * fy
    }
}

/// View 9, the headlamps' projector, as `0x5C2AE0` places it every frame for
/// the player's car and `0x5C7EC0` projects it, out of `SPEED2.EXE`'s `.data`:
/// the eye `EYE_UP` up the car's up axis (`0x7A27B4`; forward `0x7A27B0` is
/// 0), looking along the car's forward with `DROP` taken off its height
/// before normalising (`0x7A27C0`), up the world's z.
pub const EYE_UP: f32 = 0.75;
pub const DROP: f32 = 0.1;
/// Near and far (`0x7A27AC`, `0x7FEE58`).
pub const NEAR: f32 = 1.0;
pub const FAR: f32 = 100.0;
/// The field of view, radians (`0x7A27C4`), held as a 16-bit angle
/// (`x 0x78423C`, truncated), its height `HEIGHT_SHARE` of its width
/// (`0x3F19A956`), each half angle truncated again before the engine's sine.
pub const FOV: f32 = 2.5;
pub const HEIGHT_SHARE: f32 = 0.600_240_1;
/// The texture offset `0x5BDAA0` puts after the projection (`0x80052C`,
/// `0x800530`).
pub const TEXTURE_OFFSET: [f32; 2] = [0.5, 0.5];
/// The clip coordinate: `0.005 depth + 0.5` (the vertex shader's `oT2`).
pub const CLIP_SCALE: f32 = 0.005;

/// How far along the beam anything is lit: the clip's last lit texel, 47,
/// ends at `(48 / 64 - 0.5) / 0.005` = 50 m, and its filter reaches half a
/// texel on.
pub const REACH: f32 = 53.2;

/// The clip depth the pool's program takes off toward the eye
/// (`shaders/pool_v.cg`, the "dark spots" after run 0071): sixteen
/// of the last bits of the largest sums a position this far out makes, since
/// the device compiles the pool's program and the SDK the world's, and the
/// two can round a map coordinate's product apart by several. A clip depth
/// `b` moves a point `d` metres off by about `b d / 0.7` m toward the eye:
/// under 2 cm at 10 m and 10 cm at the beam's end near the casino, where no
/// lit ground lies over other lit ground (`poolprobe`).
pub fn clip_depth_bias(eye: [f32; 3]) -> f32 {
    let size = eye[0].abs() + eye[1].abs() + eye[2].abs() + 64.0;
    16.0 * size * f32::EPSILON
}

/// `0x787AF0`: `HeadlightColor` is the bulb's bytes over 128.
pub const COLOUR_SCALE: f32 = 1.0 / 128.0;
/// `0x635D8B`: the colour packed when the car has no bulb part.
pub const NO_BULB: [u8; 3] = [144, 170, 144];

/// `HeadlightColor` for a stock car: `0x635BF7..0x635D52` pack the RED,
/// GREEN and BLUE of the part in the car's headlight-bulb slot, and
/// `0x5BDAA0` hands them to the world's shader over 128. A stock car's bulb
/// is the database's level-0 `STOCK`, (100, 95, 75); the executable's own
/// default stands in when the database has none.
pub fn stock_colour(db: Option<&crate::car_parts_db::PartsDatabase>) -> [f32; 3] {
    use crate::car_parts_db::{attr, slot};
    let bytes = db
        .and_then(|db| {
            let part = db
                .in_slot(slot::HEADLIGHT_BULB)
                .find(|part| part.level() == 0)?;
            let channel = |key| db.attribute(part, key).map(|value| value.min(255) as u8);
            Some([
                channel(attr::RED)?,
                channel(attr::GREEN)?,
                channel(attr::BLUE)?,
            ])
        })
        .unwrap_or(NO_BULB);
    bytes.map(|byte| f32::from(byte) * COLOUR_SCALE)
}

/// A 16-bit engine angle's radians.
fn angle(units: i32) -> f32 {
    units as f32 * std::f32::consts::TAU / 65_536.0
}

/// The projector for a car whose frame is `forward`, `up` at `origin`, as
/// `HeadlightWVP` (row vectors, `World x View x Projection x Offset`, the
/// world's own vertices needing no World).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Projector {
    pub eye: [f32; 3],
    /// The view's axes: right, down and forward, `0x5BA9A0`'s look-at.
    right: [f32; 3],
    down: [f32; 3],
    forward: [f32; 3],
    cot_x: f32,
    cot_y: f32,
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(v, v).sqrt();
    (length > 1e-6 && length.is_finite()).then(|| v.map(|c| c / length))
}

/// Where a point falls in the beam: its `HEADLIGHTS` coordinates, and its
/// depth along the beam for the clip.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Beam {
    pub u: f32,
    pub v: f32,
    pub depth: f32,
}

impl Projector {
    pub fn new(origin: [f32; 3], forward: [f32; 3], up: [f32; 3]) -> Option<Self> {
        let eye = std::array::from_fn(|axis| origin[axis] + up[axis] * EYE_UP);
        let forward = unit([forward[0], forward[1], forward[2] - DROP])?;
        // `0x5BA9A0`: right = cross(-up, forward), then cross(forward, right).
        let right = unit(cross([0.0, 0.0, -1.0], forward))?;
        let down = unit(cross(forward, right))?;
        let fov = (FOV * 65_536.0 / std::f32::consts::TAU) as i32;
        let half_x = (fov as f32 * 0.5) as i32;
        let half_y = (fov as f32 * HEIGHT_SHARE * 0.5) as i32;
        Some(Self {
            eye,
            right,
            down,
            forward,
            cot_x: 1.0 / angle(half_x).tan(),
            cot_y: 1.0 / angle(half_y).tan(),
        })
    }

    /// Whether anything in a sphere at `centre` of `radius` can be in the
    /// lit beam: in front, within [`REACH`], inside the texture's spread.
    pub fn may_reach(&self, centre: [f32; 3], radius: f32) -> bool {
        let d = [
            centre[0] - self.eye[0],
            centre[1] - self.eye[1],
            centre[2] - self.eye[2],
        ];
        let depth = dot(d, self.forward);
        if depth < -radius || depth > REACH + radius {
            return false;
        }
        let far = depth.max(0.0) + radius;
        // The texture's [0, 1] spans 0.5 / cot either side of the axis.
        dot(d, self.right).abs() <= far * 0.5 / self.cot_x + radius
            && dot(d, self.down).abs() <= far * 0.5 / self.cot_y + radius
    }

    /// The longest edge a cut piece keeps at `p`: finer near the lamps, where
    /// a texel of the beam covers little ground (ours).
    pub fn max_edge_at(&self, p: [f32; 3]) -> f32 {
        let d = [p[0] - self.eye[0], p[1] - self.eye[1], p[2] - self.eye[2]];
        (dot(d, self.forward).abs() * 0.12).clamp(MAX_EDGE, 6.0)
    }

    /// Whether a triangle lies wholly outside the lit beam on one side.
    pub fn misses(&self, tri: &[[f32; 3]; 3]) -> bool {
        let sides = tri.map(|p| {
            let d = [p[0] - self.eye[0], p[1] - self.eye[1], p[2] - self.eye[2]];
            let depth = dot(d, self.forward);
            let across = dot(d, self.right) * self.cot_x;
            let upward = dot(d, self.down) * self.cot_y;
            let spread = depth.max(0.0) * 0.5;
            [
                depth < 0.0,
                depth > REACH,
                across < -spread,
                across > spread,
                upward < -spread,
                upward > spread,
            ]
        });
        (0..6).any(|side| sides.iter().all(|corner| corner[side]))
    }

    /// The projection for the pool's program (`shaders/pool_v.cg`), laid out
    /// as the runtime's matrices are (element `row, column` at `column * 4 +
    /// row`, taken as `M p`): `(u w, v w, 0, w)` with `w` the depth along the
    /// beam, so `xy / w` is [`Self::beam`]'s `u, v` and `w` its depth.
    pub fn matrix(&self) -> [f32; 16] {
        let across: [f32; 3] =
            std::array::from_fn(|axis| 0.5 * self.forward[axis] + self.cot_x * self.right[axis]);
        let down: [f32; 3] =
            std::array::from_fn(|axis| 0.5 * self.forward[axis] - self.cot_y * self.down[axis]);
        let rows = [across, down, [0.0; 3], self.forward];
        let mut out = [0.0f32; 16];
        for (row, axis) in rows.iter().enumerate() {
            for column in 0..3 {
                out[column * 4 + row] = axis[column];
            }
            out[12 + row] = -dot(*axis, self.eye);
        }
        out
    }

    /// `p x HeadlightWVP`, divided as the projected lookup divides it; `None`
    /// behind the eye.
    pub fn beam(&self, p: [f32; 3]) -> Option<Beam> {
        let d = [p[0] - self.eye[0], p[1] - self.eye[1], p[2] - self.eye[2]];
        let depth = dot(d, self.forward);
        if depth <= 1e-3 {
            return None;
        }
        Some(Beam {
            u: TEXTURE_OFFSET[0] + self.cot_x * dot(d, self.right) / depth,
            v: TEXTURE_OFFSET[1] - self.cot_y * dot(d, self.down) / depth,
            depth,
        })
    }
}

/// The clip texture (`t2`): 64 texels, built in code, lit from texel 33 to 47
/// as `255 sqrt(1 - (i - 33) / 15)`, truncated.
pub fn clip_image() -> Grey {
    Grey {
        width: 64,
        height: 1,
        texels: (0..64)
            .map(|i: i32| {
                if (33..=47).contains(&i) {
                    (255.0 * (1.0 - (i - 33) as f32 / 15.0).sqrt()).trunc() / 255.0
                } else {
                    0.0
                }
            })
            .collect(),
    }
}

/// The pool's strength at `p`: `HEADLIGHTS` at the beam's coordinates times
/// the clip at its depth, both grey.
pub fn strength(projector: &Projector, headlights: &Grey, clip: &Grey, p: [f32; 3]) -> f32 {
    let Some(beam) = projector.beam(p) else {
        return 0.0;
    };
    headlights.sample(beam.u, beam.v) * clip.sample(CLIP_SCALE * beam.depth + 0.5, 0.5)
}

/// Whether the original keeps the pool off a solid, by its name
/// (`object/mesh`, `collision_source`): the road lanes `TRN_*_ROADA` and the
/// reflective terrain `TRN_*_TERRAINA`, header flag `0x40`, drawn with `0x200`
/// cleared whenever their origin is within 100 m of the camera, which near
/// the car is always (`0x5D6AD0`, HEADLIGHT.md 5.3); and the `XS_` signs,
/// which draw through the car's effect (5.2). The flag itself is not carried
/// by the cook, so the families the report names decide (inferred); the
/// terrain's `_NR` and `_NRND` families are without the flag.
pub fn excluded(name: &str) -> bool {
    let solid = name.split('/').next().unwrap_or("").to_ascii_uppercase();
    if solid.starts_with("XS_") {
        return true;
    }
    solid.starts_with("TRN_")
        && (solid.contains("_ROADA")
            || (solid.contains("_TERRAINA") && !solid.contains("_TERRAINA_NR")))
}

/// One vertex of the mesh: where, and the pool's strength there, 0 to 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PoolVertex {
    pub position: [f32; 3],
    pub strength: f32,
}

/// The mesh over `triangles`: each cut to `max_edge` at its middle, what
/// `misses` puts outside the beam left out as it is cut, each piece kept
/// when any corner's `strength` is above nothing, into `out`, up to
/// `max_vertices`. Returns how many pieces were kept.
pub fn build_mesh(
    triangles: impl IntoIterator<Item = [[f32; 3]; 3]>,
    max_edge: impl Fn([f32; 3]) -> f32,
    misses: &dyn Fn(&[[f32; 3]; 3]) -> bool,
    strength: impl Fn([f32; 3]) -> f32,
    max_vertices: usize,
    out: &mut Vec<PoolVertex>,
) -> usize {
    let weigh = |p: [f32; 3]| strength(p).clamp(0.0, 1.0);
    let mut kept = 0;
    for tri in triangles {
        if out.len() + 3 > max_vertices {
            break;
        }
        if misses(&tri) {
            continue;
        }
        let middle = [
            (tri[0][0] + tri[1][0] + tri[2][0]) / 3.0,
            (tri[0][1] + tri[1][1] + tri[2][1]) / 3.0,
            (tri[0][2] + tri[1][2] + tri[2][2]) / 3.0,
        ];
        let mut cut = Cut {
            max_edge: max_edge(middle),
            misses,
            weigh: &weigh,
            max_vertices,
            out: &mut *out,
            kept: 0,
        };
        cut.split(tri, tri.map(weigh), MAX_DEPTH * 2);
        kept += cut.kept;
    }
    kept
}

/// One triangle's cutting (item 92): as [`subdivide_lit`], each corner
/// weighed once as it is made and carried down to the pieces sharing it,
/// where the whole cut weighed every piece's three corners afresh.
struct Cut<'a> {
    max_edge: f32,
    misses: &'a dyn Fn(&[[f32; 3]; 3]) -> bool,
    weigh: &'a dyn Fn([f32; 3]) -> f32,
    max_vertices: usize,
    out: &'a mut Vec<PoolVertex>,
    kept: usize,
}

impl Cut<'_> {
    fn split(&mut self, tri: [[f32; 3]; 3], weights: [f32; 3], depth: u32) {
        if self.out.len() + 3 > self.max_vertices || (self.misses)(&tri) {
            return;
        }
        let edges = [
            length(tri[0], tri[1]),
            length(tri[1], tri[2]),
            length(tri[2], tri[0]),
        ];
        let (longest, &edge) = edges
            .iter()
            .enumerate()
            .max_by(|a, b| a.1.total_cmp(b.1))
            .expect("three edges");
        if edge <= self.max_edge || depth == 0 || !edge.is_finite() {
            if weights.iter().any(|weight| *weight > 1.0 / 255.0) {
                for (position, strength) in tri.into_iter().zip(weights) {
                    self.out.push(PoolVertex { position, strength });
                }
                self.kept += 1;
            }
            return;
        }
        let (a, b, c) = (longest, (longest + 1) % 3, (longest + 2) % 3);
        let m = middle(tri[a], tri[b]);
        let weight = (self.weigh)(m);
        self.split(
            [tri[a], m, tri[c]],
            [weights[a], weight, weights[c]],
            depth - 1,
        );
        self.split(
            [m, tri[b], tri[c]],
            [weight, weights[b], weights[c]],
            depth - 1,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The pool's clip depth bias follows the map's size where the camera
    /// is: a few units of the sums' last bits at the casino, where run 0071
    /// saw the spots, and a centimetre or two of depth at 10 m.
    #[test]
    fn the_pools_bias_follows_the_maps_size() {
        let casino = clip_depth_bias([-343.6, -505.4, 19.6]);
        assert!((casino - 1.78e-3).abs() < 2e-5, "{casino}");
        let origin = clip_depth_bias([0.0; 3]);
        assert!(origin < casino / 10.0);
        // Its reach in depth at 10 m, with the near plane at 0.35 m.
        let metres = casino * 10.0 / 0.7;
        assert!(metres > 0.01 && metres < 0.03, "{metres}");
    }

    /// A 10 m triangle comes out in pieces no longer than a metre that tile
    /// it: their areas add up to its own.
    #[test]
    fn a_triangle_is_cut_to_a_metre_and_tiles_itself() {
        let tri = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let mut out = Vec::new();
        subdivide(tri, MAX_EDGE, &mut out);
        assert!(out.len() > 100, "{} pieces", out.len());
        let area = |t: &[[f32; 3]; 3]| {
            let (a, b) = (
                [t[1][0] - t[0][0], t[1][1] - t[0][1]],
                [t[2][0] - t[0][0], t[2][1] - t[0][1]],
            );
            (a[0] * b[1] - a[1] * b[0]).abs() * 0.5
        };
        let total: f32 = out.iter().map(area).sum();
        assert!((total - 50.0).abs() < 1e-2, "{total}");
        for piece in &out {
            for k in 0..3 {
                assert!(length(piece[k], piece[(k + 1) % 3]) <= MAX_EDGE + 1e-4);
            }
        }
    }

    /// Bilinear between texel centres, and the edge texel past the edge.
    #[test]
    fn a_grey_image_samples_between_its_texels() {
        let rgba = [0u8, 0, 0, 0, 0, 0, 0, 255];
        let grey = Grey::from_rgba(2, 1, &rgba, 3).expect("an image");
        assert!(grey.sample(0.25, 0.5).abs() < 1e-6);
        assert!((grey.sample(0.5, 0.5) - 0.5).abs() < 1e-6);
        assert!((grey.sample(0.75, 0.5) - 1.0).abs() < 1e-6);
        assert!((grey.sample(2.0, 0.5) - 1.0).abs() < 1e-6);
    }

    /// The projector for a level car facing +x, its origin 0.3 m over flat
    /// ground, against `research-run45/projector.py`'s worked table: the eye
    /// at 1.05 m, the ground 20 m ahead at (0.500, 0.551), 5 m ahead
    /// (0.500, 0.384), and 5 m across at 20 m at u 0.417; the clip 254/255 at
    /// 5 m, 209 at 20 m, 35.5 at 50 m and nothing at a metre.
    #[test]
    fn the_projector_is_the_originals() {
        let projector =
            Projector::new([0.0, 0.0, 0.3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]).expect("a view");
        assert!((projector.eye[2] - 1.05).abs() < 1e-6);
        let at = |x: f32, y: f32, z: f32| projector.beam([x, y, z]).expect("ahead");
        let twenty = at(20.0, 0.0, 0.0);
        assert!(
            (twenty.u - 0.5).abs() < 1e-4 && (twenty.v - 0.551).abs() < 1e-3,
            "{twenty:?}"
        );
        let five = at(5.0, 0.0, 0.0);
        assert!((five.v - 0.384).abs() < 1e-3, "{five:?}");
        assert!((at(20.0, 5.0, 0.0).u - 0.417).abs() < 1e-3);
        assert!((at(20.0, 0.0, 5.0).v - 0.826).abs() < 1e-3);
        assert!(projector.beam([-5.0, 0.0, 0.0]).is_none());
        // The reach and the misses.
        assert!(projector.may_reach([30.0, 0.0, 0.0], 1.0));
        assert!(!projector.may_reach([-10.0, 0.0, 0.0], 1.0));
        assert!(!projector.may_reach([80.0, 0.0, 0.0], 5.0));
        assert!(projector.misses(&[[-9.0, 0.0, 0.0], [-8.0, 1.0, 0.0], [-7.0, 0.0, 0.0]]));
        assert!(!projector.misses(&[[10.0, -2.0, 0.0], [12.0, 2.0, 0.0], [14.0, 0.0, 0.0]]));
        let clip = clip_image();
        let clip_at = |x: f32| clip.sample(CLIP_SCALE * at(x, 0.0, 0.0).depth + 0.5, 0.5) * 255.0;
        assert!((clip_at(5.0) - 253.9).abs() < 1.0, "{}", clip_at(5.0));
        assert!((clip_at(20.0) - 209.0).abs() < 1.0, "{}", clip_at(20.0));
        assert!((clip_at(50.0) - 35.5).abs() < 1.0, "{}", clip_at(50.0));
        assert!(clip_at(1.0) < 1e-3);
    }

    /// The stock bulb out of GLOBALB, as the trace reads it: (100, 95, 75)
    /// over 128; without a database, the executable's default.
    #[test]
    fn the_stock_bulb_is_the_databases() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let db = crate::car_parts_db::PartsDatabase::parse(&globalb).expect("the parts");
        let colour = stock_colour(Some(&db));
        let expect = [100.0, 95.0, 75.0].map(|byte: f32| byte / 128.0);
        assert!(
            (0..3).all(|k| (colour[k] - expect[k]).abs() < 1e-6),
            "{colour:?}"
        );
        assert!((stock_colour(None)[1] - 170.0 / 128.0).abs() < 1e-6);
    }

    /// `HEADLIGHTS` is raw A8R8G8B8, which the world's decoder refuses, so
    /// v57's pool never ran on the device (runs 0046 to 0051: "HEADLIGHTS
    /// missing"). Read as `headtex.py` reads it: 128x64, peak 247 at (67, 19).
    #[test]
    fn the_headlights_texture_is_read_from_globalb() {
        let (packs, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        if packs.is_empty() {
            return;
        }
        let hash = crate::car_materials::bstring_hash("HEADLIGHTS");
        assert_eq!(hash, 0x28EE_FA9C);
        let (width, height, rgba) =
            crate::world_texture_decode::find_argb_in_packs(&packs, hash).expect("HEADLIGHTS");
        assert_eq!((width, height), (128, 64));
        let grey = Grey::from_rgba(128, 64, &rgba, 0).expect("grey");
        let peak = (19 * 128 + 67) * 4;
        assert_eq!(&rgba[peak..peak + 4], &[247, 247, 247, 255]);
        assert!((grey.texels[19 * 128 + 67] - 247.0 / 255.0).abs() < 1e-3);
        assert!(rgba.chunks_exact(4).all(|texel| texel[3] == 255));
    }

    /// The families the original keeps the pool off, and the ones it lights.
    #[test]
    fn the_lanes_and_the_reflective_terrain_are_left_dark() {
        assert!(excluded("TRN_UC_RoadA_CHOP_D6_R2/TRN_UC_ROADA_CHOP_D6_R2"));
        assert!(excluded(
            "TRN_CS_TerrainA_CHOP_M3_R1/TRN_CS_TERRAINA_CHOP_M3"
        ));
        assert!(excluded("XS_SIGN_A/XS_SIGN_A_00"));
        assert!(!excluded(
            "TRN_IP_TerrainA_NR_CHOP_I3_R1/TRN_IP_TERRAINA_NR_CHOP_I3_"
        ));
        assert!(!excluded(
            "TRN_CS_PropsA_NRND_CHOP_N7_R0/TRN_CS_PROPSA_NRND_CHOP_N7_"
        ));
        assert!(!excluded(
            "TRN_UC_MeridianA_CHOP_C5_R0/TRN_UC_MERIDIANA_CHOP_C5_R0"
        ));
        assert!(!excluded("ORIGINAL_FENCE/1614"));
        assert!(!excluded("XB_BUILDING_A/XB_BUILDING_A_00"));
    }

    /// Pieces the pool does not reach are left out.
    #[test]
    fn the_mesh_keeps_only_where_the_pool_falls() {
        let tri = [[0.0, 0.0, 0.0], [10.0, 0.0, 0.0], [0.0, 10.0, 0.0]];
        let mut out = Vec::new();
        let kept = build_mesh(
            [tri],
            |_| MAX_EDGE,
            &|_| false,
            |p| if p[0] < 2.0 { 1.0 } else { 0.0 },
            usize::MAX,
            &mut out,
        );
        assert_eq!(out.len(), kept * 3);
        assert!(kept > 0);
        assert!(out.iter().all(|v| v.position[0] <= 3.0));
        // And the cap holds.
        let mut capped = Vec::new();
        build_mesh([tri], |_| MAX_EDGE, &|_| false, |_| 1.0, 30, &mut capped);
        assert_eq!(capped.len(), 30);
    }

    /// Item 92: a car's lamps over a road of 24 m triangles. Leaving out what
    /// lies outside the beam as it is cut keeps every lit piece and weighs a
    /// fraction of the corners the whole cut weighed.
    #[test]
    fn cutting_only_the_beam_keeps_the_pool_for_less() {
        let projector =
            Projector::new([0.0, 0.0, 0.3], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]).expect("a projector");
        // A road 120 m square around the car, in 24 m triangles.
        let mut road = Vec::new();
        for i in -3..2 {
            for j in -3..2 {
                let (x, y) = (i as f32 * 24.0, j as f32 * 24.0);
                road.push([[x, y, 0.0], [x + 24.0, y, 0.0], [x, y + 24.0, 0.0]]);
                road.push([
                    [x + 24.0, y, 0.0],
                    [x + 24.0, y + 24.0, 0.0],
                    [x, y + 24.0, 0.0],
                ]);
            }
        }
        let road: Vec<_> = road
            .into_iter()
            .filter(|tri| !projector.misses(tri))
            .collect();
        // Lit inside the beam's spread and reach only, as the lamps' texture
        // is dark at its edges.
        let lit = |p: [f32; 3]| match projector.beam(p) {
            Some(beam)
                if (0.05..0.95).contains(&beam.u)
                    && (0.05..0.95).contains(&beam.v)
                    && beam.depth < REACH =>
            {
                1.0
            }
            _ => 0.0,
        };
        let weighed = std::cell::Cell::new(0usize);
        let counted = |p: [f32; 3]| {
            weighed.set(weighed.get() + 1);
            lit(p)
        };
        let mut whole = Vec::new();
        build_mesh(
            road.iter().copied(),
            |p| projector.max_edge_at(p),
            &|_| false,
            counted,
            usize::MAX,
            &mut whole,
        );
        let whole_weighed = weighed.replace(0);
        let mut pruned = Vec::new();
        build_mesh(
            road.iter().copied(),
            |p| projector.max_edge_at(p),
            &|tri| projector.misses(tri),
            counted,
            usize::MAX,
            &mut pruned,
        );
        let pruned_weighed = weighed.get();
        assert!(!pruned.is_empty());
        assert_eq!(pruned.len(), whole.len(), "every lit piece kept");
        assert!(pruned_weighed < whole_weighed);
        // What the whole cut weighed before: every piece's three corners.
        let mut pieces = Vec::new();
        for tri in &road {
            let middle =
                std::array::from_fn(|axis| (tri[0][axis] + tri[1][axis] + tri[2][axis]) / 3.0);
            subdivide(*tri, projector.max_edge_at(middle), &mut pieces);
        }
        assert!(
            pruned_weighed * 5 <= pieces.len() * 3,
            "weighed {pruned_weighed} corners against {}",
            pieces.len() * 3
        );
    }

    /// The pool's program projects as `beam` does: its matrix times a point,
    /// divided through, is the point's `u`, `v` and depth.
    #[test]
    fn the_programs_matrix_is_the_beam() {
        let projector = Projector::new([3.0, -2.0, 0.4], [0.8, 0.6, 0.0], [0.0, 0.0, 1.0])
            .expect("a projector");
        let m = projector.matrix();
        for p in [[10.0, 4.0, 0.0], [20.0, 12.0, -0.5], [7.0, -1.0, 0.2]] {
            let out: [f32; 4] = std::array::from_fn(|row| {
                (0..3)
                    .map(|column| m[column * 4 + row] * p[column])
                    .sum::<f32>()
                    + m[12 + row]
            });
            let beam = projector.beam(p).expect("ahead of the lamps");
            assert!((out[0] / out[3] - beam.u).abs() < 1e-4, "{out:?} {beam:?}");
            assert!((out[1] / out[3] - beam.v).abs() < 1e-4, "{out:?} {beam:?}");
            assert!((out[3] - beam.depth).abs() < 1e-3, "{out:?} {beam:?}");
            assert_eq!(out[2], 0.0);
        }
    }
}
