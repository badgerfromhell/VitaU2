//! The wet road's reflection (N7 of `tools/research-next/NEXT.md`, the packet
//! `n7_reflection_spec.json`): `0x5BA060`, `0x5CAB15`, `0x5BC7B0`, `0x5BC890`,
//! `0x5C7E40`, `0x5C7F50` and the compiled `WORLDREFLECT` (effect 2) and
//! `WORLDHEADLIGHTREFLECT` (effect 3) programs.
//!
//! **The pass** (`0x5CAB15`..`0x5CAC45`, before the weather's update): where
//! the option `0x870CD4` is not 0, the camera's fourth view (`0x5C2FCE`,
//! `0x5C30F5`: the main view's camera and weather, `0x5C21E0` enabling it for
//! the world modes 1 and 2) renders the scene into a 320 x 240 `A8R8G8B8`
//! target `0x870894` (depth 16 bit, `0x5BA060`): the scenery from option 2,
//! the car list always, the target cleared to `0xFF000000` and depth 1. Where
//! the view or its target is not there the whole frame is abandoned. At option
//! 3 in state 6 two blur passes (`0x5C7E40`, effect 15 pass 3: four taps at
//! weights 1/3, 1/6, 1/3, 1/6 and offsets +-1, +-3 texels, across then down,
//! through a second target of the same size) soften it. Any of the target's
//! creations failing releases them and sets the option and the saved quality
//! to 0.
//!
//! **The view's projection** (`0x5C7F50`..`0x5C7FA8`): the aspect 240/320 is
//! adjusted by `1.1 / 0.8695652`; the horizontal half angle is `u16(fov)
//! 1.1 / 2` and the vertical `u16(fov) adjusted / 2`, truncated to angle words;
//! the projection's cotangents come of the game's sine and cosine, the far
//! over the far less the near for z (the `30000` far override is the main
//! view's only).
//!
//! **Binding** (`0x5BC7B0`, `0x5BC890`): `ReflectedTex` is the target, and the
//! fixed path's `ReflectedProj` is the view's projection times
//! `diag(0.5, -0.5, 1, 1)` plus a (0.5, 0.5, 0) translation, each row's
//! column 3 copied into column 2: a projective coordinate divided by its own
//! `w`, not a transpose. The programs read it in the vertex stage:
//! `reflected = ((clip.x + clip.w) 0.5, (-clip.y + clip.w) 0.5, clip.z, clip.w)`.
//!
//! **Pixel programs**: effect 2: `rgb = R rgb (D.a V.a) + 2 D rgb V rgb`,
//! `a = 1`; effect 3 (headlights): `Q = H rgb C rgb HeadlightColor + V rgb`,
//! `rgb = R rgb (D.a V.a) + 2 D rgb Q`. The diffuse and the vertex alphas
//! weigh the reflection; the rain's intensity is no input of either.
//!
//! The four matrix products are the original's (`0x63CEE1` scalar x87,
//! `0x67192E`, SSE `0x68CE7C`, 3DNow `0x68FB59`); the first's expression
//! trees are the packet's `o4_camera_spec.json`, copied into
//! [`mul_scalar`] by `tools/research-n7-rain/gen_mul.py`.
//!
//! Arithmetic follows `tools/research-next/n7_reflection.py` and
//! `tools/research-open/o4_camera.py`.

use crate::ai_driver::sine16;
use crate::native_math::f;
use crate::rain_render::dot;

/// `0x7A27CC`, `0x7A27D0`: the blur's half texel numerators.
const HALF_TEXEL: f64 = -0.5;
/// `0x7A27D8`, `0x7A27DC`, `0x7A27E0`: the view's aspect terms.
const ASPECT_DIVISOR: f64 = 0.869_565_248_489_379_9;
const ASPECT_FOV: f64 = 1.100_000_023_841_858;
const ASPECT_MULTIPLIER: f64 = 1.100_000_023_841_858;
/// `0x5BC890`'s clip texture's scale (`f32(0.005)`).
const CLIP_TEXTURE_SCALE: f64 = 0.004_999_999_888_241_291;

/// The view's target (`0x5BA060`): width and height.
pub const TARGET_SIZE: [u32; 2] = [320, 240];

/// The product of two matrices, the kernel the CPU's features pick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kernel {
    X87Scalar,
    X87Optimized,
    Sse,
    ThreeDNow,
}

impl Kernel {
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "x87_scalar" => Kernel::X87Scalar,
            "x87_optimized" => Kernel::X87Optimized,
            "sse" => Kernel::Sse,
            "3dnow" => Kernel::ThreeDNow,
            _ => return None,
        })
    }
}

/// `0x63CEE1`'s sixteen expression trees (generated from the packet; a
/// product's terms are summed in the order the instructions sum them).
#[allow(clippy::too_many_lines, unused_parens)]
fn mul_scalar(a: &[f64; 16], b: &[f64; 16]) -> [f64; 16] {
    [
        f(((((a[3] * b[12]) + (a[0] * b[0])) + (a[2] * b[8])) + (b[4] * a[1]))),
        f(((((a[1] * b[5]) + (a[3] * b[13])) + (a[2] * b[9])) + (b[1] * a[0]))),
        f(((((a[3] * b[14]) + (b[2] * a[0])) + (a[2] * b[10])) + (b[6] * a[1]))),
        f(((((a[3] * b[15]) + (b[11] * a[2])) + (a[0] * b[3])) + (b[7] * a[1]))),
        f(((((a[7] * b[12]) + (a[4] * b[0])) + (b[4] * a[5])) + (a[6] * b[8]))),
        f(((((a[6] * b[9]) + (a[7] * b[13])) + (b[5] * a[5])) + (b[1] * a[4]))),
        f(((((b[6] * a[5]) + (a[7] * b[14])) + (b[2] * a[4])) + (a[6] * b[10]))),
        f(((((b[7] * a[5]) + (a[7] * b[15])) + (a[6] * b[11])) + (a[4] * b[3]))),
        f(((((a[11] * b[12]) + (a[8] * b[0])) + (b[4] * a[9])) + (a[10] * b[8]))),
        f(((((a[11] * b[13]) + (a[10] * b[9])) + (b[5] * a[9])) + (b[1] * a[8]))),
        f(((((b[6] * a[9]) + (b[2] * a[8])) + (a[11] * b[14])) + (a[10] * b[10]))),
        f(((((a[11] * b[15]) + (a[10] * b[11])) + (b[7] * a[9])) + (a[8] * b[3]))),
        f(((((a[15] * b[12]) + (a[14] * b[8])) + (a[12] * b[0])) + (b[4] * a[13]))),
        f(((((a[15] * b[13]) + (b[5] * a[13])) + (a[14] * b[9])) + (b[1] * a[12]))),
        f(((((a[14] * b[10]) + (b[6] * a[13])) + (b[2] * a[12])) + (a[15] * b[14]))),
        f(((((a[15] * b[15]) + (b[7] * a[13])) + (a[12] * b[3])) + (b[11] * a[14]))),
    ]
}

/// `a * b` row-vector style: `out[4 i + j]` over `a[4 i + k] b[4 k + j]`.
pub fn mul(a: &[f32; 16], b: &[f32; 16], kernel: Kernel) -> [f32; 16] {
    let (wa, wb) = (a.map(f64::from), b.map(f64::from));
    if kernel == Kernel::X87Scalar {
        return mul_scalar(&wa, &wb).map(|v| v as f32);
    }
    let mut out = [0.0f32; 16];
    for i in 0..4 {
        for j in 0..4 {
            let p: [f64; 4] = std::array::from_fn(|k| wa[4 * i + k] * wb[4 * k + j]);
            let v = match kernel {
                Kernel::X87Optimized => (p[0] + p[2]) + (p[1] + p[3]),
                Kernel::Sse => {
                    let p = p.map(f);
                    if i == 0 || i == 3 {
                        f(f(p[0] + p[1]) + f(p[2] + p[3]))
                    } else {
                        f(f(f(p[0] + p[1]) + p[2]) + p[3])
                    }
                }
                Kernel::ThreeDNow => {
                    let p = p.map(f);
                    f(f(p[0] + p[1]) + f(p[2] + p[3]))
                }
                Kernel::X87Scalar => unreachable!(),
            };
            out[4 * i + j] = f(v) as f32;
        }
    }
    out
}

/// `0x5BC7B0`'s fixed-path projection: the view's projection times the bias
/// `diag(0.5, -0.5, 1, 1)` and the (0.5, 0.5, 0) translation, with every
/// row's column 3 copied into column 2.
#[derive(Clone, Debug, PartialEq)]
pub struct FixedProjection {
    pub bias: [f32; 16],
    pub product: [f32; 16],
    pub uploaded: [f32; 16],
}

pub const BIAS: [f32; 16] = [
    0.5, 0.0, 0.0, 0.0, 0.0, -0.5, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.5, 0.5, 0.0, 1.0,
];

pub fn fixed_reflection_projection(projection: &[f32; 16], kernel: Kernel) -> FixedProjection {
    let product = mul(projection, &BIAS, kernel);
    let mut uploaded = product;
    for row in 0..4 {
        uploaded[4 * row + 2] = product[4 * row + 3];
    }
    FixedProjection {
        bias: BIAS,
        product,
        uploaded,
    }
}

/// What `0x5C7F50` makes for the fourth view.
#[derive(Clone, Debug, PartialEq)]
pub struct View4 {
    pub aspect: f64,
    pub adjusted_aspect: f64,
    pub half_angles: [i64; 2],
    pub projection: [f32; 16],
    pub view_projection: [f32; 16],
    pub near: f64,
    pub far: f64,
}

/// `0x5C7F50`..`0x5C7FA8` and the settled projection law: the fourth view's
/// projection from the camera's `matrix`, its field `fov` as the game's angle
/// word, and the near and far planes. The first product is scalar x87.
pub fn view4_projection(matrix: &[f32; 16], fov: u32, near: f64, far: f64) -> View4 {
    let aspect = f(240.0 / 320.0);
    let adjusted = f(ASPECT_MULTIPLIER / ASPECT_DIVISOR * aspect);
    let fov = f64::from(fov & 0xFFFF);
    let (near, far) = (f(near), f(far));
    let angles = [
        (fov * ASPECT_FOV * 0.5).trunc() as i64,
        (fov * adjusted * 0.5).trunc() as i64,
    ];
    let ratio = |angle: i64| f(sine16(angle)) / sine16(angle + 0x4000);
    let (r0, r1) = (ratio(angles[0]), ratio(angles[1]));
    let mut p = [0.0f64; 16];
    p[0] = f(1.0 / r0);
    p[5] = f(-1.0 / r1);
    p[10] = f(far / (far - near));
    p[11] = 1.0;
    p[14] = f(-p[10] * near);
    let projection: [f32; 16] = p.map(|v| v as f32);
    let mut m = *matrix;
    m[3] = 0.0;
    m[7] = 0.0;
    m[11] = 0.0;
    View4 {
        aspect,
        adjusted_aspect: adjusted,
        half_angles: angles,
        projection,
        view_projection: mul(&m, &projection, Kernel::X87Scalar),
        near,
        far,
    }
}

/// What the reflection's vertex programs hand on.
#[derive(Clone, Debug, PartialEq)]
pub struct ReflectedVertex {
    pub clip: [f64; 4],
    pub colour: [f64; 4],
    pub uv: [f64; 4],
    /// `((x + w) 0.5, (-y + w) 0.5, z, w)`.
    pub reflected: [f64; 4],
    pub fog_register: f64,
    /// Effect 3's headlight projection and its clip texture
    /// `(h.w 0.005 + 0.5, 0, 1, 1)`.
    pub headlight: Option<[f64; 4]>,
    pub clip_texture: Option<[f64; 4]>,
}

/// `WORLDREFLECT`'s and `WORLDHEADLIGHTREFLECT`'s vertex programs.
pub fn reflected_vertex(
    position: [f64; 4],
    colour: [f64; 4],
    uv: [f64; 4],
    wvp: &[[f64; 4]; 4],
    world_view: &[[f64; 4]],
    fog: [f64; 4],
    headlight: Option<&[[f64; 4]; 4]>,
) -> ReflectedVertex {
    let p = position.map(f);
    let clip: [f64; 4] = std::array::from_fn(|k| dot(&p, &wvp[k]));
    let view_z = dot(&p, &world_view[2]);
    let fog_register = f(1.0f64.min(f(f(fog[0] - view_z) * fog[1]).max(fog[2])));
    let mut out = ReflectedVertex {
        clip,
        colour: colour.map(f),
        uv: uv.map(f),
        reflected: [
            f(f(clip[0] + clip[3]) * 0.5),
            f(f(-clip[1] + clip[3]) * 0.5),
            clip[2],
            clip[3],
        ],
        fog_register,
        headlight: None,
        clip_texture: None,
    };
    if let Some(rows) = headlight {
        let h: [f64; 4] = std::array::from_fn(|k| dot(&p, &rows[k]));
        out.headlight = Some(h);
        out.clip_texture = Some([f(h[3] * CLIP_TEXTURE_SCALE + 0.5), 0.0, 1.0, 1.0]);
    }
    out
}

/// `WORLDREFLECT` (2) and `WORLDHEADLIGHTREFLECT` (3) pixel programs. The
/// samples are the diffuse, then for effect 2 the reflection, for effect 3 the
/// headlight, the `HEADLIGHTS` clip and the reflection.
pub fn reflected_pixel(
    effect: u32,
    samples: &[[f64; 4]],
    colour: [f64; 4],
    headlight_colour: [f64; 4],
) -> [f64; 4] {
    let t: Vec<[f64; 4]> = samples.iter().map(|s| s.map(f)).collect();
    let v = colour.map(f);
    let alpha = f(t[0][3] * v[3]);
    let (base, reflection): ([f64; 3], [f64; 4]) = if effect == 2 {
        (std::array::from_fn(|k| f(2.0 * f(t[0][k] * v[k]))), t[1])
    } else {
        assert_eq!(effect, 3, "a reflection effect");
        let hv: [f64; 3] =
            std::array::from_fn(|k| f(f(t[1][k] * t[2][k]) * f(headlight_colour[k]) + v[k]));
        (std::array::from_fn(|k| f(2.0 * t[0][k] * hv[k])), t[3])
    };
    [
        f(reflection[0] * alpha + base[0]),
        f(reflection[1] * alpha + base[1]),
        f(reflection[2] * alpha + base[2]),
        1.0,
    ]
}

/// A projective coordinate's `x / w` and `y / w` (the interpolation divides
/// per pixel; this is the semantic reference).
pub fn projective_coordinate(coordinate: [f64; 4]) -> Option<[f64; 2]> {
    let q = coordinate[3];
    (q != 0.0).then(|| [f(coordinate[0] / q), f(coordinate[1] / q)])
}

/// What `0x5CAB15` decides for a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pass {
    pub render: bool,
    pub abort_frame: bool,
    pub scenery: bool,
    pub blur: bool,
}

/// `0x5CAB15`..`0x5CAC45`: the reflection pass for the option (0 to 3), the
/// fourth view's and its target's presence, and the game state.
pub fn reflection_pass(option: u32, view_active: bool, target_active: bool, game: i32) -> Pass {
    if option == 0 {
        return Pass {
            render: false,
            abort_frame: false,
            scenery: false,
            blur: false,
        };
    }
    if !view_active || !target_active {
        return Pass {
            render: false,
            abort_frame: true,
            scenery: false,
            blur: false,
        };
    }
    Pass {
        render: true,
        abort_frame: false,
        scenery: option > 1,
        blur: game == 6 && option == 3,
    }
}

/// What the target's creation left (`0x5BA060`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Allocation {
    pub option_after: u32,
    pub quality_after: u32,
    pub resources: Vec<&'static str>,
    pub released: Option<Vec<&'static str>>,
}

/// `0x5BA060`: the resources made for the option and the saved quality, and
/// the release of those made before a failure at `fail_at`.
pub fn allocation(option: u32, saved_quality: u32, fail_at: Option<&str>) -> Allocation {
    let mut steps = vec!["texture870894", "surface870890", "depth8708A0"];
    if option == 0 {
        return Allocation {
            option_after: option,
            quality_after: saved_quality,
            resources: Vec::new(),
            released: None,
        };
    }
    if saved_quality == 3 {
        steps.extend(["texture87089C", "surface870898"]);
    }
    if let Some(at) = fail_at.and_then(|name| steps.iter().position(|step| *step == name)) {
        return Allocation {
            option_after: 0,
            quality_after: 0,
            resources: Vec::new(),
            released: Some(steps[..at].to_vec()),
        };
    }
    Allocation {
        option_after: option,
        quality_after: saved_quality,
        resources: steps,
        released: None,
    }
}

/// One blur tap: its weight and its offset in texels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub weight: f64,
    pub offset: [f64; 2],
}

/// `0x7FF1CC`: the horizontal blur's four taps; `0x7FF19C` the vertical's.
pub fn blur_taps(horizontal: bool) -> [Tap; 4] {
    let third = f64::from(f32::from_bits(0x3EAA_AAAB));
    let sixth = f64::from(f32::from_bits(0x3E2A_AAAB));
    let offsets: [f64; 4] = [1.0, 3.0, -1.0, -3.0];
    std::array::from_fn(|i| Tap {
        weight: if i % 2 == 0 { third } else { sixth },
        offset: if horizontal {
            [offsets[i], 0.0]
        } else {
            [0.0, offsets[i]]
        },
    })
}

/// The blur quad's vertex: a clip position, four tap UVs.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterVertex {
    pub clip: [f64; 3],
    pub colour: u32,
    pub taps: [[f64; 2]; 4],
}

/// `0x5C5F70`'s quad over a target of `target` size sampling a source of
/// `source` size: each tap UV is `base + invDimension * offset`, the base the
/// corner's UV at a half texel of the target.
#[derive(Clone, Debug, PartialEq)]
pub struct FilterQuad {
    pub vertices: [FilterVertex; 4],
    pub weights: [[f64; 4]; 4],
    pub inverse_source: [f64; 2],
    pub half_texel: [f64; 2],
}

pub fn filter_quad(target: [u32; 2], source: [u32; 2], taps: &[Tap; 4]) -> FilterQuad {
    let hx = f(HALF_TEXEL / f64::from(target[0]));
    let hy = f(HALF_TEXEL / f64::from(target[1]));
    let bases = [
        [-hx, -hy],
        [f(1.0 - hx), -hy],
        [f(1.0 - hx), f(1.0 - hy)],
        [-hx, f(1.0 - hy)],
    ];
    let inverse = [f(1.0 / f64::from(source[0])), f(1.0 / f64::from(source[1]))];
    let clips = [
        [-1.0, 1.0, 0.0],
        [1.0, 1.0, 0.0],
        [1.0, -1.0, 0.0],
        [-1.0, -1.0, 0.0],
    ];
    let vertices = std::array::from_fn(|v| FilterVertex {
        clip: clips[v],
        colour: 0xFFFF_FFFF,
        taps: std::array::from_fn(|t| {
            std::array::from_fn(|k| f(bases[v][k] + inverse[k] * taps[t].offset[k]))
        }),
    });
    FilterQuad {
        vertices,
        weights: std::array::from_fn(|t| [taps[t].weight; 4]),
        inverse_source: inverse,
        half_texel: [hx, hy],
    }
}

/// The filter's pixel program: the second tap first, then the others added.
pub fn filter_pixel(samples: &[[f64; 4]; 4], weights: &[[f64; 4]; 4]) -> [f64; 4] {
    let mut r: [f64; 4] = std::array::from_fn(|k| f(samples[1][k] * weights[1][k]));
    for i in [0usize, 2, 3] {
        r = std::array::from_fn(|k| f(samples[i][k] * weights[i][k] + r[k]));
    }
    r
}

/// The normalised target's reference of a raw colour: clamped and as bytes.
pub fn normalized_target(raw: [f64; 4]) -> ([f64; 4], [u32; 4]) {
    let clamped = raw.map(|x| x.clamp(0.0, 1.0));
    (clamped, clamped.map(|x| (x * 255.0 + 0.5).floor() as u32))
}
