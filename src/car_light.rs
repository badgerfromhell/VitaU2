//! The car's own light (items 40 and 16): `IDI_CAR_FX`'s model, as
//! `SPEED2.EXE` builds and shades it. The executable was ruled
//! canon on 2026-09-24, so the constants below are used as read.
//!
//! **What lights the car.** `0x48ED60`, which the car renderer `0x6162E0`
//! calls once per car per frame, builds a nine-term spherical harmonic of the
//! light around the car: ten RGBA coefficients, the shader's
//! `HarmonicCoeff`. Into it go the three white key lights of the light set at
//! `0x7F3F00`, which are fixed to the camera, and up to ten street lamps that
//! reach the car (`0x48E3D0`, `0x4893A0`). No sun, no time of day and nothing
//! from the track.
//!
//! **How a light goes in** (`0x489AF0`, `0x4895E0`): as the irradiance of a
//! light from its direction, with the standard constants at
//! `0x78D91C..0x78D944` except that the `yz` term takes 0.429 where 0.858
//! belongs, so it carries half its weight; and a lobe of -0.05 of the light
//! from the opposite direction. The fourth channel is the light's luminance,
//! `0.29 R + 0.54 G + 0.17 B` (`0x78D9BC`, `0x78D9B4`, `0x78D9B8`), and it
//! alone is normalised, its ten coefficients to a length of 0.8 (`0x489ED0`
//! with `0x7F39C0`). The colour's own normalisation hangs off `0x82DAE4`,
//! which nothing writes.
//!
//! **How a vertex is lit** (`IDI_CAR_FX`'s `vs_1_1` and `ps_1_1`): with `N`
//! the stored normal and `V` the direction to the eye, both in the car's own
//! space, `d = max(N.V, 0.01)` and `R = 2dN - V`:
//!
//! - diffuse `E(N) * (DiffuseMin + DiffuseRange * d)`, at most 2 (the colour
//!   interpolator carries half of it and saturates);
//! - its alpha `DiffuseMin.a + DiffuseRange.a * d`, which is the glass's;
//! - specular `E(R) * clamp(E(R).w)^SpecularPower * (SpecularMin +
//!   SpecularRange * d^SpecularPower)`, at most 2;
//! - out, `texture * diffuse + texA * alpha * (specular + 4 * cube * env)`,
//!   the environment's `env = EnvmapMin + EnvmapRange * d^EnvmapPower` on the
//!   runs whose flags bind the map (`0x100`), the cube looked up along `R`.
//!
//! **The environment** (item 14, `car_envmap`): the original renders its
//! cube around the car, the sky, the scenery and the light glows, and looks
//! it up per pixel; in the front end the car reflects a front end pack's
//! cube. Two ways here. **Per pixel** ([`LitMesh::env_weights`],
//! [`LitMesh::env_vectors`]): each vertex's weight and its `R` handed to the
//! car's environment pass, which samples the cube along the interpolated `R`
//! as `IDI_CAR_FX`'s pixel shader does; on the opaque faces the light pass
//! draws. **Per vertex**, everywhere else and wherever that pass cannot run:
//! sampled here and folded into the specular that the specular pass adds at
//! `texA`, in free roam from the sky dome itself along `R` in the world
//! ([`Environment::Sky`], no flares, black below the horizon: ours), in a
//! shop's set from the showroom cube along `R` in the view, right, down and
//! forward, as the original looks it up ([`Environment::Cube`]).

use crate::car_materials::CarShader;

/// One key light of the set at `0x7F3F00`: `+0x20` a flag (1, relative to
/// the camera), `+0x24` and `+0x28` two angles in degrees, `+0x2C` an RGB of
/// 1.0 and `+0x38` the intensity. The front end's sets carry three each in
/// the same layout (`shop_set::set_lights`), coloured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct KeyLight {
    pub azimuth: f32,
    pub elevation: f32,
    pub intensity: f32,
    pub rgb: [f32; 3],
    /// The flag: in the camera's frame; clear, in the world's (inferred:
    /// only two of the front end's lights have it clear).
    pub camera: bool,
}

/// The three, as the executable holds them.
pub const KEY_LIGHTS: [KeyLight; 3] = [
    KeyLight {
        azimuth: 200.0,
        elevation: 90.0,
        intensity: 0.5,
        rgb: [1.0; 3],
        camera: true,
    },
    KeyLight {
        azimuth: 42.0,
        elevation: 33.0,
        intensity: 0.35,
        rgb: [1.0; 3],
        camera: true,
    },
    KeyLight {
        azimuth: 219.0,
        elevation: 10.0,
        intensity: 0.1,
        rgb: [1.0; 3],
        camera: true,
    },
];

/// `0x78D77C`: a lamp's colour scale.
pub const LAMP_SCALE: f32 = 0.75;
/// `0x78D948`: the lobe each light puts in from the opposite direction.
pub const OPPOSITE_LOBE: f32 = -0.05;
/// `0x78D9BC`, `0x78D9B4`, `0x78D9B8`: the luminance weights.
pub const LUMINANCE: [f32; 3] = [0.29, 0.54, 0.17];
/// `0x7F39C0`: what the luminance coefficients are normalised to.
pub const LUMINANCE_LENGTH: f32 = 0.8;
/// `0x48E3D0` stops gathering at ten lamps.
pub const MAX_LAMPS: usize = 10;
/// The `max(N.V, 0.01)` floor, `c24.x`.
const FACING_FLOOR: f32 = 0.01;

/// The irradiance constants at `0x78D91C..0x78D944`, as `0x4895E0`
/// multiplies them.
const Y0: f32 = 0.282_095;
const PI_Y0: f32 = 0.886_227;
const Y1: f32 = 0.488_603;
const TWO_PI_THIRDS_Y1: f32 = 1.023_328;
const Y2_XY: f32 = 1.092_548;
const QUARTER_PI_Y2_XY: f32 = 0.858_086;
const Y2_Z: f32 = 0.315_392;
const QUARTER_PI_Y2_Z: f32 = 0.247_708;
const THREE_QUARTER_PI_Y2_Z: f32 = 0.743_125;
const Y2_XX: f32 = 0.546_274;
const QUARTER_PI_Y2_XX: f32 = 0.429_043;

fn dot(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn normalised(v: [f32; 3]) -> Option<[f32; 3]> {
    let length = dot(v, v).sqrt();
    (length > 1e-6 && length.is_finite()).then(|| [v[0] / length, v[1] / length, v[2] / length])
}

/// A key light's direction in the camera's frame, `(forward, left, up)`:
/// `0x48A310` with the angles `azimuth + 180` and `90 - elevation`. The
/// original's view space is right, down, forward (`0x5BA9A0`), and
/// `0x48ED60` hands the light to it as `(-y, -z, x)`, which is this.
pub fn key_light_direction(light: &KeyLight) -> [f32; 3] {
    let around = (light.azimuth + 180.0).to_radians();
    let from_up = (90.0 - light.elevation).to_radians();
    [
        from_up.sin() * around.cos(),
        from_up.sin() * around.sin(),
        from_up.cos(),
    ]
}

/// An orthonormal frame in world axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Frame {
    pub forward: [f32; 3],
    pub left: [f32; 3],
    pub up: [f32; 3],
}

impl Frame {
    /// A world vector in this frame's own axes.
    pub fn to_local(&self, v: [f32; 3]) -> [f32; 3] {
        [dot(v, self.forward), dot(v, self.left), dot(v, self.up)]
    }

    /// A vector in this frame's own axes, in world axes.
    pub fn to_world(&self, v: [f32; 3]) -> [f32; 3] {
        [
            self.forward[0] * v[0] + self.left[0] * v[1] + self.up[0] * v[2],
            self.forward[1] * v[0] + self.left[1] * v[1] + self.up[1] * v[2],
            self.forward[2] * v[0] + self.left[2] * v[1] + self.up[2] * v[2],
        ]
    }
}

/// A street lamp, a `0x135003` record: position `+0x10`, colour bytes
/// `+0xC` (byte 0 goes to red), outer radius `+0x1C`, inner `+0x30`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lamp {
    pub position: [f32; 3],
    pub colour: [u8; 3],
    pub inner: f32,
    pub outer: f32,
}

impl Lamp {
    /// `0x4893A0`'s weight: none at or past the outer radius, whole inside
    /// the inner one, and linear in the **squared** distance between.
    pub fn weight(&self, point: [f32; 3]) -> f32 {
        let offset = [
            point[0] - self.position[0],
            point[1] - self.position[1],
            point[2] - self.position[2],
        ];
        let squared = dot(offset, offset);
        let outer = self.outer * self.outer;
        if !(squared < outer) {
            return 0.0;
        }
        let inner = self.inner * self.inner;
        if squared <= inner {
            1.0
        } else {
            1.0 - (squared - inner) / (outer - inner)
        }
    }
}

/// The ten RGBA coefficients: `E(n) = c0 + c1 x^2 + c2 y^2 + c3 z^2 + c4 xy
/// + c5 xz + c6 yz + c7 x + c8 y + c9 z`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Harmonic {
    pub c: [[f32; 4]; 10],
}

impl Harmonic {
    /// `0x4895E0` at a scale of 1: a light of `colour` from `d`.
    pub fn project(&mut self, colour: [f32; 4], d: [f32; 3]) {
        let [x, y, z] = d;
        let zonal = 3.0 * z * z - 1.0;
        let squares = x * x - y * y;
        for (channel, f) in colour.into_iter().enumerate() {
            let c = &mut self.c;
            c[0][channel] += Y0 * f * PI_Y0 - f * Y2_Z * zonal * QUARTER_PI_Y2_Z;
            let square_term = f * Y2_XX * squares * QUARTER_PI_Y2_XX;
            c[1][channel] += square_term;
            c[2][channel] -= square_term;
            c[3][channel] += f * Y2_Z * zonal * THREE_QUARTER_PI_Y2_Z;
            c[4][channel] += y * x * f * Y2_XY * QUARTER_PI_Y2_XY;
            c[5][channel] += x * f * Y2_XY * z * QUARTER_PI_Y2_XY;
            // 0.429 where the standard projection has 0.858.
            c[6][channel] += f * Y2_XY * y * z * QUARTER_PI_Y2_XX;
            c[7][channel] += f * Y1 * x * TWO_PI_THIRDS_Y1;
            c[8][channel] += y * f * Y1 * TWO_PI_THIRDS_Y1;
            c[9][channel] += z * f * Y1 * TWO_PI_THIRDS_Y1;
        }
    }

    /// `0x489AF0`: the light, and -0.05 of it from the other side.
    pub fn add_light(&mut self, direction: [f32; 3], colour: [f32; 4]) {
        self.project(colour, direction);
        self.project(
            colour.map(|value| value * OPPOSITE_LOBE),
            [-direction[0], -direction[1], -direction[2]],
        );
    }

    /// `0x489ED0` as called: the luminance coefficients scaled to a length
    /// of [`LUMINANCE_LENGTH`], and the colour left alone.
    pub fn normalise_luminance(&mut self) {
        let length = self
            .c
            .iter()
            .map(|term| term[3] * term[3])
            .sum::<f32>()
            .sqrt();
        if length > 0.0 {
            let scale = LUMINANCE_LENGTH / length;
            for term in &mut self.c {
                term[3] *= scale;
            }
        }
    }

    /// The light arriving at a surface facing `n`, in the harmonic's space.
    pub fn eval(&self, n: [f32; 3]) -> [f32; 4] {
        let [x, y, z] = n;
        let weights = [1.0, x * x, y * y, z * z, x * y, x * z, y * z, x, y, z];
        let mut out = [0.0f32; 4];
        for (term, weight) in self.c.iter().zip(weights) {
            for channel in 0..4 {
                out[channel] += term[channel] * weight;
            }
        }
        out
    }

    /// [`Self::eval`] averaged over a turn about the car's `y` axis, on the
    /// side of the car the light comes from: what a rolling wheel, drawn from
    /// one set of vertex colours on both sides of the car, shows on the side
    /// that is lit. Every term odd in `x` or `z` averages away over the turn
    /// and `x^2` and `z^2` share; the term in `y` is taken on its lit side,
    /// `|c8 y|`, which for the camera's key lights is the side the camera
    /// sees (ours: the original lights each wheel with its own normals).
    /// Averaging both sides as well, until 2026-10-03, threw that term away
    /// and drew the seen side of a wheel at under half its light: a painted
    /// rim at 0.20 of the Graphics shop's light where the original's face
    /// takes 0.43, "way too dark, almost doesnt look painted at all".
    pub fn eval_about_axle(&self, n: [f32; 3]) -> [f32; 4] {
        let [x, y, z] = n;
        let around = (x * x + z * z) * 0.5;
        let mut out = [0.0f32; 4];
        for channel in 0..4 {
            out[channel] = self.c[0][channel]
                + (self.c[1][channel] + self.c[3][channel]) * around
                + self.c[2][channel] * y * y
                + (self.c[8][channel] * y).abs();
        }
        out
    }
}

fn luminance(rgb: [f32; 3]) -> f32 {
    rgb[0] * LUMINANCE[0] + rgb[1] * LUMINANCE[1] + rgb[2] * LUMINANCE[2]
}

/// Multipliers on the model, each on one term: the key lights'
/// intensities, the lamps' colours and the specular. 1.0 is the original's,
/// [`Scales::ORIGINAL`], which the runtime draws at (the Car look page's
/// three rows baked, DEV_REVIEW 2026-12-09); the tests take others.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Scales {
    pub key: f32,
    pub lamps: f32,
    pub specular: f32,
}

impl Scales {
    pub const ORIGINAL: Scales = Scales {
        key: 1.0,
        lamps: 1.0,
        specular: 1.0,
    };
}

impl Default for Scales {
    fn default() -> Self {
        Self::ORIGINAL
    }
}

/// `0x48ED60` for one car: the key lights from the camera's frame, the
/// lamps that reach `car_position`, both turned into the car's own frame.
/// The original keeps the first ten lamps its grid cell lists; this keeps
/// the ten nearest.
pub fn car_harmonic(
    camera: &Frame,
    car: &Frame,
    car_position: [f32; 3],
    lamps: &[Lamp],
) -> Harmonic {
    car_harmonic_scaled(camera, car, car_position, lamps, &Scales::ORIGINAL)
}

/// [`car_harmonic`] with the menu's key and lamp multipliers.
pub fn car_harmonic_scaled(
    camera: &Frame,
    car: &Frame,
    car_position: [f32; 3],
    lamps: &[Lamp],
    scales: &Scales,
) -> Harmonic {
    car_harmonic_keys(&KEY_LIGHTS, camera, car, car_position, lamps, scales)
}

/// [`car_harmonic_scaled`] under other key lights: a front-end set's own.
pub fn car_harmonic_keys(
    keys: &[KeyLight],
    camera: &Frame,
    car: &Frame,
    car_position: [f32; 3],
    lamps: &[Lamp],
    scales: &Scales,
) -> Harmonic {
    let mut harmonic = Harmonic::default();
    for light in keys {
        let local = key_light_direction(light);
        let world = if light.camera {
            camera.to_world(local)
        } else {
            local
        };
        let Some(direction) = normalised(car.to_local(world)) else {
            continue;
        };
        let rgb = light
            .rgb
            .map(|channel| channel * light.intensity * scales.key);
        harmonic.add_light(direction, [rgb[0], rgb[1], rgb[2], luminance(rgb)]);
    }
    // The nearest ten that reach it, nearest first and equals in the list's
    // order, on the stack: this runs in the frame loop (traffic, the racers'
    // one colour).
    let mut reaching = [(0.0f32, 0.0f32, 0usize); MAX_LAMPS];
    let mut count = 0;
    for (index, lamp) in lamps.iter().enumerate() {
        let weight = lamp.weight(car_position);
        if !(weight > 0.0) {
            continue;
        }
        let offset = lamp_offset(lamp, car_position);
        let squared = dot(offset, offset);
        let mut at = count;
        while at > 0 && squared < reaching[at - 1].0 {
            at -= 1;
        }
        if at == MAX_LAMPS {
            continue;
        }
        count = (count + 1).min(MAX_LAMPS);
        reaching.copy_within(at..count - 1, at + 1);
        reaching[at] = (squared, weight, index);
    }
    for &(_, weight, index) in &reaching[..count] {
        let lamp = &lamps[index];
        let Some(direction) = normalised(car.to_local(lamp_offset(lamp, car_position))) else {
            continue;
        };
        let rgb = lamp
            .colour
            .map(|byte| f32::from(byte) * LAMP_SCALE * weight * scales.lamps / 255.0);
        harmonic.add_light(direction, [rgb[0], rgb[1], rgb[2], luminance(rgb)]);
    }
    harmonic.normalise_luminance();
    harmonic
}

/// From the car to a lamp.
fn lamp_offset(lamp: &Lamp, car_position: [f32; 3]) -> [f32; 3] {
    std::array::from_fn(|axis| lamp.position[axis] - car_position[axis])
}

/// How one vertex is lit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum LightMode {
    /// The shader's diffuse and specular, from the vertex's own normal.
    Full,
    /// A wheel's: from [`Harmonic::eval_about_axle`], seen along the axle
    /// and reflecting along its own normal, so the shading neither turns
    /// with the roll nor differs between the sides, each lit as the lit
    /// side is.
    Axle,
}

/// Where a standing wheel's mesh is in its car's space: lit there by its
/// own normals, as the original lights every wheel, for the front end's
/// cars, whose wheels stand still. On the road a wheel keeps
/// [`LightMode::Axle`] (ours: one set of colours for its whole turn).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    /// The mesh's x, y and z in the car's space, square to each other, with
    /// its scale.
    axes: [[f32; 3]; 3],
    /// The same, of unit length.
    units: [[f32; 3]; 3],
    pub origin: [f32; 3],
}

impl Stand {
    /// The part at `part` on the car at `car`, both model matrices, the
    /// car's a turn and a place alone. `None` for a part with no size.
    pub fn of(car: &[f32; 16], part: &[f32; 16]) -> Option<Self> {
        let into = |v: [f32; 3]| -> [f32; 3] {
            std::array::from_fn(|k| dot(v, [car[4 * k], car[4 * k + 1], car[4 * k + 2]]))
        };
        let axes: [[f32; 3]; 3] =
            std::array::from_fn(|k| into([part[4 * k], part[4 * k + 1], part[4 * k + 2]]));
        let mut units = [[0.0; 3]; 3];
        for (unit, axis) in units.iter_mut().zip(axes) {
            *unit = normalised(axis)?;
        }
        Some(Self {
            axes,
            units,
            origin: into(std::array::from_fn(|k| part[12 + k] - car[12 + k])),
        })
    }

    fn place(&self, point: [f32; 3]) -> [f32; 3] {
        std::array::from_fn(|k| {
            self.origin[k]
                + (0..3)
                    .map(|axis| point[axis] * self.axes[axis][k])
                    .sum::<f32>()
        })
    }

    /// A normal of the mesh in the car's space: across the scale, so by the
    /// axes over their length squared.
    fn normal(&self, normal: [f32; 3]) -> [f32; 3] {
        let scaled: [f32; 3] =
            std::array::from_fn(|axis| normal[axis] / dot(self.axes[axis], self.units[axis]));
        let turned = std::array::from_fn(|k| {
            (0..3)
                .map(|axis| scaled[axis] * self.units[axis][k])
                .sum::<f32>()
        });
        normalised(turned).unwrap_or(normal)
    }

    /// A direction of the car's space along the mesh's unit axes, which the
    /// environment pass turns back (`car_envmap::turn`).
    fn along(&self, direction: [f32; 3]) -> [f32; 3] {
        self.units.map(|unit| dot(direction, unit))
    }
}

/// What a surface is made of, for the light: the material's shader, the
/// colour its texture stands in for, and whether it is glass.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Surface {
    pub shader: CarShader,
    /// 0 to 1: the texture's colour, or the colour the runtime draws an
    /// untextured surface in.
    pub base: [f32; 3],
    /// The texture's alpha, `texA`. The global `WINDOW` texture's 253 of
    /// 255 on the glass, 1 elsewhere.
    pub texture_alpha: f32,
    /// Drawn blended, so its alpha is written; everything else is opaque.
    pub translucent: bool,
    /// `texA` is the texture's own, texel by texel: the skin, whose alpha is
    /// the paint's and each vinyl's gloss (VINYLS.md 3.7), drawn opaque with
    /// that alpha left in the frame for the specular pass to weigh by. Its
    /// split specular ([`LitMesh::speculars`]) leaves `texture_alpha` out;
    /// the one colour ([`LitMesh::colours`]) keeps it as the mean.
    pub alpha_per_texel: bool,
    /// The run binds the environment map (its flag `0x100`): it takes the
    /// environment term (item 14).
    pub envmap: bool,
}

/// An image the environment is sampled from, RGB 0 to 1.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: usize,
    pub height: usize,
    pub rgb: Vec<[f32; 3]>,
}

impl Image {
    /// From RGBA8 rows.
    pub fn from_rgba(width: usize, height: usize, rgba: &[u8]) -> Option<Self> {
        if width == 0 || height == 0 || rgba.len() < width * height * 4 {
            return None;
        }
        Some(Self {
            width,
            height,
            rgb: rgba
                .chunks_exact(4)
                .take(width * height)
                .map(|texel| {
                    [
                        f32::from(texel[0]) / 255.0,
                        f32::from(texel[1]) / 255.0,
                        f32::from(texel[2]) / 255.0,
                    ]
                })
                .collect(),
        })
    }

    /// Half the size each way, each texel the mean of the four under it.
    pub fn halved(&self) -> Self {
        let (width, height) = ((self.width / 2).max(1), (self.height / 2).max(1));
        let at = |x: usize, y: usize| {
            self.rgb[y.min(self.height - 1) * self.width + x.min(self.width - 1)]
        };
        let rgb = (0..width * height)
            .map(|index| {
                let (x, y) = (2 * (index % width), 2 * (index / width));
                let quad = [at(x, y), at(x + 1, y), at(x, y + 1), at(x + 1, y + 1)];
                std::array::from_fn(|channel| {
                    quad.iter().map(|texel| texel[channel]).sum::<f32>() * 0.25
                })
            })
            .collect();
        Self { width, height, rgb }
    }

    /// Halved until neither side is over `side`: a reflection taken per
    /// vertex has no use for more.
    pub fn at_most(self, side: usize) -> Self {
        let mut image = self;
        while (image.width > side || image.height > side) && image.width > 1 && image.height > 1 {
            image = image.halved();
        }
        image
    }

    /// Bilinear at `(u, v)`, texel centres at halves; `u` wraps or clamps,
    /// `v` clamps.
    pub fn sample(&self, u: f32, v: f32, wrap_u: bool) -> [f32; 3] {
        let x = u * self.width as f32 - 0.5;
        let y = (v * self.height as f32 - 0.5).clamp(0.0, (self.height - 1) as f32);
        let (x0, y0) = (x.floor(), y.floor());
        let (fx, fy) = (x - x0, y - y0);
        let column = |at: f32| -> usize {
            let at = at as i64;
            if wrap_u {
                at.rem_euclid(self.width as i64) as usize
            } else {
                at.clamp(0, self.width as i64 - 1) as usize
            }
        };
        let (c0, c1) = (column(x0), column(x0 + 1.0));
        let (r0, r1) = (y0 as usize, (y0 as usize + 1).min(self.height - 1));
        let texel = |c: usize, r: usize| self.rgb[r * self.width + c];
        let (a, b, c, d) = (texel(c0, r0), texel(c1, r0), texel(c0, r1), texel(c1, r1));
        std::array::from_fn(|channel| {
            let top = a[channel] + (b[channel] - a[channel]) * fx;
            let bottom = c[channel] + (d[channel] - c[channel]) * fx;
            top + (bottom - top) * fy
        })
    }
}

/// What the car's environment term reflects (item 14).
#[derive(Clone, Debug, PartialEq)]
pub enum Environment {
    /// The sky dome as the runtime draws it: `SKY_NIGHT_A` round the horizon
    /// and `SKY_NIGHT_A_CAP` over the top (`sky::dome_uv`); nothing below
    /// the horizon.
    Sky { band: Image, cap: Image },
    /// A cube's faces, +X, -X, +Y, -Y, +Z and -Z, looked up by the major
    /// axis as Direct3D takes a cube map (`FRONTEND/ENVMAPS`'s `XPOS` to
    /// `ZNEG`).
    Cube { faces: Box<[Image; 6]> },
}

impl Environment {
    /// Toward `direction` (need not be unit length).
    pub fn sample(&self, direction: [f32; 3]) -> [f32; 3] {
        match self {
            Environment::Sky { band, cap } => match crate::sky::dome_uv(direction) {
                Some((false, uv)) => band.sample(uv[0], uv[1], true),
                Some((true, uv)) => cap.sample(uv[0], uv[1], false),
                None => [0.0; 3],
            },
            Environment::Cube { faces } => {
                let [x, y, z] = direction;
                let (ax, ay, az) = (x.abs(), y.abs(), z.abs());
                // The face by the major axis, then s and t across it over
                // that axis, as Direct3D and OpenGL both lay a cube out.
                let (face, s, t, major) = if ax >= ay && ax >= az {
                    if x >= 0.0 {
                        (0, -z, -y, ax)
                    } else {
                        (1, z, -y, ax)
                    }
                } else if ay >= az {
                    if y >= 0.0 {
                        (2, x, z, ay)
                    } else {
                        (3, x, -z, ay)
                    }
                } else if z >= 0.0 {
                    (4, x, -y, az)
                } else {
                    (5, -x, -y, az)
                };
                if major <= 1e-9 {
                    return [0.0; 3];
                }
                faces[face].sample(0.5 * (s / major + 1.0), 0.5 * (t / major + 1.0), false)
            }
        }
    }
}

/// The faces' names in a front-end cube's pack, in [`Environment::Cube`]'s
/// order.
pub const CUBE_FACES: [&str; 6] = ["XPOS", "XNEG", "YPOS", "YNEG", "ZPOS", "ZNEG"];

/// A front end's cube out of its pack (`FRONTEND/ENVMAPS/Showroom.bin`): six
/// 256 by 256 faces in D3DFMT_A8R8G8B8, each by its name's `bStringHash`,
/// kept at no more than `side` a side.
pub fn cube_from_pack(pack: &[u8], side: usize) -> Option<Environment> {
    let tpk = crate::world_tpk::parse_world_tpk(pack).ok()?;
    let mut faces = Vec::with_capacity(6);
    for name in CUBE_FACES {
        let entry = tpk.entry(crate::sky::bstring_hash(name))?;
        let (width, height) = (usize::from(entry.width), usize::from(entry.height));
        let start = entry.pixel_payload_offset + entry.image_placement as usize;
        let texels = pack.get(start..start + width * height * 4)?;
        // B, G, R, A in memory.
        let rgba: Vec<u8> = texels
            .chunks_exact(4)
            .flat_map(|texel| [texel[2], texel[1], texel[0], 255])
            .collect();
        faces.push(Image::from_rgba(width, height, &rgba)?.at_most(side));
    }
    let faces: [Image; 6] = faces.try_into().ok()?;
    Some(Environment::Cube {
        faces: Box::new(faces),
    })
}

impl Environment {
    /// Each image halved to at most `side`, as [`cube_from_pack`] keeps a
    /// cube's faces small: a cube read at a larger side and then this is the
    /// cube read at `side`, for one read and decode where the boot wants two
    /// sizes.
    pub fn at_most(&self, side: usize) -> Self {
        match self {
            Self::Sky { band, cap } => Self::Sky {
                band: band.clone().at_most(side),
                cap: cap.clone().at_most(side),
            },
            Self::Cube { faces } => Self::Cube {
                faces: Box::new((**faces).clone().map(|face| face.at_most(side))),
            },
        }
    }
}

/// The environment for one pass: what it holds, and the turn from the car's
/// own space into its space (the world for the sky, the view for the cube).
#[derive(Clone, Copy, Debug)]
pub struct EnvLookup<'a> {
    pub environment: &'a Environment,
    /// Rows: `out = local[0] * turn[0] + local[1] * turn[1] + local[2] *
    /// turn[2]`, as [`Frame::to_world`] turns a vector.
    pub turn: [[f32; 3]; 3],
    /// The menu's multiplier on the term ("Car reflection strength"; 1 is
    /// the original's).
    pub strength: f32,
}

impl EnvLookup<'_> {
    fn sample(&self, local: [f32; 3]) -> [f32; 3] {
        let turned = std::array::from_fn(|axis| {
            local[0] * self.turn[0][axis]
                + local[1] * self.turn[1][axis]
                + local[2] * self.turn[2][axis]
        });
        self.environment.sample(turned)
    }
}

/// What a per-pixel weight is stored over: the weight `alpha x (EnvmapMin +
/// EnvmapRange x d^EnvmapPower)` runs to 2 with the halved coefficients
/// doubled back, and an RGBA8 holds 0 to 1. The environment pass's program
/// multiplies by this and by the shader's 4.
pub const ENV_WEIGHT_SCALE: f32 = 2.0;

/// A direction as the environment pass's stream takes it: unit length, each
/// component a signed byte over 127 (`SCE_GXM_ATTRIBUTE_FORMAT_S8N`), x in
/// the low byte; a zero vector is +Z.
pub fn pack_vector(v: [f32; 3]) -> u32 {
    let unit = normalised(v).unwrap_or([0.0, 0.0, 1.0]);
    let byte = |value: f32| {
        let scaled = value.clamp(-1.0, 1.0) * 127.0;
        // Rounded by the half: `round` is a library call on the Vita.
        let rounded = if scaled >= 0.0 {
            scaled + 0.5
        } else {
            scaled - 0.5
        } as i32;
        u32::from(rounded.clamp(-127, 127) as i8 as u8)
    };
    byte(unit[0]) | (byte(unit[1]) << 8) | (byte(unit[2]) << 16)
}

/// [`pack_vector`] read back.
pub fn unpack_vector(packed: u32) -> [f32; 3] {
    std::array::from_fn(|axis| f32::from((packed >> (8 * axis)) as u8 as i8) / 127.0)
}

impl CarShader {
    fn has_specular(&self) -> bool {
        self.specular_min
            .iter()
            .chain(self.specular_range.iter())
            .any(|value| *value != 0.0)
    }
}

/// `x^p` for `x` in 0..1, to about four decimals: `2^(p log2 x)` from the
/// float's own exponent, the mantissa's log by the `atanh` series and the
/// fraction's power by a quintic. The Vita's `powf` is a library call of a
/// few hundred cycles, and this runs twice a vertex.
fn pow_unit(x: f32, p: f32) -> f32 {
    if x <= 0.0 {
        return if p <= 0.0 { 1.0 } else { 0.0 };
    }
    if p == 0.0 {
        return 1.0;
    }
    let bits = x.to_bits();
    let mut exponent = ((bits >> 23) & 0xFF) as i32 - 127;
    let mut mantissa = f32::from_bits((bits & 0x007F_FFFF) | 0x3F80_0000);
    // Centred on 1, so the series below has little to do.
    if mantissa > std::f32::consts::SQRT_2 {
        mantissa *= 0.5;
        exponent += 1;
    }
    // log2 m = (2 / ln 2) atanh t, t = (m - 1) / (m + 1), |t| < 0.172.
    let t = (mantissa - 1.0) / (mantissa + 1.0);
    let t2 = t * t;
    let log2 = exponent as f32 + t * (2.885_390 + t2 * (0.961_797 + t2 * 0.577_078));
    let y = (p * log2).max(-126.0);
    let whole = y.floor();
    let f = y - whole;
    // 2^f on [0, 1).
    let power =
        1.0 + f * (0.693_147 + f * (0.240_227 + f * (0.055_504 + f * (0.009_618 + f * 0.001_333))));
    f32::from_bits(((whole as i32 + 127) as u32) << 23) * power
}

/// The colour and alpha of one vertex, 0 to 1.
pub fn shade(
    harmonic: &Harmonic,
    surface: &Surface,
    normal: [f32; 3],
    to_eye: [f32; 3],
    mode: LightMode,
) -> ([f32; 3], f32) {
    shade_scaled(harmonic, surface, normal, to_eye, mode, 1.0)
}

/// [`shade`] with the menu's multiplier on the specular term.
pub fn shade_scaled(
    harmonic: &Harmonic,
    surface: &Surface,
    normal: [f32; 3],
    to_eye: [f32; 3],
    mode: LightMode,
    specular_scale: f32,
) -> ([f32; 3], f32) {
    let (diffuse, specular, alpha) =
        shade_split(harmonic, surface, normal, to_eye, mode, specular_scale);
    let rgb = std::array::from_fn(|channel| (diffuse[channel] + specular[channel]).clamp(0.0, 1.0));
    (rgb, alpha)
}

/// The shader's two terms apart: the base times the diffuse (0 to 2) and
/// `texA x alpha x specular` (0 to 2), and the alpha. A textured face is
/// drawn `texture x diffuse`, then the specular added over it, as
/// `IDI_CAR_FX` sums them; [`shade_scaled`] is their sum for a face drawn in
/// one colour.
pub fn shade_split(
    harmonic: &Harmonic,
    surface: &Surface,
    normal: [f32; 3],
    to_eye: [f32; 3],
    mode: LightMode,
    specular_scale: f32,
) -> ([f32; 3], [f32; 3], f32) {
    shade_reflecting(
        harmonic,
        surface,
        normal,
        to_eye,
        mode,
        specular_scale,
        None,
    )
}

/// [`shade_split`] with the reflection of `environment` in its second term,
/// on a surface that binds the map.
pub fn shade_reflecting(
    harmonic: &Harmonic,
    surface: &Surface,
    normal: [f32; 3],
    to_eye: [f32; 3],
    mode: LightMode,
    specular_scale: f32,
    environment: Option<&EnvLookup>,
) -> ([f32; 3], [f32; 3], f32) {
    let terms = shade_terms(
        harmonic,
        surface,
        normal,
        to_eye,
        mode,
        specular_scale,
        environment,
        false,
    );
    (terms.diffuse, terms.added, terms.alpha)
}

/// One vertex's terms ([`shade_terms`]).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Terms {
    /// The base times the diffuse, 0 to 2.
    diffuse: [f32; 3],
    /// `texA x alpha x (specular + environment)`, 0 to 2.
    added: [f32; 3],
    /// The same without `texA`, for a face whose texture weighs it texel by
    /// texel ([`Surface::alpha_per_texel`]).
    unmasked: [f32; 3],
    alpha: f32,
    /// For the per-pixel pass: the weight the cube's texel is taken at,
    /// `alpha x (EnvmapMin + EnvmapRange x d^EnvmapPower)` with `texA` in it
    /// unless the texture weighs it texel by texel, and `R` in the mesh's
    /// own space. `None` where the term is taken here, or not at all.
    pixel: Option<([f32; 3], [f32; 3])>,
}

/// [`shade_split`]'s terms, and the specular once more without `texA`, for
/// a face whose texture weighs it texel by texel ([`Surface::alpha_per_texel`]).
/// With `per_pixel`, an opaque run bound to the map leaves its environment
/// to the per-pixel pass ([`Terms::pixel`]) rather than sampling `environment`.
#[allow(clippy::too_many_arguments)]
fn shade_terms(
    harmonic: &Harmonic,
    surface: &Surface,
    normal: [f32; 3],
    to_eye: [f32; 3],
    mode: LightMode,
    specular_scale: f32,
    environment: Option<&EnvLookup>,
    per_pixel: bool,
) -> Terms {
    let shader = &surface.shader;
    // A wheel's colours are shared by all four wheels and every angle of
    // roll, so its facing is taken as seen along the axle.
    let facing = match mode {
        LightMode::Full => dot(normal, to_eye),
        LightMode::Axle => normal[1].abs(),
    }
    .max(FACING_FLOOR);
    let diffuse_light = match mode {
        LightMode::Full => harmonic.eval(normal),
        LightMode::Axle => harmonic.eval_about_axle(normal),
    };
    let mut diffuse = [0.0f32; 3];
    for channel in 0..3 {
        diffuse[channel] = (diffuse_light[channel]
            * (shader.diffuse_min[channel] + shader.diffuse_range[channel] * facing))
            .clamp(0.0, 2.0);
    }
    let alpha = (shader.diffuse_min[3] + shader.diffuse_range[3] * facing).clamp(0.0, 2.0);
    let mut specular = [0.0f32; 3];
    if shader.has_specular() {
        let arriving = match mode {
            LightMode::Full => harmonic.eval([
                2.0 * facing * normal[0] - to_eye[0],
                2.0 * facing * normal[1] - to_eye[1],
                2.0 * facing * normal[2] - to_eye[2],
            ]),
            // A wheel has no one eye, so its reflection is taken along its
            // normal, as a face seen square on reflects, and from the
            // axle's average, so it does not turn with the roll either.
            LightMode::Axle => diffuse_light,
        };
        let power = shader.specular_power;
        let mask = pow_unit(arriving[3].clamp(0.0, 1.0), power);
        let ramp = pow_unit(facing, power);
        for channel in 0..3 {
            specular[channel] = (arriving[channel]
                * mask
                * (shader.specular_min[channel] + shader.specular_range[channel] * ramp))
                .clamp(0.0, 2.0);
        }
    }
    // The environment's term, `4 x cube x (EnvmapMin + EnvmapRange x
    // d^EnvmapPower)` along `R`, beside the specular in `texA x alpha x
    // (...)` (item 14). A wheel's `R` is its normal, as its specular's is.
    let mut reflected = [0.0f32; 3];
    let mut pixel_term = None;
    if surface.envmap && (environment.is_some() || per_pixel) {
        let r = match mode {
            LightMode::Full => [
                2.0 * facing * normal[0] - to_eye[0],
                2.0 * facing * normal[1] - to_eye[1],
                2.0 * facing * normal[2] - to_eye[2],
            ],
            LightMode::Axle => normal,
        };
        let ramp = pow_unit(facing, shader.envmap_power);
        let weight: [f32; 3] = std::array::from_fn(|channel| {
            (shader.envmap_min[channel] + shader.envmap_range[channel] * ramp).max(0.0)
        });
        if per_pixel && !surface.translucent {
            pixel_term = Some((weight, r));
        } else if let Some(lookup) = environment {
            let seen = lookup.sample(r);
            for channel in 0..3 {
                reflected[channel] = 4.0 * seen[channel] * weight[channel] * lookup.strength;
            }
        }
    }
    let lit = surface.texture_alpha * alpha;
    // The per-pixel weight carries what the specular pass would: `texA x
    // alpha`, or `alpha` alone where the frame's alpha is the texel's.
    let pixel = pixel_term.map(|(weight, r)| {
        let share = if surface.alpha_per_texel { alpha } else { lit };
        (weight.map(|channel| (share * channel).clamp(0.0, 2.0)), r)
    });
    let base_diffuse: [f32; 3] =
        std::array::from_fn(|channel| (surface.base[channel] * diffuse[channel]).clamp(0.0, 2.0));
    let added: [f32; 3] = std::array::from_fn(|channel| {
        (lit * (specular[channel] * specular_scale + reflected[channel])).clamp(0.0, 2.0)
    });
    let unmasked: [f32; 3] = std::array::from_fn(|channel| {
        (alpha * (specular[channel] * specular_scale + reflected[channel])).clamp(0.0, 2.0)
    });
    let alpha = if surface.translucent {
        lit.clamp(0.0, 1.0)
    } else {
        1.0
    };
    Terms {
        diffuse: base_diffuse,
        added,
        unmasked,
        alpha,
        pixel,
    }
}

/// One vertex of a lit mesh, once however many triangles share it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LitVertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    pub surface: u16,
    pub mode: LightMode,
}

/// A car part's vertices, each lit once a frame, and the vertex buffer's
/// slots that take each one's colour.
#[derive(Clone, Debug, Default)]
pub struct LitMesh {
    pub vertices: Vec<LitVertex>,
    /// For each slot of the vertex buffer, its vertex.
    pub slots: Vec<u32>,
    /// Each vertex's last colour, RGBA8 in the draw's packing.
    pub colours: Vec<u32>,
    /// Each vertex's last two terms apart ([`shade_split`]), for a textured
    /// face lit by the light pass and then its specular added: the diffuse
    /// halved (the pass draws `2 x light x texture`) and the specular.
    pub diffuses: Vec<u32>,
    pub speculars: Vec<u32>,
    /// Each vertex's per-pixel environment ([`Terms`]'s, item 14): its
    /// weight over [`ENV_WEIGHT_SCALE`] as RGBA8, 0 where the term is not
    /// left to the pass, and its `R` ([`pack_vector`]).
    pub env_weights: Vec<u32>,
    pub env_vectors: Vec<u32>,
}

/// The packing the draw calls take, `region_cook::rgba8`'s.
pub fn rgba8(rgb: [f32; 3], alpha: f32) -> u32 {
    // Rounded by the half added before truncation: `round` is a library
    // call on the Vita.
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (byte(alpha) << 24) | (byte(rgb[2]) << 16) | (byte(rgb[1]) << 8) | byte(rgb[0])
}

impl LitMesh {
    /// Collects the slots' vertices, sharing one wherever position, normal,
    /// surface and mode all agree.
    pub fn build(slots: impl IntoIterator<Item = LitVertex>) -> Self {
        let mut index = std::collections::HashMap::<[u32; 8], u32>::new();
        let mut mesh = LitMesh::default();
        for vertex in slots {
            let key = [
                vertex.position[0].to_bits(),
                vertex.position[1].to_bits(),
                vertex.position[2].to_bits(),
                vertex.normal[0].to_bits(),
                vertex.normal[1].to_bits(),
                vertex.normal[2].to_bits(),
                u32::from(vertex.surface),
                vertex.mode as u32,
            ];
            let next = mesh.vertices.len() as u32;
            let at = *index.entry(key).or_insert_with(|| {
                mesh.vertices.push(vertex);
                next
            });
            mesh.slots.push(at);
        }
        mesh.ensure_terms();
        mesh
    }

    /// Lets go of each vertex's last terms (its colour, diffuse, specular
    /// and environment), five words a vertex, until [`Self::ensure_terms`]
    /// makes them again: a racer's level not yet drawn holds none (item
    /// 160, ours).
    pub fn release_terms(&mut self) {
        for terms in [
            &mut self.colours,
            &mut self.diffuses,
            &mut self.speculars,
            &mut self.env_weights,
            &mut self.env_vectors,
        ] {
            *terms = Vec::new();
        }
    }

    /// Whether the terms are held.
    pub fn holds_terms(&self) -> bool {
        self.colours.len() == self.vertices.len()
    }

    /// Makes each vertex's terms, zero, where they are not held; a light
    /// pass then fills them.
    pub fn ensure_terms(&mut self) {
        if self.holds_terms()
            && [
                &self.diffuses,
                &self.speculars,
                &self.env_weights,
                &self.env_vectors,
            ]
            .iter()
            .all(|terms| terms.len() == self.vertices.len())
        {
            return;
        }
        let count = self.vertices.len();
        for terms in [
            &mut self.colours,
            &mut self.diffuses,
            &mut self.speculars,
            &mut self.env_weights,
            &mut self.env_vectors,
        ] {
            *terms = vec![0; count];
        }
    }

    /// Lights the vertices in `range` for an eye at `eye` in the mesh's own
    /// space; a translucent surface's alpha is scaled by `glass_share`.
    pub fn light(
        &mut self,
        harmonic: &Harmonic,
        surfaces: &[Surface],
        eye: [f32; 3],
        glass_share: f32,
        range: std::ops::Range<usize>,
    ) {
        self.light_scaled(harmonic, surfaces, eye, glass_share, 1.0, range);
    }

    /// [`Self::light`] with the menu's multiplier on the specular term.
    pub fn light_scaled(
        &mut self,
        harmonic: &Harmonic,
        surfaces: &[Surface],
        eye: [f32; 3],
        glass_share: f32,
        specular_scale: f32,
        range: std::ops::Range<usize>,
    ) {
        self.light_with(
            harmonic,
            surfaces,
            eye,
            glass_share,
            specular_scale,
            None,
            None,
            None,
            range,
        );
    }

    /// [`Self::light_scaled`] with the environment's term (item 14): sampled
    /// here from `environment`, or, for a vertex `per_pixel` marks, left to
    /// the per-pixel pass ([`Self::env_weights`], [`Self::env_vectors`]).
    /// With `stand` the mesh is lit where it stands on its car, `harmonic`,
    /// `eye` and `environment` the car's, by its own normals.
    #[allow(clippy::too_many_arguments)]
    pub fn light_with(
        &mut self,
        harmonic: &Harmonic,
        surfaces: &[Surface],
        eye: [f32; 3],
        glass_share: f32,
        specular_scale: f32,
        environment: Option<&EnvLookup>,
        per_pixel: Option<&[bool]>,
        stand: Option<&Stand>,
        range: std::ops::Range<usize>,
    ) {
        let end = range.end.min(self.vertices.len());
        for index in range.start.min(end)..end {
            let mut vertex = self.vertices[index];
            if let Some(stand) = stand {
                vertex.position = stand.place(vertex.position);
                vertex.normal = stand.normal(vertex.normal);
                vertex.mode = LightMode::Full;
            }
            let Some(surface) = surfaces.get(usize::from(vertex.surface)) else {
                continue;
            };
            let to_eye = match vertex.mode {
                // Seen along the axle, which needs no eye.
                LightMode::Axle => vertex.normal,
                LightMode::Full => {
                    let offset = [
                        eye[0] - vertex.position[0],
                        eye[1] - vertex.position[1],
                        eye[2] - vertex.position[2],
                    ];
                    let squared = dot(offset, offset);
                    if squared > 1e-12 {
                        let inverse = 1.0 / squared.sqrt();
                        [
                            offset[0] * inverse,
                            offset[1] * inverse,
                            offset[2] * inverse,
                        ]
                    } else {
                        vertex.normal
                    }
                }
            };
            let pixel = per_pixel.is_some_and(|marks| marks.get(index) == Some(&true));
            let Terms {
                diffuse,
                added: specular,
                unmasked,
                alpha,
                pixel: pixel_term,
            } = shade_terms(
                harmonic,
                surface,
                vertex.normal,
                to_eye,
                vertex.mode,
                specular_scale,
                environment,
                pixel,
            );
            (self.env_weights[index], self.env_vectors[index]) = match pixel_term {
                Some((weight, r)) => (
                    rgba8(weight.map(|channel| channel / ENV_WEIGHT_SCALE), 1.0),
                    pack_vector(stand.map_or(r, |stand| stand.along(r))),
                ),
                None => (0, 0),
            };
            let rgb: [f32; 3] = std::array::from_fn(|channel| {
                (diffuse[channel] + specular[channel]).clamp(0.0, 1.0)
            });
            let alpha = if surface.translucent {
                alpha * glass_share.clamp(0.0, 1.0)
            } else {
                alpha
            };
            self.colours[index] = rgba8(rgb, alpha);
            if surface.translucent {
                // The glass as a damaged window draws it (item 192,
                // `car_damage`): its window texture in place of the colour
                // it stands for, so the light without that colour, halved
                // as the light pass's, at the glass's alpha; and its
                // specular at that alpha, added over it. No glass's
                // diffuse or specular is read otherwise.
                self.diffuses[index] = rgba8(
                    std::array::from_fn(|channel| {
                        if surface.base[channel] > 0.0 {
                            diffuse[channel] / surface.base[channel] * 0.5
                        } else {
                            0.0
                        }
                    }),
                    alpha,
                );
                self.speculars[index] = rgba8(specular.map(|channel| channel * alpha), 1.0);
                continue;
            }
            self.diffuses[index] = rgba8(diffuse.map(|channel| channel * 0.5), 1.0);
            self.speculars[index] = rgba8(
                if surface.alpha_per_texel {
                    unmasked
                } else {
                    specular
                },
                1.0,
            );
        }
    }

    /// The colour a slot of the vertex buffer takes.
    pub fn slot_colour(&self, slot: usize) -> u32 {
        self.slots
            .get(slot)
            .and_then(|&vertex| self.colours.get(vertex as usize))
            .copied()
            .unwrap_or(0xFF00_0000)
    }

    /// A slot's per-pixel environment, its weight and its `R`
    /// ([`Self::env_weights`]); nothing for a slot it does not take.
    pub fn slot_env(&self, slot: usize) -> (u32, u32) {
        let vertex = self
            .slots
            .get(slot)
            .map_or(usize::MAX, |&vertex| vertex as usize);
        (
            self.env_weights.get(vertex).copied().unwrap_or(0),
            self.env_vectors.get(vertex).copied().unwrap_or(0),
        )
    }

    /// A slot's halved diffuse and its specular ([`Self::diffuses`]).
    pub fn slot_split(&self, slot: usize) -> (u32, u32) {
        let vertex = self
            .slots
            .get(slot)
            .map_or(usize::MAX, |&vertex| vertex as usize);
        (
            self.diffuses.get(vertex).copied().unwrap_or(0xFF00_0000),
            self.speculars.get(vertex).copied().unwrap_or(0xFF00_0000),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: [f32; 3] = [0.0, 0.0, 1.0];
    const WHITE: [f32; 4] = [1.0, 1.0, 1.0, 1.0];

    /// Of the lamps that reach a car only the nearest ten light it, whatever
    /// their order in the list; one out of reach takes no place.
    #[test]
    fn the_ten_nearest_lamps_light_a_car() {
        let frame = Frame {
            forward: [1.0, 0.0, 0.0],
            left: [0.0, 1.0, 0.0],
            up: UP,
        };
        // 23 lamps round the car at 23 distances, shuffled; every fourth
        // reaches less than its distance.
        let lamps: Vec<Lamp> = (0..23usize)
            .map(|k| {
                let place = k * 7 % 23;
                let distance = 2.0 + place as f32;
                let around = place as f32 * 1.3;
                Lamp {
                    position: [distance * around.cos(), distance * around.sin(), 3.0],
                    colour: [200, (place * 11) as u8, 40],
                    inner: 1.0,
                    outer: if place % 4 == 0 { 1.5 } else { 60.0 },
                }
            })
            .collect();
        let mut nearest: Vec<Lamp> = lamps
            .iter()
            .copied()
            .filter(|lamp| lamp.weight([0.0; 3]) > 0.0)
            .collect();
        nearest.sort_by(|a, b| dot(a.position, a.position).total_cmp(&dot(b.position, b.position)));
        assert_eq!(nearest.len(), 17);
        nearest.truncate(MAX_LAMPS);
        let all = car_harmonic(&frame, &frame, [0.0; 3], &lamps);
        assert_eq!(all, car_harmonic(&frame, &frame, [0.0; 3], &nearest));
        nearest.truncate(MAX_LAMPS - 1);
        assert_ne!(all, car_harmonic(&frame, &frame, [0.0; 3], &nearest));
    }

    fn close(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    fn shader(min: f32, range: f32) -> CarShader {
        CarShader {
            diffuse_min: [min, min, min, 1.0],
            diffuse_range: [range, range, range, 0.0],
            specular_min: [0.0; 3],
            specular_range: [0.0; 3],
            specular_power: 1.0,
            envmap_power: 0.0,
            envmap_min: [0.0; 3],
            envmap_range: [0.0; 3],
        }
    }

    #[test]
    fn the_first_key_light_is_straight_above_the_camera() {
        let up = key_light_direction(&KEY_LIGHTS[0]);
        assert!(close(up[0], 0.0, 1e-6) && close(up[1], 0.0, 1e-6) && close(up[2], 1.0, 1e-6));
        // Over the viewer's right shoulder: back toward the camera, to its
        // right, and up.
        let key = key_light_direction(&KEY_LIGHTS[1]);
        assert!(key[0] < -0.6 && key[1] < -0.5 && key[2] > 0.5, "{key:?}");
        // Behind the car from the viewer, to the left, and low.
        let rim = key_light_direction(&KEY_LIGHTS[2]);
        assert!(
            rim[0] > 0.7 && rim[1] > 0.6 && close(rim[2], 0.1736, 1e-3),
            "{rim:?}"
        );
    }

    /// One light projected and read back where it points: the clamped
    /// cosine's second-order fit, 1.0625 of the light, less its own
    /// opposite lobe's 0.0625 of -0.05; and 0.0625 less 0.05 of 1.0625 on
    /// the far side.
    #[test]
    fn a_light_reads_back_as_the_papers_lobe_and_the_opposite_one() {
        let mut harmonic = Harmonic::default();
        harmonic.add_light(UP, WHITE);
        let toward = harmonic.eval(UP);
        let away = harmonic.eval([0.0, 0.0, -1.0]);
        assert!(close(toward[0], 1.0625 - 0.05 * 0.0625, 1e-4), "{toward:?}");
        assert!(close(away[0], 0.0625 - 0.05 * 1.0625, 1e-4), "{away:?}");
    }

    /// The `yz` term carries half its weight: a light from between `y` and
    /// `z` reads 0.117 lower along itself than the standard projection's.
    #[test]
    fn the_yz_term_carries_half_its_weight() {
        let d = [
            0.0,
            std::f32::consts::FRAC_1_SQRT_2,
            std::f32::consts::FRAC_1_SQRT_2,
        ];
        let mut harmonic = Harmonic::default();
        harmonic.project(WHITE, d);
        let along = harmonic.eval(d)[0];
        assert!(close(along, 1.0625 - 0.117_187_5, 1e-4), "{along}");
        let mut standard = Harmonic::default();
        standard.project(WHITE, UP);
        assert!(close(standard.eval(UP)[0], 1.0625, 1e-4));
    }

    #[test]
    fn the_luminance_is_normalised_and_the_colour_is_not() {
        let camera = Frame {
            forward: [1.0, 0.0, 0.0],
            left: [0.0, 1.0, 0.0],
            up: UP,
        };
        let harmonic = car_harmonic(&camera, &camera, [0.0; 3], &[]);
        let length = harmonic
            .c
            .iter()
            .map(|term| term[3] * term[3])
            .sum::<f32>()
            .sqrt();
        assert!(close(length, LUMINANCE_LENGTH, 1e-5), "{length}");
        // The top key light's 0.5 is most of what arrives from above.
        let above = harmonic.eval(UP);
        assert!(above[0] > 0.5 && above[0] < 0.9, "{above:?}");
    }

    #[test]
    fn a_lamp_weighs_linearly_in_squared_distance() {
        let lamp = Lamp {
            position: [0.0, 0.0, 10.0],
            colour: [150, 150, 150],
            inner: 10.0,
            outer: 30.0,
        };
        assert_eq!(lamp.weight([0.0, 0.0, 5.0]), 1.0);
        assert_eq!(lamp.weight([0.0, 0.0, -20.0]), 0.0);
        // Halfway in distance is 5/8 of the way in squared distance.
        let halfway = lamp.weight([20.0, 0.0, 10.0]);
        assert!(close(
            halfway,
            1.0 - (400.0 - 100.0) / (900.0 - 100.0),
            1e-6
        ));
    }

    #[test]
    fn a_lamp_overhead_lights_the_roof_more_than_the_floor() {
        let frame = Frame {
            forward: [1.0, 0.0, 0.0],
            left: [0.0, 1.0, 0.0],
            up: UP,
        };
        let lamp = Lamp {
            position: [0.0, 0.0, 8.0],
            colour: [150, 150, 150],
            inner: 10.0,
            outer: 30.0,
        };
        let without = car_harmonic(&frame, &frame, [0.0; 3], &[]);
        let with = car_harmonic(&frame, &frame, [0.0; 3], &[lamp]);
        assert!(with.eval(UP)[0] > without.eval(UP)[0] + 0.3);
        assert!(with.eval(UP)[0] > with.eval([0.0, 0.0, -1.0])[0] + 0.5);
    }

    /// Item 16: a panel turned away from the light is darker than one turned
    /// toward it. The old shading took `abs()` of the dot and lit both alike.
    #[test]
    fn a_panel_facing_away_from_the_light_is_darker() {
        let frame = Frame {
            forward: [1.0, 0.0, 0.0],
            left: [0.0, 1.0, 0.0],
            up: UP,
        };
        let harmonic = car_harmonic(&frame, &frame, [0.0; 3], &[]);
        let surface = Surface {
            shader: shader(0.35, 0.65),
            base: [0.8; 3],
            texture_alpha: 1.0,
            translucent: false,
            alpha_per_texel: false,
            envmap: false,
        };
        let eye = [-0.6, 0.0, 0.8];
        let (roof, _) = shade(&harmonic, &surface, UP, eye, LightMode::Full);
        let (floor, _) = shade(&harmonic, &surface, [0.0, 0.0, -1.0], eye, LightMode::Full);
        assert!(roof[0] > floor[0] + 0.2, "roof {roof:?} floor {floor:?}");
    }

    #[test]
    fn the_glass_alpha_is_the_shaders_own() {
        let mut glass = shader(0.5, 0.0);
        glass.diffuse_min[3] = crate::car_materials::GLASS_ALPHA_MIN;
        glass.diffuse_range[3] =
            crate::car_materials::GLASS_ALPHA_MAX - crate::car_materials::GLASS_ALPHA_MIN;
        let surface = Surface {
            shader: glass,
            base: [0.1; 3],
            texture_alpha: crate::car_materials::WINDOW_TEXTURE_ALPHA,
            translucent: true,
            alpha_per_texel: false,
            envmap: false,
        };
        let harmonic = Harmonic::default();
        for facing in [1.0f32, 0.6, 0.2] {
            let to_eye = [0.0, (1.0 - facing * facing).sqrt(), facing];
            let (_, alpha) = shade(&harmonic, &surface, UP, to_eye, LightMode::Full);
            assert!(close(
                alpha,
                crate::car_materials::glass_alpha(facing),
                1e-5
            ));
        }
    }

    /// The two terms apart sum to the one colour, and a shiny face's
    /// specular is its own term, which the light pass could not add.
    #[test]
    fn the_terms_apart_sum_to_the_colour() {
        let mut harmonic = Harmonic::default();
        harmonic.add_light(normalised([0.2, 0.1, 1.0]).unwrap(), WHITE);
        let mut shiny = shader(0.4, 0.4);
        shiny.specular_min = [0.6; 3];
        shiny.specular_range = [0.6; 3];
        shiny.specular_power = 3.8;
        let surface = Surface {
            shader: shiny,
            base: [1.0; 3],
            texture_alpha: crate::car_materials::PAINT_GLOSS,
            translucent: false,
            alpha_per_texel: false,
            envmap: false,
        };
        let eye = normalised([0.2, 0.1, 1.0]).unwrap();
        let (rgb, _) = shade_scaled(&harmonic, &surface, UP, eye, LightMode::Full, 1.0);
        let (diffuse, specular, _) =
            shade_split(&harmonic, &surface, UP, eye, LightMode::Full, 1.0);
        for channel in 0..3 {
            assert!(close(
                rgb[channel],
                (diffuse[channel] + specular[channel]).clamp(0.0, 1.0),
                1e-6
            ));
        }
        assert!(specular[0] > 0.05, "{specular:?}");
        let mut mesh = LitMesh::build([LitVertex {
            position: [0.0; 3],
            normal: UP,
            surface: 0,
            mode: LightMode::Full,
        }]);
        mesh.light(&harmonic, &[surface], [0.2, 0.1, 1.0], 1.0, 0..1);
        let (half, added) = mesh.slot_split(0);
        assert_eq!(half, rgba8(diffuse.map(|c| c * 0.5), 1.0));
        assert_eq!(added, rgba8(specular, 1.0));
    }

    #[test]
    fn the_diffuse_saturates_at_twice() {
        let mut harmonic = Harmonic::default();
        for _ in 0..8 {
            harmonic.add_light(UP, WHITE);
        }
        let surface = Surface {
            shader: shader(1.0, 0.0),
            base: [0.25; 3],
            texture_alpha: 1.0,
            translucent: false,
            alpha_per_texel: false,
            envmap: false,
        };
        let (rgb, _) = shade(&harmonic, &surface, UP, UP, LightMode::Full);
        assert!(close(rgb[0], 0.5, 1e-5), "{rgb:?}");
    }

    /// The wheel's light ignores the roll and the side, and is the average
    /// over a turn of the real thing on the side the light comes from: here
    /// `-y`, the light's own side.
    #[test]
    fn the_axle_light_averages_the_roll_on_the_lit_side() {
        let mut harmonic = Harmonic::default();
        harmonic.add_light(normalised([0.3, -0.5, 0.8]).unwrap(), WHITE);
        let a = harmonic.eval_about_axle([1.0, 0.0, 0.0]);
        let b = harmonic.eval_about_axle([0.0, 0.0, -1.0]);
        let c = harmonic.eval_about_axle([0.6, 0.8, 0.0]);
        let d = harmonic.eval_about_axle([0.6, -0.8, 0.0]);
        assert!(close(a[0], b[0], 1e-6));
        assert!(close(c[0], d[0], 1e-6));
        let turns = 64;
        let n = [0.6f32, -0.8, 0.0];
        let mean = (0..turns)
            .map(|step| {
                let angle = step as f32 / turns as f32 * std::f32::consts::TAU;
                harmonic.eval([n[0] * angle.cos(), n[1], n[0] * angle.sin()])[0]
            })
            .sum::<f32>()
            / turns as f32;
        assert!(close(mean, c[0], 1e-4), "{mean} {}", c[0]);
        // The face square to the axle on the lit side is lit as it is.
        let square = harmonic.eval([0.0, -1.0, 0.0]);
        assert!(close(
            harmonic.eval_about_axle([0.0, 1.0, 0.0])[0],
            square[0],
            1e-5
        ));
    }

    /// In the Graphics shop's set (`PaintShop01`'s three lights, camera on
    /// the car's right), the face of a wheel square to the camera takes the
    /// light the original's per-wheel shading gives it, 0.43, where the old
    /// average over both sides gave 0.20 (item 18, a painted rim drawn
    /// nearly black).
    #[test]
    fn a_wheel_seen_from_its_side_takes_that_sides_light() {
        let Ok(raw) = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc") else {
            return;
        };
        let frontb = gizmo_nfs::compression::decompress(&raw).expect("FrontB");
        let table = crate::shop_set::set_lights(&frontb);
        let lights = crate::shop_set::lights_for(&table, "PaintShop01").expect("the set's lights");
        let car = Frame {
            forward: [1.0, 0.0, 0.0],
            left: [0.0, 1.0, 0.0],
            up: [0.0, 0.0, 1.0],
        };
        let camera = Frame {
            forward: [0.0, 1.0, 0.0],
            left: [-1.0, 0.0, 0.0],
            up: [0.0, 0.0, 1.0],
        };
        let harmonic = car_harmonic_keys(&lights, &camera, &car, [0.0; 3], &[], &Scales::ORIGINAL);
        let seen = harmonic.eval([0.0, -1.0, 0.0]);
        let axle = harmonic.eval_about_axle([0.0, -1.0, 0.0]);
        assert!(close(seen[0], 0.433, 0.01), "{seen:?}");
        assert!(close(axle[0], seen[0], 1e-5), "{axle:?} {seen:?}");
    }

    #[test]
    fn the_fast_power_is_close_enough_for_eight_bits() {
        for &p in &[0.37f32, 1.0, 1.39, 2.2, 4.4, 6.13] {
            for step in 0..=100 {
                let x = step as f32 / 100.0;
                let exact = x.powf(p);
                let fast = pow_unit(x, p);
                assert!(
                    (exact - fast).abs() < 5e-4,
                    "{x}^{p}: {exact} against {fast}"
                );
            }
        }
        assert_eq!(pow_unit(0.0, 0.0), 1.0);
        assert_eq!(pow_unit(0.5, 0.0), 1.0);
    }

    #[test]
    fn an_opaque_surface_keeps_full_alpha() {
        let mut half = shader(0.5, 0.0);
        half.diffuse_min[3] = 0.3;
        let surface = Surface {
            shader: half,
            base: [0.5; 3],
            texture_alpha: 1.0,
            translucent: false,
            alpha_per_texel: false,
            envmap: false,
        };
        let (_, alpha) = shade(&Harmonic::default(), &surface, UP, UP, LightMode::Full);
        assert_eq!(alpha, 1.0);
    }

    #[test]
    fn shared_vertices_are_lit_once() {
        let vertex = |x: f32| LitVertex {
            position: [x, 0.0, 0.0],
            normal: UP,
            surface: 0,
            mode: LightMode::Full,
        };
        let mut mesh = LitMesh::build([vertex(0.0), vertex(1.0), vertex(0.0), vertex(2.0)]);
        assert_eq!(mesh.vertices.len(), 3);
        assert_eq!(mesh.slots, vec![0, 1, 0, 2]);
        let surfaces = [Surface {
            shader: shader(1.0, 0.0),
            base: [1.0; 3],
            texture_alpha: 1.0,
            translucent: false,
            alpha_per_texel: false,
            envmap: false,
        }];
        let mut harmonic = Harmonic::default();
        harmonic.add_light(UP, [0.5, 0.5, 0.5, 0.5]);
        mesh.light(&harmonic, &surfaces, [0.0, 0.0, 5.0], 1.0, 0..3);
        assert_eq!(mesh.slot_colour(0), mesh.slot_colour(2));
        assert_ne!(mesh.slot_colour(0) & 0xFF, 0);
    }

    fn flat_image(rgb: [f32; 3]) -> Image {
        Image {
            width: 2,
            height: 2,
            rgb: vec![rgb; 4],
        }
    }

    /// Item 14: a chrome run reflects the sky it faces, `4 x sky x env`,
    /// added into the specular at the texture's alpha; a run whose flags do
    /// not bind the map, or a view below the horizon, reflects nothing.
    #[test]
    fn a_run_bound_to_the_map_reflects_the_sky() {
        let mut shader = crate::car_materials::MISSING_SHADER;
        shader.diffuse_min = [0.5, 0.5, 0.5, 1.0];
        shader.envmap_min = [0.1, 0.1, 0.1];
        shader.envmap_range = [0.0; 3];
        let surface = Surface {
            shader,
            base: [1.0; 3],
            texture_alpha: 1.0,
            translucent: false,
            alpha_per_texel: false,
            envmap: true,
        };
        let sky = Environment::Sky {
            band: flat_image([0.2, 0.3, 0.4]),
            cap: flat_image([0.2, 0.3, 0.4]),
        };
        let turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let lookup = EnvLookup {
            environment: &sky,
            turn,
            strength: 1.0,
        };
        let harmonic = Harmonic::default();
        // Looking straight down at a roof: R points straight up, at the sky.
        let added = shade_terms(
            &harmonic,
            &surface,
            UP,
            UP,
            LightMode::Full,
            1.0,
            Some(&lookup),
            false,
        )
        .added;
        for (channel, sky) in [0.2f32, 0.3, 0.4].into_iter().enumerate() {
            assert!((added[channel] - 4.0 * sky * 0.1).abs() < 1e-4, "{added:?}");
        }
        // Not bound: nothing.
        let unbound = Surface {
            envmap: false,
            ..surface
        };
        let added = shade_terms(
            &harmonic,
            &unbound,
            UP,
            UP,
            LightMode::Full,
            1.0,
            Some(&lookup),
            false,
        )
        .added;
        assert_eq!(added, [0.0; 3]);
        // A face looking down reflects the ground, which the dome has none of.
        let down = [0.0, 0.0, -1.0];
        let added = shade_terms(
            &harmonic,
            &surface,
            down,
            down,
            LightMode::Full,
            1.0,
            Some(&lookup),
            false,
        )
        .added;
        assert_eq!(added, [0.0; 3]);
    }

    /// Item 14, per pixel: an opaque run bound to the map leaves its term to
    /// the environment pass, its weight `texA x alpha x (EnvmapMin +
    /// EnvmapRange x d^EnvmapPower)` and its `R` handed over and nothing
    /// sampled here; the glass, and a vertex not marked, keep it per vertex.
    #[test]
    fn a_marked_vertex_leaves_its_reflection_to_the_pixels() {
        let mut shader = crate::car_materials::MISSING_SHADER;
        shader.diffuse_min = [0.5, 0.5, 0.5, 0.8];
        shader.envmap_min = [0.1, 0.2, 0.3];
        shader.envmap_range = [0.0; 3];
        let surface = Surface {
            shader,
            base: [1.0; 3],
            texture_alpha: 0.5,
            translucent: false,
            alpha_per_texel: false,
            envmap: true,
        };
        let sky = Environment::Sky {
            band: flat_image([0.5; 3]),
            cap: flat_image([0.5; 3]),
        };
        let lookup = EnvLookup {
            environment: &sky,
            turn: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            strength: 1.0,
        };
        let harmonic = Harmonic::default();
        let to_eye = normalised([0.6, 0.0, 0.8]).unwrap();
        let terms = shade_terms(
            &harmonic,
            &surface,
            UP,
            to_eye,
            LightMode::Full,
            1.0,
            Some(&lookup),
            true,
        );
        assert_eq!(terms.added, [0.0; 3], "nothing sampled here");
        let (weight, r) = terms.pixel.expect("left to the pixels");
        for (channel, env) in [0.1f32, 0.2, 0.3].into_iter().enumerate() {
            assert!(close(weight[channel], 0.5 * 0.8 * env, 1e-6), "{weight:?}");
        }
        // R = 2 d N - V, d = 0.8.
        assert!(close(r[0], -0.6, 1e-6) && close(r[1], 0.0, 1e-6) && close(r[2], 0.8, 1e-6));
        // The skin's weight leaves texA to the frame's alpha.
        let skin = Surface {
            alpha_per_texel: true,
            ..surface
        };
        let skin_terms = shade_terms(
            &harmonic,
            &skin,
            UP,
            to_eye,
            LightMode::Full,
            1.0,
            Some(&lookup),
            true,
        );
        assert!(close(skin_terms.pixel.unwrap().0[2], 0.8 * 0.3, 1e-6));
        // The glass keeps it per vertex.
        let glass = Surface {
            translucent: true,
            ..surface
        };
        let glass_terms = shade_terms(
            &harmonic,
            &glass,
            UP,
            to_eye,
            LightMode::Full,
            1.0,
            Some(&lookup),
            true,
        );
        assert!(glass_terms.pixel.is_none());
        assert!(glass_terms.added[0] > 0.0);
        // Through a mesh: the marked vertex's stream, the other's zero.
        let vertex = |x: f32| LitVertex {
            position: [x, 0.0, 0.0],
            normal: UP,
            surface: 0,
            mode: LightMode::Full,
        };
        let mut mesh = LitMesh::build([vertex(0.0), vertex(1.0)]);
        mesh.light_with(
            &harmonic,
            &[surface],
            [0.0, 0.0, 5.0],
            1.0,
            1.0,
            Some(&lookup),
            Some(&[true, false]),
            None,
            0..2,
        );
        let (weight, vector) = mesh.slot_env(0);
        assert_ne!(weight & 0x00FF_FFFF, 0);
        let r = unpack_vector(vector);
        assert!(close(r[2], 1.0, 0.01), "{r:?}");
        assert_eq!(mesh.slot_env(1), (0, 0));
        assert_ne!(mesh.speculars[1] & 0x00FF_FFFF, 0, "sampled per vertex");
    }

    /// A direction survives its byte packing to within a degree (the
    /// program needs only its direction).
    #[test]
    fn a_packed_vector_reads_back() {
        for v in [[1.0, 0.0, 0.0], [-0.3, 0.4, -0.866], [0.577, -0.577, 0.577]] {
            let back = normalised(unpack_vector(pack_vector(v))).unwrap();
            let unit = normalised(v).unwrap();
            assert!(dot(back, unit) > 0.999_85, "{v:?} {back:?}");
        }
        assert_eq!(unpack_vector(pack_vector([0.0; 3])), [0.0, 0.0, 1.0]);
    }

    /// A cube's faces by the major axis, +X to -Z as the packs name them.
    #[test]
    fn a_cube_is_read_by_its_major_axis() {
        let colours = [
            [1.0, 0.0, 0.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
            [1.0, 1.0, 0.0],
        ];
        let cube = Environment::Cube {
            faces: Box::new(colours.map(flat_image)),
        };
        let axes = [
            [1.0, 0.1, 0.2],
            [-1.0, 0.1, 0.2],
            [0.1, 1.0, 0.2],
            [0.1, -1.0, 0.2],
            [0.1, 0.2, 1.0],
            [0.1, 0.2, -1.0],
        ];
        for (axis, colour) in axes.into_iter().zip(colours) {
            assert_eq!(cube.sample(axis), colour, "{axis:?}");
        }
    }

    /// The showroom's cube reads out of its pack whole: six faces, kept small,
    /// not black. Its middle toward each face is that face's own texel.
    #[test]
    fn the_showroom_cube_reads_out_of_its_pack() {
        let Ok(pack) = std::fs::read("../nfsu2/FRONTEND/ENVMAPS/Showroom.bin") else {
            return;
        };
        let Some(Environment::Cube { faces }) = cube_from_pack(&pack, 64) else {
            panic!("the cube did not read");
        };
        for face in faces.iter() {
            assert_eq!((face.width, face.height), (64, 64));
            let mean: f32 = face
                .rgb
                .iter()
                .map(|texel| texel.iter().sum::<f32>())
                .sum::<f32>()
                / face.rgb.len() as f32;
            assert!(mean > 0.01, "a black face");
        }
        let large = cube_from_pack(&pack, 128).expect("the cube at 128");
        assert_eq!(
            large.at_most(64),
            Environment::Cube { faces },
            "read at 128 and halved is read at 64"
        );
    }

    /// Halving keeps the mean.
    #[test]
    fn a_halved_image_keeps_its_mean() {
        let image = Image {
            width: 4,
            height: 2,
            rgb: (0..8).map(|i| [i as f32 / 8.0; 3]).collect(),
        };
        let half = image.halved();
        assert_eq!((half.width, half.height), (2, 1));
        let mean = |img: &Image| img.rgb.iter().map(|t| t[0]).sum::<f32>() / img.rgb.len() as f32;
        assert!((mean(&image) - mean(&half)).abs() < 1e-6);
        assert_eq!(
            (image.clone().at_most(2).width, image.at_most(2).height),
            (2, 1)
        );
    }
}
