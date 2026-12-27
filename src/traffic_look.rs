//! What a traffic car takes from the world round it (item 84): its shadow on
//! the ground and its light. `0x6162E0` draws every traffic car as
//! `0x620AE0` draws the others: lit by `0x48ED60` from the key lights at
//! `0x7F3F00` and the lamps that reach it, and over the ground grid with its
//! own `<CAR>_SHADOWIG` (`car_shadow`), read here from that renderer itself:
//! the same grid, scales, lifts, fade and `|up_z|`, only while the car shadow
//! option (`0x870CC0`) is not 0 (`0x616D30`), and with no reach or level of
//! detail of its own. A car under 4 across (`0x48ACB0`) or out of the view
//! draws neither body nor shadow; every other car draws both.
//!
//! Up to 24 cars a frame on the main thread, so three things here are ours:
//!
//! - **the ground under the grid** is the plane the car's stand found under
//!   its wheels (`traffic::Traffic::stand`), where the original asks the
//!   world under each of the 16 points. A struck car has no such plane and
//!   asks as the original does, once where it lies still;
//! - **one draw for the cars of a model whose shadows are as dark** to 4 of
//!   255;
//! - **one colour a car**, [`tint`], where the original lights each vertex:
//!   the mean of its diffuse over the sides of the car's box the eye sees,
//!   and its specular, which is most of what a traffic car shows at night,
//!   spread over the skin (`trafficlook` measures both against the
//!   original's vertices).
//!   Taken every [`LIGHT_FRAMES`] frames, each car on its own frame, and
//!   drawn on the way from the one to the next, so nothing steps.

use crate::car_light::{shade_split, Harmonic, LightMode, Surface};
use crate::car_materials::CarShader;
use crate::car_shadow::{Grid, Plane};

/// How many frames a car's light is kept for (ours).
pub const LIGHT_FRAMES: u8 = 4;
/// How far a struck car moves, metres, or turns, over an axis's length,
/// before its grid is laid again.
const STILL: f32 = 0.01;
const STILL_AXIS: f32 = 0.003;
/// Shadows this near in alpha are one draw.
const ALPHA_STEP: u8 = 4;
/// The darkest a skin counts as when the specular is spread over it.
const DARKEST_SKIN: f32 = 0.1;

/// How bright a skin is over its car, 0 to 1: the luminance of `texels`
/// (RGBA8, `width` by `height`) at the middle of each of `faces`, each face,
/// its corners and their texture coordinates, by its area.
pub fn brightness(
    faces: impl Iterator<Item = ([[f32; 3]; 3], [[f32; 2]; 3])>,
    texels: &[u8],
    (width, height): (u32, u32),
) -> f32 {
    let (mut sum, mut all) = (0.0f32, 0.0f32);
    for (p, uv) in faces {
        let side = |to: usize| -> [f32; 3] { std::array::from_fn(|k| p[to][k] - p[0][k]) };
        let (a, b) = (side(1), side(2));
        let area = (a[1] * b[2] - a[2] * b[1])
            .hypot(a[2] * b[0] - a[0] * b[2])
            .hypot(a[0] * b[1] - a[1] * b[0]);
        let place = |k: usize, size: u32| {
            let middle = (uv[0][k] + uv[1][k] + uv[2][k]) / 3.0;
            ((middle.rem_euclid(1.0) * size as f32) as usize).min(size.max(1) as usize - 1)
        };
        let at = (place(1, height) * width as usize + place(0, width)) * 4;
        let Some(&[red, green, blue]) = texels.get(at..at + 3) else {
            continue;
        };
        sum += area * (0.299 * f32::from(red) + 0.587 * f32::from(green) + 0.114 * f32::from(blue));
        all += area;
    }
    if all > 0.0 {
        sum / all / 255.0
    } else {
        0.0
    }
}

/// The light of a car in one colour, 0 to 2, to draw its texture at, for an
/// eye toward `to_eye` in the car's own space. Ours, out of `IDI_CAR_FX`'s
/// two terms, which the original takes at every vertex:
///
/// - the diffuse on the three sides of the box `half` that face the eye,
///   each weighed by the area it shows;
/// - the specular of a face square to the eye, which is about the mean over
///   the car's rounder faces. The shader adds it over the texture; one colour
///   can only multiply, so it goes over `skin`, the skin's [`brightness`],
///   and the car is as bright as the two make it.
pub fn tint(
    harmonic: &Harmonic,
    to_eye: [f32; 3],
    half: [f32; 3],
    paint: &CarShader,
    skin: f32,
) -> [f32; 3] {
    let length = (to_eye[0] * to_eye[0] + to_eye[1] * to_eye[1] + to_eye[2] * to_eye[2])
        .sqrt()
        .max(1.0e-3);
    let to_eye = to_eye.map(|v| v / length);
    let surface = Surface {
        shader: *paint,
        base: [1.0; 3],
        texture_alpha: 1.0,
        translucent: false,
        alpha_per_texel: false,
        envmap: false,
    };
    let shade = |normal| shade_split(harmonic, &surface, normal, to_eye, LightMode::Full, 1.0);
    let areas = [half[1] * half[2], half[0] * half[2], half[0] * half[1]];
    let (mut sum, mut shown) = ([0.0f32; 3], 0.0f32);
    for axis in 0..3 {
        let seen = areas[axis] * to_eye[axis].abs();
        if !(seen > 0.0) {
            continue;
        }
        let mut normal = [0.0f32; 3];
        normal[axis] = to_eye[axis].signum();
        let (diffuse, _, _) = shade(normal);
        for channel in 0..3 {
            sum[channel] += seen * diffuse[channel];
        }
        shown += seen;
    }
    if !(shown > 0.0) {
        return sum;
    }
    let (_, specular, _) = shade(to_eye);
    let skin = skin.max(DARKEST_SKIN);
    std::array::from_fn(|channel| (sum[channel] / shown + specular[channel] / skin).min(2.0))
}

/// The views that draw traffic, each with its own camera and so its own
/// light on a car.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Main,
    Mirror,
}

/// One car's light in one view: between the last two taken.
#[derive(Clone, Copy, Debug, Default)]
struct Light {
    /// The frame it was last asked for.
    asked: u32,
    /// Frames since `to` was taken, up to [`LIGHT_FRAMES`]; 0 before the
    /// first.
    age: u8,
    from: [f32; 3],
    to: [f32; 3],
}

impl Light {
    fn now(&self) -> [f32; 3] {
        let along = f32::from(self.age) / f32::from(LIGHT_FRAMES);
        std::array::from_fn(|k| self.from[k] + (self.to[k] - self.from[k]) * along)
    }
}

/// Where a car stands: its origin and its axes, forward, left and up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pose {
    pub origin: [f32; 3],
    pub axes: [[f32; 3]; 3],
}

impl Pose {
    fn near(&self, other: &Pose) -> bool {
        let within = |a: &[f32; 3], b: &[f32; 3], reach: f32| {
            a.iter().zip(b).all(|(a, b)| (a - b).abs() <= reach)
        };
        within(&self.origin, &other.origin, STILL)
            && self
                .axes
                .iter()
                .zip(&other.axes)
                .all(|(a, b)| within(a, b, STILL_AXIS))
    }
}

/// A struck car's grid, kept while the car lies still; one that found no
/// ground is asked for again, as the ground may yet load.
#[derive(Clone, Copy, Debug)]
struct Kept {
    model: usize,
    pose: Pose,
    strength: f32,
    grid: Option<Grid>,
}

/// One frame's shadow to draw.
#[derive(Clone, Copy, Debug)]
struct Laid {
    model: u16,
    step: u8,
    grid: Grid,
}

/// Shadows that are one draw: a model's, as dark as each other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Run {
    pub model: usize,
    pub alpha: u8,
    pub vertices: usize,
    first: usize,
    /// Where the next run starts.
    pub end: usize,
}

/// What the traffic's look did and took, for the run log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    /// Cars drawn with a light, and of them the lights taken afresh.
    pub lit: u32,
    pub taken: u32,
    pub light_us: u64,
    /// Shadows laid, of them those that asked the world, and their draws.
    pub shadows: u32,
    pub asked: u32,
    pub draws: u32,
    pub shadow_us: u64,
}

impl Tally {
    /// A frame's part of `frames`' work.
    pub fn line(&self, frames: u32) -> String {
        let frames = frames.max(1) as f32;
        let each = |count: u32| count as f32 / frames;
        let ms = |micros: u64| micros as f32 / 1000.0 / frames;
        format!(
            "shadows {:.1} a frame in {:.1} draws, {:.2} asking the ground, {:.3} ms; lights {:.1}, {:.1} taken, {:.3} ms",
            each(self.shadows),
            each(self.draws),
            each(self.asked),
            ms(self.shadow_us),
            each(self.lit),
            each(self.taken),
            ms(self.light_us),
        )
    }
}

/// The traffic's look from frame to frame. Nothing here allocates once every
/// car has been seen.
#[derive(Default)]
pub struct Look {
    frame: u32,
    lights: [Vec<Light>; 2],
    kept: Vec<Option<Kept>>,
    laid: Vec<Laid>,
    /// `laid`'s places in the order they are drawn.
    order: Vec<u16>,
    pub tally: Tally,
}

impl Look {
    /// Once a frame, before either view.
    pub fn begin_frame(&mut self) {
        self.frame = self.frame.wrapping_add(1);
        self.laid.clear();
        self.order.clear();
    }

    /// Car `car`'s light in `view` this frame; `take` works it out afresh,
    /// at its turn and where the car was not in the view the frame before.
    pub fn light(
        &mut self,
        view: View,
        car: usize,
        take: &mut dyn FnMut() -> [f32; 3],
    ) -> [f32; 3] {
        let lights = &mut self.lights[view as usize];
        if lights.len() <= car {
            lights.resize(car + 1, Light::default());
        }
        let light = &mut lights[car];
        self.tally.lit += 1;
        if light.age == 0 || light.asked.wrapping_add(1) != self.frame {
            let now = take();
            self.tally.taken += 1;
            *light = Light {
                asked: self.frame,
                age: LIGHT_FRAMES,
                from: now,
                to: now,
            };
            return now;
        }
        light.asked = self.frame;
        if (self.frame.wrapping_add(car as u32)) % u32::from(LIGHT_FRAMES) == 0 {
            light.from = light.now();
            light.to = take();
            light.age = 0;
            self.tally.taken += 1;
        }
        light.age = (light.age + 1).min(LIGHT_FRAMES);
        light.now()
    }

    /// Lays car `car`'s shadow for this frame, a `model`'s of footprint
    /// `low` to `high`, standing at `pose`: on `stand` where it has one, else
    /// on the `ground` under each point. `strength` is the car shadow
    /// setting's.
    #[allow(clippy::too_many_arguments)]
    pub fn lay(
        &mut self,
        car: usize,
        model: usize,
        pose: Pose,
        (low, high): ([f32; 2], [f32; 2]),
        strength: f32,
        stand: Option<Plane>,
        ground: &mut dyn FnMut([f32; 2]) -> Option<f32>,
    ) {
        let [forward, left, up] = pose.axes;
        let axes = [[forward[0], forward[1]], [left[0], left[1]]];
        // `|up_z|` (`0x617267`).
        let dark = strength * up[2].abs();
        let grid = match stand {
            Some(plane) => {
                if let Some(kept) = self.kept.get_mut(car) {
                    *kept = None;
                }
                let mut under = |at: [f32; 2]| Some(plane.height(at));
                Grid::lay(pose.origin, axes, low, high, dark, &mut under)
            }
            None => {
                if self.kept.len() <= car {
                    self.kept.resize(car + 1, None);
                }
                match &self.kept[car] {
                    Some(kept)
                        if kept.grid.is_some()
                            && kept.model == model
                            && kept.strength == strength
                            && kept.pose.near(&pose) =>
                    {
                        kept.grid
                    }
                    _ => {
                        self.tally.asked += 1;
                        let grid = Grid::lay(pose.origin, axes, low, high, dark, ground);
                        self.kept[car] = Some(Kept {
                            model,
                            pose,
                            strength,
                            grid,
                        });
                        grid
                    }
                }
            }
        };
        if let Some(grid) = grid {
            self.laid.push(Laid {
                model: model as u16,
                step: grid.alpha / ALPHA_STEP,
                grid,
            });
        }
    }

    /// The frame's shadows put in the order [`Look::run`] reads them.
    pub fn order_shadows(&mut self) {
        self.tally.shadows += self.laid.len() as u32;
        self.order.clear();
        self.order.extend(0..self.laid.len() as u16);
        let laid = &self.laid;
        self.order
            .sort_unstable_by_key(|&at| (laid[usize::from(at)].model, laid[usize::from(at)].step));
    }

    fn ordered(&self, from: usize) -> impl Iterator<Item = &Laid> + '_ {
        self.order
            .get(from..)
            .unwrap_or(&[])
            .iter()
            .map(|&at| &self.laid[usize::from(at)])
    }

    /// The draw that starts at shadow `first`, 0 for the frame's first;
    /// `None` past the last.
    pub fn run(&self, first: usize) -> Option<Run> {
        let head = self.ordered(first).next()?;
        let alike = self
            .ordered(first)
            .take_while(|laid| (laid.model, laid.step) == (head.model, head.step));
        let (count, vertices) = alike.fold((0, 0), |(count, vertices), laid| {
            (count + 1, vertices + laid.grid.vertex_count())
        });
        Some(Run {
            model: usize::from(head.model),
            alpha: head.step * ALPHA_STEP + ALPHA_STEP / 2,
            vertices,
            first,
            end: first + count,
        })
    }

    /// `run`'s vertices, [`Run::vertices`] of them.
    pub fn vertices(&self, run: Run) -> impl Iterator<Item = ([f32; 3], [f32; 2])> + '_ {
        self.ordered(run.first)
            .take(run.end - run.first)
            .flat_map(|laid| laid.grid.vertices())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_light::{car_harmonic, Frame, Lamp};
    use crate::car_materials::MISSING_SHADER;

    const LEVEL: [[f32; 3]; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    const FOOTPRINT: ([f32; 2], [f32; 2]) = ([-2.3, -1.0], [2.3, 1.0]);

    fn pose(x: f32, y: f32) -> Pose {
        Pose {
            origin: [x, y, 0.2],
            axes: LEVEL,
        }
    }

    fn flat(height: f32) -> Option<Plane> {
        Some(Plane {
            point: [0.0, 0.0, height],
            slope: [0.0; 2],
        })
    }

    fn matte() -> CarShader {
        CarShader {
            diffuse_min: [1.0; 4],
            diffuse_range: [0.0; 4],
            ..MISSING_SHADER
        }
    }

    /// A box car's one colour is the mean of what its sides take: seen from
    /// one side alone, that side's; from a corner, between the two sides',
    /// and nearer the larger one's.
    #[test]
    fn a_tint_is_the_mean_of_the_sides_the_eye_sees() {
        let frame = Frame {
            forward: LEVEL[0],
            left: LEVEL[1],
            up: LEVEL[2],
        };
        let lamp = Lamp {
            position: [0.0, 6.0, 0.0],
            colour: [255, 128, 0],
            inner: 10.0,
            outer: 20.0,
        };
        let harmonic = car_harmonic(&frame, &frame, [0.0; 3], &[lamp]);
        let half = [2.2, 0.9, 0.7];
        let paint = matte();
        let side = tint(&harmonic, [0.0, 5.0, 0.0], half, &paint, 0.3);
        let back = tint(&harmonic, [-5.0, 0.0, 0.0], half, &paint, 0.3);
        let expected = harmonic.eval([0.0, 1.0, 0.0]);
        for channel in 0..3 {
            assert!((side[channel] - expected[channel].clamp(0.0, 2.0)).abs() < 1.0e-5);
        }
        assert!(side[0] > back[0] + 0.2, "{side:?} {back:?}");
        let corner = tint(&harmonic, [-5.0, 5.0, 0.0], half, &paint, 0.3);
        let middle = 0.5 * (side[0] + back[0]);
        assert!(corner[0] > middle && corner[0] < side[0], "{corner:?}");
        // The lamp's colour, not a grey.
        assert!(side[0] > side[1] && side[1] > side[2]);
        assert!(tint(&harmonic, [0.0; 3], half, &paint, 0.3)
            .iter()
            .all(|c| c.is_finite()));
    }

    /// A glossy skin is as bright in one colour as its texture under the
    /// diffuse with the specular over it, darker skins drawn at more, up to
    /// the 2 the tint can carry.
    #[test]
    fn the_specular_goes_over_the_skin() {
        let frame = Frame {
            forward: LEVEL[0],
            left: LEVEL[1],
            up: LEVEL[2],
        };
        let camera = Frame {
            forward: [0.0, -1.0, 0.0],
            left: [1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
        };
        let harmonic = car_harmonic(&camera, &frame, [0.0; 3], &[]);
        let glossy = CarShader {
            specular_min: [1.0; 3],
            specular_power: 0.4,
            ..matte()
        };
        let (to_eye, half) = ([0.0, 5.0, 0.0], [2.2, 0.9, 0.7]);
        let dull = tint(&harmonic, to_eye, half, &matte(), 0.3);
        let over = |skin: f32| -> [f32; 3] {
            let lit = tint(&harmonic, to_eye, half, &glossy, skin);
            std::array::from_fn(|k| (lit[k] - dull[k]) * skin)
        };
        let (light, middle) = (over(0.6), over(0.3));
        assert!(middle.iter().all(|&added| added > 0.01), "{middle:?}");
        for channel in 0..3 {
            assert!((light[channel] - middle[channel]).abs() < 1.0e-4);
        }
        // No brighter than the tint carries, however dark the skin.
        let bright = CarShader {
            specular_min: [50.0; 3],
            ..glossy
        };
        assert_eq!(tint(&harmonic, to_eye, half, &bright, 0.0), [2.0; 3]);
    }

    /// A skin's brightness is its texels' where the faces lie, by their
    /// areas.
    #[test]
    fn a_skins_brightness_is_its_faces() {
        // White on the left half, black on the right.
        let texels = [255u8, 255, 255, 255, 0, 0, 0, 255];
        let face = |size: f32, u: f32| {
            (
                [[0.0; 3], [size, 0.0, 0.0], [0.0, size, 0.0]],
                [[u, 0.5]; 3],
            )
        };
        let mean = |faces: Vec<_>| brightness(faces.into_iter(), &texels, (2, 1));
        assert!((mean(vec![face(1.0, 0.25)]) - 1.0).abs() < 1.0e-3);
        assert!(mean(vec![face(1.0, 0.75)]).abs() < 1.0e-3);
        assert!((mean(vec![face(1.0, 0.25), face(2.0, 1.75)]) - 0.2).abs() < 1.0e-3);
        assert_eq!(mean(Vec::new()), 0.0);
    }

    /// A car's light is taken at once where it comes into view, then a car
    /// every fourth frame, and never steps by more than a quarter of the way
    /// to the light just taken.
    #[test]
    fn a_light_is_taken_every_fourth_frame_and_never_steps() {
        let mut look = Look::default();
        let mut target = [0.2f32; 3];
        look.begin_frame();
        assert_eq!(look.light(View::Main, 3, &mut || target), target);
        assert_eq!(look.tally.taken, 1);
        target = [1.0; 3];
        let mut last = 0.2;
        for _ in 0..12 {
            look.begin_frame();
            let now = look.light(View::Main, 3, &mut || target)[0];
            assert!(
                now >= last - 1.0e-6 && now - last <= 0.2 + 1.0e-5,
                "{last} {now}"
            );
            last = now;
        }
        assert_eq!(last, 1.0);
        assert_eq!(look.tally.taken, 1 + 3);
        assert_eq!(look.tally.lit, 13);
        // Out of the view for a frame: taken at once.
        look.begin_frame();
        look.begin_frame();
        target = [0.5; 3];
        assert_eq!(look.light(View::Main, 3, &mut || target), target);
        // The mirror keeps its own.
        assert_eq!(look.light(View::Mirror, 3, &mut || [0.1; 3]), [0.1; 3]);
        look.begin_frame();
        assert_eq!(look.light(View::Main, 3, &mut || target), target);
    }

    /// 16 cars take four lights a frame.
    #[test]
    fn the_cars_take_their_turns() {
        let mut look = Look::default();
        for frame in 0..9 {
            look.begin_frame();
            let before = look.tally.taken;
            for car in 0..16 {
                look.light(View::Main, car, &mut || [1.0; 3]);
            }
            let taken = look.tally.taken - before;
            assert_eq!(taken, if frame == 0 { 16 } else { 4 });
        }
    }

    /// Cars of one model on a flat road are one draw, in the grid's own
    /// vertices; another model, or a shadow much fainter, is another.
    #[test]
    fn a_models_shadows_are_one_draw() {
        let mut look = Look::default();
        let mut none = |_: [f32; 2]| -> Option<f32> { panic!("asked the world") };
        look.begin_frame();
        for (car, model, height) in [(0, 5, 0.0), (1, 2, 0.0), (2, 5, 0.0), (3, 5, -1.5)] {
            let at = pose(10.0 * car as f32, 0.0);
            look.lay(car, model, at, FOOTPRINT, 1.0, flat(height), &mut none);
        }
        look.order_shadows();
        let mut runs = Vec::new();
        let mut at = 0;
        while let Some(run) = look.run(at) {
            assert_eq!(look.vertices(run).count(), run.vertices);
            at = run.end;
            runs.push(run);
        }
        let shape: Vec<_> = runs.iter().map(|run| (run.model, run.vertices)).collect();
        assert_eq!(shape, [(2, 54), (5, 54), (5, 108)]);
        assert!(runs[1].alpha + 50 < runs[2].alpha, "the lifted car's");
        // On the ground, 4 cm up and the inner points 12.
        for (position, _) in look.vertices(runs[2]) {
            let lift = position[2];
            assert!((lift - 0.04).abs() < 1.0e-5 || (lift - 0.12).abs() < 1.0e-5);
        }
        look.begin_frame();
        assert_eq!(look.run(0), None);
        // The setting at 0 lays none.
        look.lay(0, 5, pose(0.0, 0.0), FOOTPRINT, 0.0, flat(0.0), &mut none);
        look.order_shadows();
        assert_eq!(look.run(0), None);
    }

    /// The alpha a run draws at is its cars' own to 2 of 255, and the
    /// darkest the original's 254 at most.
    #[test]
    fn a_runs_alpha_is_its_cars() {
        for alpha in 1..=254u8 {
            let drawn = alpha / ALPHA_STEP * ALPHA_STEP + ALPHA_STEP / 2;
            assert!(drawn.abs_diff(alpha) <= 2 && drawn <= 254, "{alpha}");
        }
    }

    /// A struck car asks the world under each point, and once it lies still
    /// not again, until it is moved.
    #[test]
    fn a_struck_car_lying_still_asks_the_ground_once() {
        let mut look = Look::default();
        let asked = std::cell::Cell::new(0);
        let mut lay = |look: &mut Look, x: f32| {
            look.begin_frame();
            look.lay(4, 1, pose(x, 0.0), FOOTPRINT, 1.0, None, &mut |_| {
                asked.set(asked.get() + 1);
                Some(0.0)
            });
            look.order_shadows();
            look.run(0).map(|run| run.vertices)
        };
        assert_eq!(lay(&mut look, 0.0), Some(54));
        assert_eq!(asked.get(), 17);
        assert_eq!(lay(&mut look, 0.004), Some(54));
        assert_eq!(asked.get(), 17);
        assert_eq!(lay(&mut look, 0.3), Some(54));
        assert_eq!(asked.get(), 34);
        assert_eq!(look.tally.asked, 2);
    }
}
