//! A racer's light in one colour a group of faces (items 14 and 160): what
//! its level of detail is drawn in from the frame it is first drawn until
//! its first light pass comes back (`car_light_job`), a few frames later.
//! The original has no such thing: `0x620AE0` lights every racer it draws at
//! every vertex, that frame. So the colour is ours, and its one aim is that
//! nothing steps where the pass takes over.
//!
//! It is the pass itself at a few [`Spots`] of the car, chosen once when the
//! car loads: places spread evenly by area over the skin's faces, over the
//! other opaque faces of the body, over a wheel's and over the glass, each
//! with its texel and its material. The spots that face the eye are lit as
//! the pass lights a vertex, the diffuse times the texture, the specular and
//! the reflection over it (`car_light::shade_reflecting`), and a group's
//! colour is the one that draws those spots' texels as bright, channel by
//! channel, as the pass makes them. One colour for the whole car would not
//! do: a dark paint is mostly specular, and what brings its texels up to
//! that makes a tyre glow.
//!
//! `racerlight --look` measures it against the pass over every car and paint.

use crate::car_light::{self, EnvLookup, Harmonic, LightMode, Surface};
use crate::car_materials;
use crate::player_car::{CarTriangle, PlayerCarAsset};

/// The faces that take a colour of their own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    /// The body's faces in the paint skin.
    Skin,
    /// The body's other faces, and what rides with it.
    Rest,
    /// The wheels'.
    Wheel,
    /// The windows.
    Glass,
}

/// How many [`Group`]s there are.
pub const GROUPS: usize = 4;

/// How many spots each group is given (ours).
const SPOTS: [usize; GROUPS] = [64, 64, 12, 8];
/// How many frames a racer's colours are kept for at the least (ours): its
/// first pass is back within a few.
pub const KEEP: u32 = 4;
/// The most a colour carries, as the shader's diffuse; the draw's tint scale.
pub const MOST: f32 = 2.0;
/// The darkest a group's texels count as: past it a colour would only
/// amplify a black texture.
const DARKEST: f32 = 1.0 / 255.0;

/// A place on the car: where it is, which way its vertices' normals and its
/// face look, and what it is made of, its texel in the surface's base.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Spot {
    position: [f32; 3],
    normal: [f32; 3],
    face: [f32; 3],
    surface: Surface,
}

/// A racer's spots, and the texture slot its skin is in.
#[derive(Clone, Debug, Default)]
pub struct Spots {
    groups: [Vec<Spot>; GROUPS],
    pub skin: Option<usize>,
}

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|k| a[k] - b[k])
}

/// `v` at unit length and its length.
fn unit(v: [f32; 3]) -> ([f32; 3], f32) {
    let length = dot(v, v).sqrt();
    (v.map(|x| x / length.max(1.0e-9)), length)
}

/// A face's normal, on its vertices' side, and twice its area.
fn face_of(triangle: &CarTriangle) -> ([f32; 3], f32) {
    let [a, b, c] = triangle.p;
    let (u, v) = (sub(b, a), sub(c, a));
    let cross = [
        u[1] * v[2] - u[2] * v[1],
        u[2] * v[0] - u[0] * v[2],
        u[0] * v[1] - u[1] * v[0],
    ];
    let (normal, area) = unit(cross);
    if dot(normal, triangle.n[0]) < 0.0 {
        (normal.map(|x| -x), area)
    } else {
        (normal, area)
    }
}

/// `count` of `faces`, spread evenly over their area in the order they come:
/// the face under each of `count` evenly spaced marks along the areas laid
/// end to end, so a large face may hold several and a sliver none.
fn spread<'a>(
    faces: impl Iterator<Item = &'a CarTriangle> + Clone,
    count: usize,
) -> impl Iterator<Item = &'a CarTriangle> {
    let whole: f32 = faces.clone().map(|face| face_of(face).1).sum();
    let step = whole / count as f32;
    let (mut along, mut mark) = (0.0f32, 0.5 * step);
    faces.flat_map(move |face| {
        along += face_of(face).1;
        let mut here = 0;
        while step > 0.0 && mark < along {
            mark += step;
            here += 1;
        }
        std::iter::repeat_n(face, here)
    })
}

/// The spot in the middle of a face of `group`; the glass is drawn in
/// `glass`, else in its own colour.
fn spot(
    asset: &PlayerCarAsset,
    triangle: &CarTriangle,
    group: Group,
    glass: Option<[u8; 3]>,
) -> Spot {
    let texture = triangle.texture.and_then(|slot| asset.textures.get(slot));
    let texel = texture.and_then(|texture| {
        let place = |k: usize, size: usize| {
            let middle = triangle.uv.iter().map(|uv| uv[k]).sum::<f32>() / 3.0;
            ((middle.rem_euclid(1.0) * size as f32) as usize).min(size.max(1) - 1)
        };
        let width = texture.width as usize;
        let at = 4 * (place(1, texture.height as usize) * width + place(0, width));
        let &[red, green, blue, alpha] = texture.rgba.get(at..at + 4)? else {
            return None;
        };
        Some([red, green, blue, alpha].map(|byte| f32::from(byte) / 255.0))
    });
    let mean = |of: &[[f32; 3]; 3]| -> [f32; 3] {
        std::array::from_fn(|k| (of[0][k] + of[1][k] + of[2][k]) / 3.0)
    };
    let base = glass
        .filter(|_| group == Group::Glass)
        .unwrap_or(triangle.base_color)
        .map(|byte| f32::from(byte) / 255.0);
    Spot {
        position: mean(&triangle.p),
        normal: unit(mean(&triangle.n)).0,
        face: face_of(triangle).0,
        surface: Surface {
            shader: asset
                .shaders
                .get(usize::from(triangle.shader))
                .copied()
                .unwrap_or(car_materials::MISSING_SHADER),
            base: texel.map_or(base, |[red, green, blue, _]| [red, green, blue]),
            // `texA`: the skin's own, its paint's gloss and each vinyl's; the
            // `WINDOW` texture's on the glass.
            texture_alpha: match (group, texel) {
                (Group::Skin, Some([.., alpha])) => alpha,
                (Group::Glass, _) => car_materials::WINDOW_TEXTURE_ALPHA,
                _ => 1.0,
            },
            translucent: group == Group::Glass,
            alpha_per_texel: false,
            envmap: triangle.envmap,
        },
    }
}

/// What a racer is drawn in until its first [`turn`], each [`Group`]'s mean
/// over every car and paint in the key lights (`racerlight --look`).
pub const PLAIN: [[f32; 3]; GROUPS] = [[0.54; 3], [0.46; 3], [0.21; 3], [1.19; 3]];

/// A racer's colours from frame to frame: taken in its [`turn`]s, as a take
/// lights some seventy spots where the pass lights thousands of vertices.
#[derive(Clone, Copy, Debug, Default)]
pub struct Held(Option<(u32, [[f32; 3]; GROUPS])>);

impl Held {
    /// The colours taken at frame `now`.
    pub fn taken(now: u32, colours: [[f32; 3]; GROUPS]) -> Held {
        Held(Some((now, colours)))
    }

    /// Its last colours, or [`PLAIN`] before its first.
    pub fn colours(&self) -> [[f32; 3]; GROUPS] {
        self.0.map_or(PLAIN, |(_, colours)| colours)
    }
}

/// Which racer takes its colours on frame `now`, of those drawn in one
/// colour (`held`, `None` for any other): one a frame at the most, as a
/// race's first frames draw every racer so and a take is most of a
/// millisecond. The first that never took any, or else the one whose
/// colours are the oldest, [`KEEP`] frames at the least; the others draw in
/// what they hold.
pub fn turn(now: u32, held: impl Iterator<Item = Option<Held>>) -> Option<usize> {
    held.enumerate()
        .filter_map(|(racer, held)| {
            let age = held?
                .0
                .map_or(u32::MAX, |(taken, _)| now.wrapping_sub(taken));
            (age >= KEEP).then_some((racer, age))
        })
        .max_by_key(|&(racer, age)| (age, std::cmp::Reverse(racer)))
        .map(|(racer, _)| racer)
}

impl Spots {
    /// `asset`'s, its textures' texels still held. The hood counts with the
    /// body, apart or not. `glass` is the colour its windows are drawn in.
    pub fn of(asset: &PlayerCarAsset, glass: Option<[u8; 3]>) -> Spots {
        let hashes = car_materials::skin_hashes(&asset.name);
        let skinned = |triangle: &CarTriangle| hashes.contains(&triangle.texture_hash);
        let clear = |triangle: &CarTriangle| triangle.surface == car_materials::SurfaceClass::Glass;
        let body = || asset.body_model.iter().chain(&asset.hood_model);
        let skin = body().filter(|triangle| skinned(triangle));
        let rest = body().filter(|triangle| !skinned(triangle) && !clear(triangle));
        let wheel = asset.wheel_model.iter().filter(|triangle| !clear(triangle));
        let windows = body().filter(|triangle| clear(triangle) && !skinned(triangle));
        let at = |group: Group| move |triangle| spot(asset, triangle, group, glass);
        Spots {
            skin: skin.clone().find_map(|triangle| triangle.texture),
            groups: [
                spread(skin, SPOTS[0]).map(at(Group::Skin)).collect(),
                spread(rest, SPOTS[1]).map(at(Group::Rest)).collect(),
                spread(wheel, SPOTS[2]).map(at(Group::Wheel)).collect(),
                spread(windows, SPOTS[3]).map(at(Group::Glass)).collect(),
            ],
        }
    }

    /// Each [`Group`]'s colour, 0 to [`MOST`], for the light and the eye the
    /// racer's pass takes (`racer_look::light_inputs`), its scale on the
    /// specular, and the sky it reflects where it reflects.
    pub fn colours(
        &self,
        harmonic: &Harmonic,
        eye: [f32; 3],
        specular: f32,
        environment: Option<&EnvLookup>,
    ) -> [[f32; 3]; GROUPS] {
        let toward = unit(eye).0;
        std::array::from_fn(|group| {
            let mode = if group == Group::Wheel as usize {
                LightMode::Axle
            } else {
                LightMode::Full
            };
            let (mut lit, mut bare, mut shown) = ([0.0f32; 3], [0.0f32; 3], 0.0f32);
            for spot in &self.groups[group] {
                let seen = dot(spot.face, toward);
                if !(seen > 0.0) {
                    continue;
                }
                let (diffuse, added, _) = car_light::shade_reflecting(
                    harmonic,
                    &spot.surface,
                    spot.normal,
                    unit(sub(eye, spot.position)).0,
                    mode,
                    specular,
                    environment,
                );
                for channel in 0..3 {
                    lit[channel] += seen * (diffuse[channel] + added[channel]).min(1.0);
                    bare[channel] += seen * spot.surface.base[channel];
                }
                shown += seen;
            }
            std::array::from_fn(|channel| {
                (lit[channel] / bare[channel].max(DARKEST * shown).max(1.0e-9)).min(MOST)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_light::{car_harmonic, Frame};
    use crate::car_materials::{CarShader, SurfaceClass, MISSING_SHADER};

    const CAR: Frame = Frame {
        forward: [1.0, 0.0, 0.0],
        left: [0.0, 1.0, 0.0],
        up: [0.0, 0.0, 1.0],
    };

    /// The key lights of a camera at `eye` looking at the car.
    fn lights(eye: [f32; 3]) -> Harmonic {
        let forward = unit(eye).0.map(|x| -x);
        let left = unit([-forward[1], forward[0], 0.0]).0;
        let up = [
            forward[1] * left[2] - forward[2] * left[1],
            forward[2] * left[0] - forward[0] * left[2],
            forward[0] * left[1] - forward[1] * left[0],
        ];
        car_harmonic(&Frame { forward, left, up }, &CAR, [0.0; 3], &[])
    }

    fn side(normal: [f32; 3], base: [f32; 3], glossy: bool) -> Spot {
        let shader = CarShader {
            diffuse_min: [0.8; 4],
            diffuse_range: [0.2; 4],
            specular_min: if glossy { [1.3; 3] } else { [0.0; 3] },
            specular_range: [0.0; 3],
            specular_power: 1.3,
            ..MISSING_SHADER
        };
        Spot {
            position: normal.map(|x| x * 0.8),
            normal,
            face: normal,
            surface: Surface {
                shader,
                base,
                texture_alpha: 0.5,
                translucent: false,
                alpha_per_texel: false,
                envmap: false,
            },
        }
    }

    fn triangle(size: f32) -> CarTriangle {
        CarTriangle {
            p: [[0.0; 3], [size, 0.0, 0.0], [0.0, size, 0.0]],
            uv: [[0.0; 2]; 3],
            texture: None,
            base_color: [255; 3],
            surface: SurfaceClass::Plain,
            n: [[0.0, 0.0, 1.0]; 3],
            shader: 0,
            texture_hash: 0,
            envmap: false,
        }
    }

    /// The spots lie by area: a face of four times another's holds four
    /// times its spots, and a sliver none; no faces, no spots.
    #[test]
    fn the_spots_are_spread_by_area() {
        let faces = [triangle(1.0), triangle(0.01), triangle(2.0)];
        let on = |face: &CarTriangle| {
            spread(faces.iter(), 10)
                .filter(|spot| std::ptr::eq(*spot, face))
                .count()
        };
        assert_eq!([on(&faces[0]), on(&faces[1]), on(&faces[2])], [2, 0, 8]);
        assert_eq!(spread([].iter(), 10).count(), 0);
    }

    /// A group drawn in its colour is as bright as its pass, a dark skin's
    /// colour the higher for its specular, and a group's own: the rest of
    /// the body is not raised with the paint.
    #[test]
    fn a_groups_colour_is_its_passs() {
        let eye = [2.0, 1.8, 0.7];
        let harmonic = lights(eye);
        let (front, left) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let dark = [0.20, 0.10, 0.05];
        let spots = Spots {
            groups: [
                vec![
                    side(front, dark, true),
                    side(left, dark, true),
                    // Behind the car: no part of it.
                    side([-1.0, 0.0, 0.0], [1.0; 3], true),
                ],
                vec![side(front, [0.5; 3], false), side(left, [0.5; 3], false)],
                Vec::new(),
                Vec::new(),
            ],
            skin: None,
        };
        let [skin, rest, none, _] = spots.colours(&harmonic, eye, 1.0, None);
        let toward = unit(eye).0;
        for channel in 0..3 {
            let (mut pass, mut drawn) = (0.0, 0.0);
            for spot in &spots.groups[0][..2] {
                let (diffuse, added, _) = car_light::shade_split(
                    &harmonic,
                    &spot.surface,
                    spot.normal,
                    unit(sub(eye, spot.position)).0,
                    LightMode::Full,
                    1.0,
                );
                let seen = dot(spot.face, toward);
                pass += seen * (diffuse[channel] + added[channel]);
                drawn += seen * dark[channel] * skin[channel];
            }
            assert!((pass - drawn).abs() < 1.0e-4, "{pass} {drawn}");
        }
        assert!(
            skin[2] > skin[1] && skin[1] > skin[0] && skin[0] > rest[0],
            "{skin:?} {rest:?}"
        );
        assert!(rest[0] > 0.0);
        assert_eq!(none, [0.0; 3]);
        // A black skin asks for no more than the draw carries.
        let mut shiny = side(front, [0.0; 3], true);
        shiny.surface.shader.specular_min = [50.0; 3];
        let black = Spots {
            groups: [vec![shiny], Vec::new(), Vec::new(), Vec::new()],
            skin: None,
        };
        assert_eq!(black.colours(&harmonic, eye, 1.0, None)[0], [MOST; 3]);
    }

    /// A grid of five first drawn on one frame: a take a frame down the
    /// grid, no car's second before every car's first, each in the plain
    /// colours until its own; then the oldest, never younger than [`KEEP`].
    #[test]
    fn one_racer_takes_its_colours_a_frame() {
        let mut held = [Held::default(); 5];
        let mut turns = Vec::new();
        for now in 100u32..108 {
            let racer = turn(now, held.iter().copied().map(Some));
            if now == 101 {
                assert_eq!(held[0].colours()[0][0], 100.0);
                assert_eq!(held[1].colours(), PLAIN);
            }
            if let Some(racer) = racer {
                held[racer] = Held::taken(now, [[now as f32; 3]; GROUPS]);
            }
            turns.push(racer);
        }
        assert_eq!(turns, [0, 1, 2, 3, 4, 0, 1, 2].map(Some));
        // Two of them left in one colour: their takes keep their distance.
        let mut turns = Vec::new();
        for now in 108u32..114 {
            let racer = turn(
                now,
                held.iter()
                    .enumerate()
                    .map(|(racer, held)| (racer > 2).then_some(*held)),
            );
            if let Some(racer) = racer {
                held[racer] = Held::taken(now, [[now as f32; 3]; GROUPS]);
            }
            turns.push(racer);
        }
        assert_eq!(turns, [Some(3), Some(4), None, None, Some(3), Some(4)]);
        assert_eq!(turn(0, std::iter::empty()), None);
        assert_eq!(turn(0, [None, None].into_iter()), None);
    }
}
