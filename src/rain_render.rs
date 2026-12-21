//! What the rain's draws put on the screen: the `WORLD` and `SKYMORPH`
//! effects' arithmetic, the fog's uniforms, the sky's bindings and queue, and
//! the sampler's filter (N7 of `tools/research-next/NEXT.md`, the packet
//! `n7_render_spec.json`; the compiled effects `IDI_WORLD_FX` index 0 and
//! `IDI_SKYMORPH_FX` index 20 of `0x7FF7D0`).
//!
//! **Fog uniforms** (`0x5CB032`..`0x5CB189`, a frame's): `WORLD`'s `FogValue`
//! is `[far, 1 / (far - fogDistance), 1 - density]` with `far` 250
//! (`0x7A27A0`), `fogDistance` and `density` the destination's `0x89E85C` and
//! `0x89E860` (`rain_fog`), the third capped at 0.6 (`0x784564`) and the
//! fourth kept; `FogColor` is the packed colour's three channels each times
//! 0.75 (`0x785510`) truncated, opaque.
//!
//! **Vertex program** (`WORLD` at resource offset 9648, `SKYMORPH` at 8996):
//! the clip position by `WorldViewProj`, the colour, the UV plus
//! `TextureOffset`, and the fog factor `clamp((far - viewZ) k, lower, 1)` for
//! the pixel stage. **Pixel programs**: `WORLD` `2 t0 v0` in RGB and `t0 v0`
//! in alpha; `SKYMORPH` `2 v (a t0 + (1 - a) t1)` in all four channels,
//! `a` the `SkyMorphAlpha` (the clock's elapsed seconds over 20, not
//! clamped); its second texture is the previous of the ring (the one two
//! back where the current is the ring's own at the index, else one back,
//! `0x5CF677`..`0x5CF720`), and `SkyMorphAlpha2` (`0x7C`'s alpha byte word)
//! the truncated `a 255` in its top byte.
//!
//! **Sky queue** (`0x60F880`): remaps the dome's two textures (the ring's
//! first pair to the one at the index, or the ring's night pair where the
//! option is not 1), takes a matrix from the frame's arena (failing, with 64
//! bytes, once the arena is at its limit) with the camera's translation and
//! the dome's scale (1 for the views 1 to 3, `0.004525` squared for the cap),
//! and draws the dome for views 1 to 3 or a forced one, the cap only for
//! views 16 to 21; the dome takes `SKYMORPH` when the clock's mode is 4 and
//! the option is not 0.
//!
//! **Filters** (`0x5D2086`, `0x5BE560`): the option 0 is point, 1 linear, 2
//! anisotropic except on vendor `0x102B` (linear).
//!
//! The shader functions are the research's ideal `f32` reference of what the
//! original's programs compute; the GPU is not bit-exact to them. Arithmetic
//! follows `tools/research-next/n7_render.py`.

use crate::native_math::f;

/// `0x7A27A0`: the fog's far distance.
const FAR: f64 = 250.0;
/// `0x784564`: the fog's cap on the lower bound.
const LOWER_CAP: f64 = 0.600_000_023_841_857_9;
/// `0x785510`: the fog colour's scale.
const COLOUR_SCALE: f64 = 0.75;
/// `0x802954`: a transition's seconds, the sky's alpha divisor.
const TRANSITION_SECONDS: f64 = 20.0;
/// `0x784544`: 255.
const BYTE: f64 = 255.0;
/// `0x7A6768`, `0x7A676C`: the dome's scale and the cap's.
const DOME_SCALE: f64 = 1.0;
const CAP_SCALE: f64 = 0.004_525_000_229_477_882;

/// `WORLD`'s `FogValue` and `FogColor`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FogUniforms {
    pub value: [f64; 4],
    pub colour: u32,
}

/// `0x5CB032`..`0x5CB189`.
pub fn fog_uniforms(distance: f64, density: f64, colour: u32, unused_w: f64) -> FogUniforms {
    let den = FAR - f(distance);
    let inverse = if den != 0.0 {
        f(1.0 / den)
    } else {
        f64::INFINITY.copysign(den)
    };
    let mut lower = 1.0 - f(density);
    if lower > LOWER_CAP {
        lower = LOWER_CAP;
    }
    let mut result = 0xFF00_0000u32;
    for shift in [16u32, 8, 0] {
        let channel = f64::from((colour >> shift) & 255) * COLOUR_SCALE;
        result |= ((channel.trunc() as i64 as u32) << shift) & 0xFFFF_FFFF;
    }
    FogUniforms {
        value: [FAR, inverse, f(lower), unused_w],
        colour: result,
    }
}

/// `F(sum(F(v) F(w)))`: the instructions' dot product over `n` lanes.
pub fn dot(a: &[f64], b: &[f64]) -> f64 {
    f(a.iter().zip(b).map(|(v, w)| f(*v) * f(*w)).sum::<f64>())
}

/// What the vertex programs hand on.
#[derive(Clone, Debug, PartialEq)]
pub struct VertexOut {
    pub clip: [f64; 4],
    pub colour: [f64; 4],
    pub uv: [f64; 4],
    /// The fog factor, held to `[0, 1]`.
    pub fog: f64,
    pub view_z: f64,
}

/// `WORLD`'s and `SKYMORPH`'s vertex programs.
pub fn vertex_formula(
    position: [f64; 4],
    colour: [f64; 4],
    uv: [f64; 4],
    wvp: &[[f64; 4]; 4],
    world_view: &[[f64; 4]],
    offset: [f64; 4],
    fog: [f64; 4],
) -> VertexOut {
    let p = position.map(f);
    let view_z = dot(&p, &world_view[2]);
    let factor = f(1.0f64.min(f(f(fog[0] - view_z) * fog[1]).max(fog[2])));
    VertexOut {
        clip: std::array::from_fn(|k| dot(&p, &wvp[k])),
        colour: colour.map(f),
        uv: std::array::from_fn(|k| f(uv[k] + offset[k])),
        fog: factor.clamp(0.0, 1.0),
        view_z,
    }
}

/// The pixel programs: `WORLD` (effect 0) and `SKYMORPH` (effect 20),
/// before the target's clamp.
pub fn pixel_formula(effect: u32, samples: &[[f64; 4]], colour: [f64; 4], alpha: f64) -> [f64; 4] {
    let t: Vec<[f64; 4]> = samples.iter().map(|s| s.map(f)).collect();
    let c = colour.map(f);
    if effect == 0 {
        return [
            f(2.0 * f(t[0][0] * c[0])),
            f(2.0 * f(t[0][1] * c[1])),
            f(2.0 * f(t[0][2] * c[2])),
            f(t[0][3] * c[3]),
        ];
    }
    assert_eq!(effect, 20, "an effect of the rain's");
    let alpha = f(alpha);
    let other = f(1.0 - alpha);
    let mix: [f64; 4] = std::array::from_fn(|i| f(t[1][i] * other + f(t[0][i] * alpha)));
    std::array::from_fn(|i| f(2.0 * mix[i] * c[i]))
}

/// A wrapped, linearly filtered lookup of a texture's base mip, texel centres
/// at `(i + 0.5) / n`, each texel stored.
pub fn wrap_sample(
    rgba: &[u8],
    width: usize,
    height: usize,
    uv: [f64; 2],
    linear: bool,
) -> [f64; 4] {
    let (u, v) = (f(uv[0]), f(uv[1]));
    let (x, y) = (u * width as f64 - 0.5, v * height as f64 - 0.5);
    let texel = |i: i64, j: i64| -> [f64; 4] {
        let at = ((j.rem_euclid(height as i64) as usize) * width
            + i.rem_euclid(width as i64) as usize)
            * 4;
        std::array::from_fn(|k| f(f64::from(rgba[at + k]) / 255.0))
    };
    if !linear {
        return texel(
            (u * width as f64).floor() as i64,
            (v * height as f64).floor() as i64,
        );
    }
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ix, iy) = (ix as i64, iy as i64);
    let q = [
        texel(ix, iy),
        texel(ix + 1, iy),
        texel(ix, iy + 1),
        texel(ix + 1, iy + 1),
    ];
    std::array::from_fn(|k| {
        f(q[0][k] * (1.0 - fx) * (1.0 - fy)
            + q[1][k] * fx * (1.0 - fy)
            + q[2][k] * (1.0 - fx) * fy
            + q[3][k] * fx * fy)
    })
}

/// What the blend stage makes of a raw colour: the format's clamp, the fog,
/// and `SRCALPHA / INVSRCALPHA` over the destination.
#[derive(Clone, Debug, PartialEq)]
pub struct FogBlended {
    pub source_clamped: [f64; 4],
    pub fogged: [f64; 4],
    pub rgba: [f64; 4],
    pub u8_rgba: [u32; 4],
}

pub fn fog_blend_reference(
    raw: [f64; 4],
    factor: f64,
    fog_colour: u32,
    destination: [f64; 4],
    blend: bool,
) -> FogBlended {
    let src = raw.map(|x| f(x).clamp(0.0, 1.0));
    let factor = f(factor).clamp(0.0, 1.0);
    let fc = [16u32, 8, 0].map(|shift| f(f64::from((fog_colour >> shift) & 255) / 255.0));
    let fogged = [
        f(src[0] * factor + fc[0] * (1.0 - factor)),
        f(src[1] * factor + fc[1] * (1.0 - factor)),
        f(src[2] * factor + fc[2] * (1.0 - factor)),
        src[3],
    ];
    let result: [f64; 4] = if blend {
        let a = src[3];
        std::array::from_fn(|k| f(fogged[k] * a + f(destination[k]) * (1.0 - a)).clamp(0.0, 1.0))
    } else {
        fogged
    };
    FogBlended {
        source_clamped: src,
        fogged,
        rgba: result,
        u8_rgba: result.map(|v| (v * 255.0 + 0.5).floor() as u32),
    }
}

/// The sky texture a morph reads as its second and the alpha uniforms
/// (`0x5CF677`..`0x5CF720`, `0x60FDE0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SkyBindings {
    pub previous_hash: u32,
    pub previous_index: usize,
    /// `SkyMorphAlpha`: not clamped.
    pub alpha: f64,
    /// `SkyMorphAlpha2`: the truncated `alpha * 255` in the top byte.
    pub alpha2: u32,
}

pub fn sky_bindings(ring: &[u32; 8], index: usize, current_hash: u32, elapsed: f64) -> SkyBindings {
    let previous = if current_hash == ring[index] {
        index.wrapping_sub(2)
    } else {
        index.wrapping_sub(1)
    } & 7;
    let alpha = f(f(elapsed) / TRANSITION_SECONDS);
    let alpha2 = ((alpha * BYTE).trunc() as i64 as u32) << 24;
    SkyBindings {
        previous_hash: ring[previous],
        previous_index: previous,
        alpha,
        alpha2,
    }
}

/// One of the two remaps the queue hands `0x488E20`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remap {
    pub source: u32,
    pub destination: u32,
    pub third: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mesh {
    Dome,
    Cap,
}

/// Why a queue did not draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    NotInitialized,
    ArenaOverflow,
    NullAllocation,
    View,
    CompiledDrawFlag,
    MeshNotResident,
}

/// What `0x60F880` queued.
#[derive(Clone, Debug, PartialEq)]
pub struct SkyQueue {
    pub draw: bool,
    pub reason: Option<Refusal>,
    pub allocation_after: u32,
    pub failed_bytes: Option<u32>,
    pub remap: Vec<Remap>,
    pub mesh: Option<Mesh>,
    pub matrix: Option<[f64; 16]>,
    /// The effect the dome draws with: 20 (`SKYMORPH`) or 0.
    pub effect: Option<u32>,
}

/// What `0x60F880` reads.
#[derive(Clone, Debug)]
pub struct SkyInput {
    pub view: i32,
    pub camera: [f64; 3],
    pub initialized: bool,
    /// `0x870D14 == 1` (the research's `option` is that value).
    pub option: i32,
    /// `+0x94`: the clock's ring index.
    pub index: usize,
    pub ring: [u32; 8],
    pub allocation: u32,
    pub limit: u32,
    /// `0x8A1C84`: draw the dome for any view.
    pub forced: bool,
    /// `0x80294C` and `0x802950`: the compiled draw flags.
    pub dome_enabled: bool,
    pub cap_enabled: bool,
    pub dome_resident: bool,
    pub cap_resident: bool,
    /// `0x8A1C8C`: the clock's mode.
    pub mode: i32,
}

/// `0x60F880`.
pub fn sky_queue(input: &SkyInput) -> SkyQueue {
    let nothing = |reason, allocation_after| SkyQueue {
        draw: false,
        reason: Some(reason),
        allocation_after,
        failed_bytes: None,
        remap: Vec::new(),
        mesh: None,
        matrix: None,
        effect: None,
    };
    if !input.initialized {
        return nothing(Refusal::NotInitialized, input.allocation);
    }
    let remap: Vec<Remap> = (0..2)
        .map(|i| Remap {
            source: input.ring[i],
            destination: input.ring[if input.option == 1 {
                (input.index + i) & 7
            } else {
                2 + i
            }],
            third: 0xFFFF_FFFF,
        })
        .collect();
    if input.allocation + 64 >= input.limit {
        return SkyQueue {
            failed_bytes: Some(64),
            remap,
            ..nothing(Refusal::ArenaOverflow, input.allocation)
        };
    }
    let after = input.allocation + 64;
    if input.allocation == 0 {
        return SkyQueue {
            remap,
            ..nothing(Refusal::NullAllocation, after)
        };
    }
    let mut scale = if (1..=3).contains(&input.view) {
        DOME_SCALE
    } else {
        CAP_SCALE
    };
    let (mesh, enabled, resident);
    if (1..=3).contains(&input.view) || input.forced {
        mesh = Mesh::Dome;
        enabled = input.dome_enabled;
        resident = input.dome_resident;
    } else if (16..=21).contains(&input.view) {
        mesh = Mesh::Cap;
        enabled = input.cap_enabled;
        resident = input.cap_resident;
        scale = f(scale * CAP_SCALE);
    } else {
        return SkyQueue {
            remap,
            ..nothing(Refusal::View, after)
        };
    }
    let camera = input.camera.map(f);
    let matrix = [
        scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, 0.0, 0.0, 0.0, scale, 0.0, camera[0], camera[1],
        camera[2], 1.0,
    ];
    let draw = enabled && resident;
    SkyQueue {
        draw,
        reason: if draw {
            None
        } else if !enabled {
            Some(Refusal::CompiledDrawFlag)
        } else {
            Some(Refusal::MeshNotResident)
        },
        allocation_after: after,
        failed_bytes: None,
        remap,
        mesh: Some(mesh),
        matrix: Some(matrix),
        effect: Some(
            if mesh == Mesh::Dome && input.mode == 4 && input.option != 0 {
                20
            } else {
                0
            },
        ),
    }
}

/// `0x5D2086`/`0x5BE560`'s minification filter by the option and vendor:
/// 1 point, 2 linear, 3 anisotropic; `None` for an option the original does
/// not initialise a value for.
pub fn texture_filter(option: i32, vendor: u32) -> Option<u32> {
    match option {
        0 => Some(1),
        1 => Some(2),
        2 => Some(if vendor == 0x102B { 2 } else { 3 }),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_dome_follows_the_camera_and_the_cap_shrinks() {
        let ring = crate::rain_fog::ring();
        let input = SkyInput {
            view: 1,
            camera: [10.0, 20.0, 30.0],
            initialized: true,
            option: 1,
            index: 2,
            ring,
            allocation: 64,
            limit: 4096,
            forced: false,
            dome_enabled: true,
            cap_enabled: true,
            dome_resident: true,
            cap_resident: true,
            mode: 4,
        };
        let dome = sky_queue(&input);
        assert_eq!(dome.mesh, Some(Mesh::Dome));
        assert_eq!(dome.effect, Some(20));
        assert_eq!(dome.matrix.unwrap()[12..15], [10.0, 20.0, 30.0]);
        let cap = sky_queue(&SkyInput { view: 16, ..input });
        assert_eq!(cap.mesh, Some(Mesh::Cap));
        assert!(cap.matrix.unwrap()[0] < 1e-4);
    }
}
