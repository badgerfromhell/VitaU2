//! A software model of a shop's floor reflection (item 65), for tests and
//! for looking at: a set drawn on the CPU as `main.rs`'s frame draws it, so
//! the maths of `floor_reflection` (the mirror, the composite's position and
//! orientation, the floor's alpha) can be checked against a PC
//! screenshot without the device.
//!
//! The model: the room's faces lit `2 t0 v0` (the world's shaders, clamped),
//! the floor's the same with the frame's alpha `t0.a v0.a`, the room and
//! the platform's base (which only the mirror draws) drawn again with z
//! turned about the floor into a target a third of the frame's size, and the target added over the frame at its own screen position,
//! weighed by the frame's alpha, bilinear: `2 t0 v0 + t1 (t0.a v0.a)`.
//!
//! Tests only: the device draws none of this.

#![cfg(test)]

use crate::region_geometry::SourceTri;
use crate::world_texture_decode::DecodedWorldTexture;

/// `main.rs`'s `CAMERA_NEAR`.
pub const NEAR: f32 = 0.35;

/// A texture as the GPU samples it: RGBA8, bilinear, repeating.
pub struct Texture {
    width: usize,
    height: usize,
    rgba: Vec<u8>,
}

impl Texture {
    pub fn new(decoded: &DecodedWorldTexture) -> Option<Self> {
        let rgba = decoded.rgba_for_upload().ok()?.into_owned();
        (rgba.len() >= usize::from(decoded.width) * usize::from(decoded.height) * 4).then(|| Self {
            width: usize::from(decoded.width),
            height: usize::from(decoded.height),
            rgba,
        })
    }

    fn texel(&self, x: i64, y: i64) -> [f32; 4] {
        let x = x.rem_euclid(self.width as i64) as usize;
        let y = y.rem_euclid(self.height as i64) as usize;
        let at = (y * self.width + x) * 4;
        std::array::from_fn(|channel| f32::from(self.rgba[at + channel]) / 255.0)
    }

    pub fn sample(&self, u: f32, v: f32) -> [f32; 4] {
        let x = u * self.width as f32 - 0.5;
        let y = v * self.height as f32 - 0.5;
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let (x0, y0) = (x0 as i64, y0 as i64);
        let (a, b, c, d) = (
            self.texel(x0, y0),
            self.texel(x0 + 1, y0),
            self.texel(x0, y0 + 1),
            self.texel(x0 + 1, y0 + 1),
        );
        std::array::from_fn(|k| {
            (a[k] * (1.0 - fx) + b[k] * fx) * (1.0 - fy) + (c[k] * (1.0 - fx) + d[k] * fx) * fy
        })
    }
}

/// A pinhole camera looking from `eye` at `look`, z up.
#[derive(Clone, Copy)]
pub struct Camera {
    pub eye: [f32; 3],
    pub forward: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    /// Tangent of half the vertical field of view.
    pub tan_half: f32,
    pub aspect: f32,
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn normal(a: [f32; 3]) -> [f32; 3] {
    let length = dot(a, a).sqrt();
    [a[0] / length, a[1] / length, a[2] / length]
}

impl Camera {
    pub fn look_at(eye: [f32; 3], look: [f32; 3], fov_y: f32, aspect: f32) -> Self {
        let forward = normal(sub(look, eye));
        let right = normal(cross(forward, [0.0, 0.0, 1.0]));
        let up = cross(right, forward);
        Self {
            eye,
            forward,
            right,
            up,
            tan_half: (fov_y * 0.5).tan(),
            aspect,
        }
    }

    /// A point's place on a `width` by `height` frame in pixels, and its
    /// depth along the view; `None` behind the near plane.
    pub fn project(&self, point: [f32; 3], width: f32, height: f32) -> Option<[f32; 3]> {
        let relative = sub(point, self.eye);
        let depth = dot(relative, self.forward);
        if depth < NEAR {
            return None;
        }
        let x = dot(relative, self.right) / depth / self.tan_half / self.aspect;
        let y = dot(relative, self.up) / depth / self.tan_half;
        Some([(x + 1.0) * 0.5 * width, (1.0 - y) * 0.5 * height, depth])
    }
}

/// A frame: colour, the alpha the floor's draws leave, and depth.
pub struct Frame {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[f32; 3]>,
    pub alpha: Vec<f32>,
    depth: Vec<f32>,
}

impl Frame {
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            width,
            height,
            rgb: vec![[0.0; 3]; width * height],
            alpha: vec![0.0; width * height],
            depth: vec![f32::MAX; width * height],
        }
    }

    /// The colour at a position in 0 to 1, bilinear, clamped at the edges
    /// (the target's own sampler).
    pub fn sample(&self, u: f32, v: f32) -> [f32; 3] {
        let x = (u * self.width as f32 - 0.5).clamp(0.0, self.width as f32 - 1.0);
        let y = (v * self.height as f32 - 0.5).clamp(0.0, self.height as f32 - 1.0);
        let (x0, y0) = (x.floor() as usize, y.floor() as usize);
        let (x1, y1) = ((x0 + 1).min(self.width - 1), (y0 + 1).min(self.height - 1));
        let (fx, fy) = (x - x0 as f32, y - y0 as f32);
        let at = |x: usize, y: usize| self.rgb[y * self.width + x];
        std::array::from_fn(|k| {
            (at(x0, y0)[k] * (1.0 - fx) + at(x1, y0)[k] * fx) * (1.0 - fy)
                + (at(x0, y1)[k] * (1.0 - fx) + at(x1, y1)[k] * fx) * fy
        })
    }

    /// `target` added over this frame at each pixel's own position,
    /// weighed by this frame's alpha, and clamped: `t1 (t0.a v0.a)`.
    pub fn add_reflection(&mut self, target: &Frame) {
        for y in 0..self.height {
            for x in 0..self.width {
                let at = y * self.width + x;
                let k = self.alpha[at];
                if k <= 0.0 {
                    continue;
                }
                let u = (x as f32 + 0.5) / self.width as f32;
                let v = (y as f32 + 0.5) / self.height as f32;
                let mirrored = target.sample(u, v);
                for channel in 0..3 {
                    self.rgb[at][channel] =
                        (self.rgb[at][channel] + mirrored[channel] * k).min(1.0);
                }
            }
        }
    }

    /// An uncompressed 24-bit BMP, top row first.
    pub fn bmp(&self) -> Vec<u8> {
        let row = (self.width * 3).div_ceil(4) * 4;
        let size = 54 + row * self.height;
        let mut out = Vec::with_capacity(size);
        out.extend_from_slice(b"BM");
        out.extend_from_slice(&(size as u32).to_le_bytes());
        out.extend_from_slice(&[0; 4]);
        out.extend_from_slice(&54u32.to_le_bytes());
        out.extend_from_slice(&40u32.to_le_bytes());
        out.extend_from_slice(&(self.width as i32).to_le_bytes());
        out.extend_from_slice(&(-(self.height as i32)).to_le_bytes());
        out.extend_from_slice(&1u16.to_le_bytes());
        out.extend_from_slice(&24u16.to_le_bytes());
        out.extend_from_slice(&[0; 24]);
        for y in 0..self.height {
            for x in 0..self.width {
                let [r, g, b] = self.rgb[y * self.width + x];
                for value in [b, g, r] {
                    out.push((value.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                }
            }
            out.extend(std::iter::repeat_n(0u8, row - self.width * 3));
        }
        out
    }
}

/// One vertex in camera space with what the pixel needs.
#[derive(Clone, Copy)]
struct Vertex {
    x: f32,
    y: f32,
    z: f32,
    uv: [f32; 2],
    colour: [f32; 4],
}

fn mix(a: Vertex, b: Vertex, t: f32) -> Vertex {
    let lerp = |a: f32, b: f32| a + (b - a) * t;
    Vertex {
        x: lerp(a.x, b.x),
        y: lerp(a.y, b.y),
        z: lerp(a.z, b.z),
        uv: [lerp(a.uv[0], b.uv[0]), lerp(a.uv[1], b.uv[1])],
        colour: std::array::from_fn(|k| lerp(a.colour[k], b.colour[k])),
    }
}

/// Draws `triangles`, their points taken through `to_world` first, lit
/// `2 t0 v0`; with `alpha_from_vertex` the frame's alpha becomes `t0.a v0.a`
/// where they land, otherwise it is left as it was.
pub fn draw(
    frame: &mut Frame,
    camera: &Camera,
    to_world: &dyn Fn([f32; 3]) -> [f32; 3],
    triangles: &[SourceTri],
    textures: &[Option<Texture>],
    alpha_from_vertex: bool,
) {
    let (width, height) = (frame.width as f32, frame.height as f32);
    for tri in triangles {
        let channel = |argb: u32| {
            [
                ((argb >> 16) & 0xFF) as f32 / 255.0,
                ((argb >> 8) & 0xFF) as f32 / 255.0,
                (argb & 0xFF) as f32 / 255.0,
                ((argb >> 24) & 0xFF) as f32 / 255.0,
            ]
        };
        let mut polygon: Vec<Vertex> = (0..3)
            .map(|k| {
                let relative = sub(to_world(tri.p[k]), camera.eye);
                Vertex {
                    x: dot(relative, camera.right),
                    y: dot(relative, camera.up),
                    z: dot(relative, camera.forward),
                    uv: tri.uv[k],
                    colour: channel(tri.vertex_light[k]),
                }
            })
            .collect();
        // The near plane.
        let mut clipped = Vec::with_capacity(4);
        for k in 0..polygon.len() {
            let (a, b) = (polygon[k], polygon[(k + 1) % polygon.len()]);
            let (a_in, b_in) = (a.z >= NEAR, b.z >= NEAR);
            if a_in {
                clipped.push(a);
            }
            if a_in != b_in {
                clipped.push(mix(a, b, (NEAR - a.z) / (b.z - a.z)));
            }
        }
        polygon = clipped;
        if polygon.len() < 3 {
            continue;
        }
        let texture = tri.texture.and_then(|slot| textures.get(slot)?.as_ref());
        let screen: Vec<[f32; 3]> = polygon
            .iter()
            .map(|v| {
                [
                    (v.x / v.z / camera.tan_half / camera.aspect + 1.0) * 0.5 * width,
                    (1.0 - v.y / v.z / camera.tan_half) * 0.5 * height,
                    v.z,
                ]
            })
            .collect();
        for corner in 1..polygon.len() - 1 {
            let (i0, i1, i2) = (0, corner, corner + 1);
            let (p0, p1, p2) = (screen[i0], screen[i1], screen[i2]);
            let area = (p1[0] - p0[0]) * (p2[1] - p0[1]) - (p2[0] - p0[0]) * (p1[1] - p0[1]);
            if area.abs() < 1e-9 {
                continue;
            }
            let low_x = p0[0].min(p1[0]).min(p2[0]).floor().max(0.0) as usize;
            let high_x = (p0[0].max(p1[0]).max(p2[0]).ceil().min(width) as usize).max(low_x);
            let low_y = p0[1].min(p1[1]).min(p2[1]).floor().max(0.0) as usize;
            let high_y = (p0[1].max(p1[1]).max(p2[1]).ceil().min(height) as usize).max(low_y);
            let vertices = [polygon[i0], polygon[i1], polygon[i2]];
            for y in low_y..high_y {
                for x in low_x..high_x {
                    let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
                    let w0 = ((p1[0] - px) * (p2[1] - py) - (p2[0] - px) * (p1[1] - py)) / area;
                    let w1 = ((p2[0] - px) * (p0[1] - py) - (p0[0] - px) * (p2[1] - py)) / area;
                    let w2 = 1.0 - w0 - w1;
                    if w0 < 0.0 || w1 < 0.0 || w2 < 0.0 {
                        continue;
                    }
                    // Perspective-correct: attributes over z.
                    let inverse = [
                        1.0 / vertices[0].z,
                        1.0 / vertices[1].z,
                        1.0 / vertices[2].z,
                    ];
                    let weights = [w0 * inverse[0], w1 * inverse[1], w2 * inverse[2]];
                    let total = weights[0] + weights[1] + weights[2];
                    let z = 1.0 / total;
                    let at = y * frame.width + x;
                    if z > frame.depth[at] {
                        continue;
                    }
                    let blend = |pick: &dyn Fn(&Vertex) -> f32| {
                        (weights[0] * pick(&vertices[0])
                            + weights[1] * pick(&vertices[1])
                            + weights[2] * pick(&vertices[2]))
                            / total
                    };
                    let u = blend(&|v| v.uv[0]);
                    let v = blend(&|v| v.uv[1]);
                    let vertex: [f32; 4] = std::array::from_fn(|k| blend(&|vx| vx.colour[k]));
                    let texel = texture.map_or([1.0; 4], |texture| texture.sample(u, v));
                    frame.depth[at] = z;
                    frame.rgb[at] = std::array::from_fn(|k| (2.0 * texel[k] * vertex[k]).min(1.0));
                    if alpha_from_vertex {
                        frame.alpha[at] = texel[3] * vertex[3];
                    } else {
                        frame.alpha[at] = 0.0;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::floor_reflection;
    use crate::garage_views;
    use crate::shop_set::ShopSet;

    const SET: &str = "../nfsu2/FRONTEND/PLATFORMS/PaintShop01.BIN";

    struct Render {
        direct: Frame,
        reflected: Frame,
    }

    /// The Graphics Shop's set from `camera`, on `width` by `height`, drawn
    /// as `main.rs`'s frame draws it, without and with the reflection.
    fn render(set: &ShopSet, camera: &Camera, width: usize, height: usize) -> Render {
        let textures: Vec<Option<Texture>> = set.textures.iter().map(Texture::new).collect();
        let identity = |p: [f32; 3]| p;
        let mut direct = Frame::new(width, height);
        draw(
            &mut direct,
            camera,
            &identity,
            &set.triangles,
            &textures,
            false,
        );
        draw(
            &mut direct,
            camera,
            &identity,
            &set.floor_triangles,
            &textures,
            true,
        );
        // The room again with z turned about the floor, on a third of the
        // frame, and the platform's base, which only the mirror draws.
        let mut target = Frame::new(width / 3, height / 3);
        let mirror = |p: [f32; 3]| [p[0], p[1], 2.0 * floor_reflection::ROOM_PLANE - p[2]];
        for faces in [&set.triangles, &set.platform_base] {
            draw(&mut target, camera, &mirror, faces, &textures, false);
        }
        let mut reflected = Frame {
            width,
            height,
            rgb: direct.rgb.clone(),
            alpha: direct.alpha.clone(),
            depth: direct.depth.clone(),
        };
        reflected.add_reflection(&target);
        Render { direct, reflected }
    }

    fn write(name: &str, frame: &Frame) {
        if let Ok(dir) = std::env::var("FLOOR_PREVIEW_DIR") {
            std::fs::create_dir_all(&dir).expect("the directory");
            std::fs::write(format!("{dir}/{name}.bmp"), frame.bmp()).expect("the image");
        }
    }

    /// The Base Paint view as the PC drew it (vertical 32 degrees on its 5:4
    /// screen): the floor takes reflections where the walls' lights are
    /// mirrored, on the floor's two sides below the horizon, as the PC
    /// screenshot shows its white streaks, and nowhere the floor's alpha is
    /// 0 (the walls, the platform's base).
    #[test]
    fn the_floor_streaks_where_the_pc_does() {
        let Ok(bytes) = std::fs::read(SET) else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let set = ShopSet::parse("PaintShop01", &bytes, None, &global, None).expect("the set");
        let view = garage_views::lookup(0, false, 63, None).expect("Base Paint");
        let (width, height) = (895, 715);
        let camera = Camera::look_at(
            view.eye,
            view.look,
            view.fov.to_radians(),
            width as f32 / height as f32,
        );
        let Render { direct, reflected } = render(&set, &camera, width, height);
        write("pc_direct", &direct);
        write("pc_reflected", &reflected);
        let mut gained = Vec::new();
        for at in 0..width * height {
            let before: f32 = direct.rgb[at].iter().sum();
            let after: f32 = reflected.rgb[at].iter().sum();
            if direct.alpha[at] <= 0.0 {
                assert_eq!(before, after, "pixel {at} has no alpha and changed");
            } else {
                gained.push((after - before, at));
            }
        }
        assert!(gained.len() > width * height / 10, "the floor is in view");
        gained.sort_by(|a, b| b.0.total_cmp(&a.0));
        let strongest = &gained[..gained.len() / 100];
        assert!(strongest[0].0 > 0.2, "{} at best", strongest[0].0);
        // Where the strongest are: both sides of the floor, in the middle
        // of the frame's height.
        let (mut left, mut right) = (0, 0);
        for &(_, at) in strongest {
            let (x, y) = (
                (at % width) as f32 / width as f32,
                (at / width) as f32 / height as f32,
            );
            assert!((0.3..0.7).contains(&y), "a streak at height {y}");
            if x < 0.4 {
                left += 1;
            } else if x > 0.6 {
                right += 1;
            }
        }
        assert!(
            left > strongest.len() / 5 && right > strongest.len() / 5,
            "left {left} right {right} of {}",
            strongest.len()
        );
    }

    /// The camera the port gives the same view on its 960 by 544 (`main.rs`'s
    /// `scene_fov_y`): written for looking at, with the reflection a floor
    /// of 0.18 and a disc of 0.45 give it.
    #[test]
    fn the_vitas_frame_with_and_without() {
        let Ok(bytes) = std::fs::read(SET) else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let set = ShopSet::parse("PaintShop01", &bytes, None, &global, None).expect("the set");
        let view = garage_views::lookup(0, false, 63, None).expect("Base Paint");
        let horizontal = (view.fov * 78.67 / 71.52).to_radians();
        let vertical = 2.0 * ((horizontal * 0.5).tan() * 544.0 / 960.0).atan();
        let camera = Camera::look_at(view.eye, view.look, vertical, 960.0 / 544.0);
        let Render { direct, reflected } = render(&set, &camera, 960, 544);
        write("vita_direct", &direct);
        write("vita_reflected", &reflected);
        let sum = |frame: &Frame| frame.rgb.iter().map(|c| c[0] + c[1] + c[2]).sum::<f32>();
        assert!(sum(&reflected) > sum(&direct));
    }
}

#[cfg(test)]
mod batches {
    use crate::shop_set::ShopSet;

    /// The reflection draws the room again, so the draws it costs are the
    /// room's batches, opaque and lit, and the platform's base's one: the
    /// set's two worlds stay a few dozen batches (`PaintShop01`: the room's
    /// 2,735 faces, the base's 144 and the floor's 1,800, its three discs'
    /// 480 each and the ground's 360).
    #[test]
    fn the_sets_two_worlds_are_a_few_dozen_batches() {
        let Ok(bytes) = std::fs::read("../nfsu2/FRONTEND/PLATFORMS/PaintShop01.BIN") else {
            return;
        };
        let (global, _) = crate::region_cook::load_global_texture_packs("../nfsu2");
        let set = ShopSet::parse("PaintShop01", &bytes, None, &global, None).expect("the set");
        let room = crate::region_cook::prepare_retained_world(&set.triangles).expect("the room");
        let floor =
            crate::region_cook::prepare_retained_world(&set.floor_triangles).expect("the floor");
        eprintln!(
            "room {} batches {} triangles, floor {} batches {} triangles",
            room.batches.len(),
            room.triangles,
            floor.batches.len(),
            floor.triangles
        );
        let base =
            crate::region_cook::prepare_retained_world(&set.platform_base).expect("the base");
        assert_eq!(room.triangles, 2735);
        assert_eq!(base.triangles, 144);
        assert!(base.batches.len() <= 8, "{} batches", base.batches.len());
        assert_eq!(floor.triangles, 1800);
        assert!(room.batches.len() < 120, "{} batches", room.batches.len());
        assert!(floor.batches.len() < 40, "{} batches", floor.batches.len());
        // What `DISC02` and `DISC03` cost over `DISC01`: a few draws.
        let one: Vec<_> = set
            .floor_apart
            .iter()
            .chain(&set.discs[0])
            .cloned()
            .collect();
        let one = crate::region_cook::prepare_retained_world(&one).expect("one disc");
        assert!(floor.batches.len() <= one.batches.len() + 6);
    }
}

#[cfg(test)]
mod sets {
    use super::*;
    use crate::garage_views;
    use crate::shop_set::{self, ShopSet};

    /// Every set from its class's default view, 960 by 544, with and
    /// without the reflection: each takes some. How much depends on what
    /// the room shows the floor as much as on the floor's alpha: the
    /// Graphics Shop's walls and ceiling carry the brightest lamps.
    #[test]
    fn every_set_reflects_from_its_default_view() {
        const ROOT: &str = "../nfsu2";
        let (global, _) = crate::region_cook::load_global_texture_packs(ROOT);
        let view = garage_views::DEFAULT[0];
        let horizontal = (view.fov * 78.67 / 71.52).to_radians();
        let vertical = 2.0 * ((horizontal * 0.5).tan() * 544.0 / 960.0).atan();
        let camera = Camera::look_at(view.eye, view.look, vertical, 960.0 / 544.0);
        for name in [
            "AudioShop01",
            "CarLot01",
            "Crib01",
            "MegaloShop01",
            "PaintShop01",
            "PartsShop01",
            "PerfShop01",
        ] {
            let Ok(bytes) = std::fs::read(format!("{ROOT}/FRONTEND/PLATFORMS/{name}.BIN")) else {
                return;
            };
            let lender = shop_set::borrows(name).and_then(|lender| {
                std::fs::read(format!("{ROOT}/FRONTEND/PLATFORMS/{lender}.BIN")).ok()
            });
            let set =
                ShopSet::parse(name, &bytes, lender.as_deref(), &global, None).expect("a set");
            let textures: Vec<Option<Texture>> = set.textures.iter().map(Texture::new).collect();
            let identity = |p: [f32; 3]| p;
            let mut direct = Frame::new(960, 544);
            draw(
                &mut direct,
                &camera,
                &identity,
                &set.triangles,
                &textures,
                false,
            );
            draw(
                &mut direct,
                &camera,
                &identity,
                &set.floor_triangles,
                &textures,
                true,
            );
            let mut target = Frame::new(320, 181);
            let mirror = |p: [f32; 3]| [p[0], p[1], -p[2]];
            for faces in [&set.triangles, &set.platform_base] {
                draw(&mut target, &camera, &mirror, faces, &textures, false);
            }
            let mut reflected = Frame {
                width: direct.width,
                height: direct.height,
                rgb: direct.rgb.clone(),
                alpha: direct.alpha.clone(),
                depth: direct.depth.clone(),
            };
            reflected.add_reflection(&target);
            let sum = |frame: &Frame| frame.rgb.iter().map(|c| c[0] + c[1] + c[2]).sum::<f32>();
            let gain = (sum(&reflected) - sum(&direct)) / (960.0 * 544.0);
            assert!(gain > 0.0, "{name} took none");
            if let Ok(dir) = std::env::var("FLOOR_PREVIEW_DIR") {
                std::fs::create_dir_all(&dir).expect("the directory");
                std::fs::write(format!("{dir}/set_{name}.bmp"), reflected.bmp()).expect("an image");
            }
        }
    }

    /// The crib's Car Select on a locked slot (`career_car_select`): the
    /// padlock on the disc in front, after a step RIGHT and after a second,
    /// lit by the crib's lights as `main.rs`'s `GarageView::padlock` lights
    /// it, drawn before the floor.
    #[test]
    fn a_locked_slot_shows_its_padlock() {
        use crate::{car_envmap, car_light, car_materials, showroom};
        const ROOT: &str = "../nfsu2";
        let (Ok(bytes), Ok(raw), Ok(globalb)) = (
            std::fs::read(format!("{ROOT}/FRONTEND/PLATFORMS/Crib01.BIN")),
            std::fs::read(format!("{ROOT}/FRONTEND/FrontB.lzc")),
            std::fs::read(format!("{ROOT}/GLOBAL/GLOBALB.BUN")),
        ) else {
            return;
        };
        let frontb = gizmo_nfs::compression::decompress(&raw).expect("FrontB");
        let (global, _) = crate::region_cook::load_global_texture_packs(ROOT);
        let set = ShopSet::parse("Crib01", &bytes, None, &global, None).expect("the crib");
        let lock = shop_set::Lock::parse(&frontb).expect("LOCK");
        let view = garage_views::DEFAULT[0];
        let horizontal = (view.fov * 78.67 / 71.52).to_radians();
        let vertical = 2.0 * ((horizontal * 0.5).tan() * 544.0 / 960.0).atan();
        let camera = Camera::look_at(view.eye, view.look, vertical, 960.0 / 544.0);
        let heading = view.turntable.to_radians();
        let (sin, cos) = heading.sin_cos();
        let harmonic = car_light::car_harmonic_keys(
            &shop_set::lights_for(&shop_set::set_lights(&frontb), "Crib01").expect("its lights"),
            &car_light::Frame {
                forward: camera.forward,
                left: camera.right.map(|axis| -axis),
                up: camera.up,
            },
            &car_light::Frame {
                forward: [cos, sin, 0.0],
                left: [-sin, cos, 0.0],
                up: [0.0, 0.0, 1.0],
            },
            [0.0; 3],
            &[],
            &car_light::Scales::ORIGINAL,
        );
        let model = [
            cos, sin, 0.0, 0.0, -sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ];
        let faces = lock.triangles(
            &harmonic,
            &car_materials::parse_material_table(&globalb),
            car_envmap::local_eye(&model, view.eye, true),
            1.0,
            Some(set.textures.len()),
        );
        let textures: Vec<Option<Texture>> = set
            .textures
            .iter()
            .chain(lock.texture.as_ref())
            .map(Texture::new)
            .collect();
        let mut platform = showroom::Platform::default();
        for step in 1..=2 {
            platform.start_empty(true, true);
            platform.settle();
            let render = |locked: bool| {
                let mut frame = Frame::new(960, 544);
                let still = |p: [f32; 3]| p;
                draw(
                    &mut frame,
                    &camera,
                    &still,
                    &set.triangles,
                    &textures,
                    false,
                );
                if locked {
                    let place = |p: [f32; 3]| platform.lock_point(platform.front, heading, p);
                    draw(&mut frame, &camera, &place, &faces, &textures, false);
                }
                draw(
                    &mut frame,
                    &camera,
                    &still,
                    &set.floor_triangles,
                    &textures,
                    true,
                );
                frame
            };
            let (with, without) = (render(true), render(false));
            let changed = (0..with.rgb.len())
                .filter(|&at| with.rgb[at] != without.rgb[at])
                .count();
            if let Ok(dir) = std::env::var("FLOOR_PREVIEW_DIR") {
                std::fs::create_dir_all(&dir).expect("the directory");
                std::fs::write(format!("{dir}/lock_{step}.bmp"), with.bmp()).expect("an image");
            }
            // At most 0.8 m by 1 m, 9.4 m off, where the frame is 6 m by
            // 3.4 m: under 4% of it, less what the shackle leaves open.
            let share = changed as f32 / with.rgb.len() as f32;
            println!(
                "step {step}: the padlock {:.1}% of the frame",
                share * 100.0
            );
            assert!((0.01..0.04).contains(&share), "{share}");
        }
    }
}
