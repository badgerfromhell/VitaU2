//! Depth of Field (research note N86, `tools/research-next/N86_HANDOVER.md`,
//! `n86_shader_spec.json`, and N64's `n64_dof_spec.json`).
//!
//! **The original's**:
//! - **When** (`0x5D2982`): Options > Display's Depth Of Field
//!   (`g_DepthOfFieldEnable`, `0x870CF0`, On on the top three hardware
//!   tiers) and a view whose camera pair (`+0xB4`, `+0xB8`: the NIS
//!   camera's depth of field, `nis_camera::depth_of_field`) is not both 0.
//!   The chase, bumper, hood, Jump and showroom cameras keep the pair 0
//!   (`0x453570`), so only an intro's keys draw it.
//! - **The depth**: with it on, the world's, the headlight-lit world's, the
//!   animated world's and the car's effects run their second pass
//!   (`0x5CF420`: `0x8707CD` keeps the pass count, else one), which writes
//!   only the frame's alpha (`D3DRS_COLORWRITEENABLE` 8, `ZFUNC` EQUAL),
//!   `min(max(view z x FocalRange, 0), 1)` per vertex (`IDI_WORLD_FX`'s and
//!   `IDI_CAR_FX`'s `p1`), FocalRange 1/1024 ([`FOCAL_RANGE`]).
//! - **The parameters** (`0x5D29DD..0x5D2AD3`): the pair's A under 0 is 0,
//!   B under 0 is 8; DofFalloff `1 / (B x 0.01953125)` (`0x7A45D8`), X = A
//!   / 1024 (`0x78D964`), Y = B / 2048 (`0x7A45E0`), DofOffset1 `-(X + Y)
//!   x falloff`, DofOffset2 `(X - Y) x falloff`, each stored in f32
//!   ([`parameters`]).
//! - **The draw** (`0x5CCCD0`, effect 18, after the light trails and the
//!   tint, before Enhanced Contrast and Over Bright): the frame at half
//!   size through the shared blur (`0x5CC8B0`, `0x5CC9A0`: the four-tap
//!   copy, then the filter across and down twice), and the frame drawn
//!   again as `full + (blur - full) x w`, PS2.0's weight [`weight`] from the
//!   frame's alpha.
//!
//! **Ours**: B 0 draws nothing (the original divides by it); the depth pass
//! replays the frame's opaque and cut-out draws after the scene's last
//! alpha reader rather than beside each draw, so the road reflection reads
//! its reflectivity on a Depth of Field frame too; the sky, the panoramas
//! and what no replayed draw covers stand at the far end (alpha 1); the
//! weight is taken at the half size's texel.

/// `IDI_WORLD_FX`'s and `IDI_CAR_FX`'s FocalRange (`0x5D2A31`'s store).
pub const FOCAL_RANGE: f32 = 0.000_976_562_5;
/// `f64[0x7A45D8]`, `f32[0x78D964]`, `f32[0x7A45E0]`.
pub const FALLOFF_SCALE: f64 = 0.019_531_25;
pub const CENTRE_SCALE: f32 = 0.000_976_562_5;
pub const WIDTH_SCALE: f32 = 0.000_488_281_25;
/// `0x5D29DD`: a width under 0 becomes this.
pub const DEFAULT_WIDTH: f32 = 8.0;
/// PS2.0's cap on each side's weight (`c3`).
pub const SIDE_CAP: f32 = 0.8;

/// The composite's uniforms: DofFalloff, DofOffset1, DofOffset2.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub falloff: f32,
    pub offset1: f32,
    pub offset2: f32,
}

impl Params {
    pub fn to_array(self) -> [f32; 4] {
        [self.falloff, self.offset1, self.offset2, 0.0]
    }
}

/// Whether the pair asks for the effect (`0x5D2982`: either differs from
/// the sentinel 0).
pub fn admitted(centre: f32, width: f32) -> bool {
    centre != 0.0 || width != 0.0
}

/// `0x5D29DD..0x5D2AD3`: the composite's uniforms for the camera pair, or
/// `None` where it draws nothing: both 0, or (ours) a width of 0.
pub fn parameters(centre: f32, width: f32) -> Option<Params> {
    if !admitted(centre, width) {
        return None;
    }
    let a = if centre < 0.0 { 0.0 } else { centre };
    let b = if width < 0.0 { DEFAULT_WIDTH } else { width };
    if b == 0.0 {
        return None;
    }
    let falloff = (1.0 / (f64::from(b) * FALLOFF_SCALE)) as f32;
    let x = a * CENTRE_SCALE;
    let y = b * WIDTH_SCALE;
    Some(Params {
        falloff,
        offset1: (-(f64::from(x) + f64::from(y)) * f64::from(falloff)) as f32,
        offset2: ((f64::from(x) - f64::from(y)) * f64::from(falloff)) as f32,
    })
}

/// The depth the second pass writes at view z `z`.
pub fn depth(z: f32) -> f32 {
    (z * FOCAL_RANGE).clamp(0.0, 1.0)
}

/// PS2.0's blur weight at the frame's alpha `depth`: past the focus and
/// before it, each capped at 0.8.
pub fn weight(depth: f32, params: &Params) -> f32 {
    let near = (depth * params.falloff + params.offset1).clamp(0.0, SIDE_CAP);
    let far = (-depth * params.falloff + params.offset2).clamp(0.0, SIDE_CAP);
    near + far
}

/// PS2.0's pixel: `full + (blur - full) x w`, `w` from `full`'s alpha.
pub fn composite(full: [f32; 4], blur: [f32; 4], params: &Params) -> [f32; 4] {
    let w = weight(full[3], params);
    std::array::from_fn(|k| full[k] + (blur[k] - full[k]) * w)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A focus 20 m out and 8 wide: sharp there, blurred far and near.
    #[test]
    fn the_focus_is_sharp() {
        let params = parameters(20.0, 8.0).unwrap();
        assert_eq!(weight(depth(20.0), &params), 0.0);
        assert!(weight(depth(400.0), &params) > 0.79);
        assert!(weight(1.0, &params) > 0.79);
        assert!(parameters(0.0, 0.0).is_none());
        assert!(parameters(20.0, 0.0).is_none());
    }
}
