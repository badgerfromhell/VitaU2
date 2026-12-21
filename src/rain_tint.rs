//! The rain's tint and the wet road's fade (N7 of
//! `tools/research-next/NEXT.md`, the packet `n7_tint_spec.json`): what
//! `0x61F120` hands the screen-effects manager and `0x5C7860` and `0x5C7140`
//! put on the frame with it.
//!
//! **Slot** (`0x5D75E0(2, record, 1, 0)` at the end of `0x61F120`, also on
//! the frozen branch): the manager's slot 2 takes `data +0x120`, `+0x124`,
//! `+0x128` the weather's colour words (`rain_fog`'s `weather_colour`) as
//! unsigned floats, `+0x12C` 128, `+0x130` the intensity and `+0x134` a
//! callback (0); the 22-word copy also carries the caller's unwritten tail,
//! which the rain does not read. The slot is active while the intensity is at
//! least 0.01 (`0x78425C`: equality keeps it), its mode is 0, so the
//! manager's end of frame (`0x5D7580` at `0x5CBADC`) counts its age and
//! clears it; the next `0x61F120` makes it again.
//!
//! **Tint** (`0x5C7860`, run by `0x5CB7B0`..`0x5CB7DE` only where slot 0 or
//! 2 is active and the option `0x870D04` is not 0, after the camera drops):
//! slot 2 first, then an active slot 0 overriding it whole; per channel
//! `((c / 128 - 1) w + 1) 127.5` with `c` the unsigned word as the float's
//! integer part, `w` the intensity: at w 0 half grey, at w 1 about `c`. The red
//! stays wide until its truncation, green and blue are stored first; the
//! low bytes make `0x00RRGGBB`. No slot gives 0.
//!
//! **Draw** (`0x5C7140`): a logical 640 x 480 quad (corners `(0,0)`,
//! `(640,0)`, `(640,480)`, `(0,480)`) over the target with the UVs at a
//! positive half texel (`0.5 / size`, `0x5C729E`..`0x5C7337`), the clip
//! coordinates by `0.003125` and `0.0041667` (`0x79AC10`, `0x79AC14`) with
//! `F` stores, so the bottom clips to `-1.0000001`; of `WHITE16X16_NOALPHA`
//! (`GLOBALB.BUN`, every texel `[128, 128, 128, 255]`), through `FE`'s
//! program (`2 t v` in RGB, alpha `t v`), blended `DESTCOLOR / SRCCOLOR`
//! (`2 src dst`) with all four channels written (the effect's colour write
//! flag 15 overrides the direct 7): the quad's alpha is 0, so the frame's
//! alpha is left at 0 there.
//!
//! **Fade** (`0x490920` mode 2, a projected effect's scale): `1.2 + (10 - 1.2)
//! f` for the weather's visual fade `f` (`+0x509C`, `weather`), the factor
//! the corona's local vector is scaled by (`0x4915B6`, `0x4915D7`): the whole
//! scale where the gap, the flare's height over its mirror image (`+0x18`
//! less `+0x1C`, twice its height over the ground), is 4 or more, half of it
//! under 4. The packet's python halves above 4 instead: it read the `jp` at
//! `0x4915B4` the other way round, but `fcomp`, `fnstsw`, `test ah, 5`, `jp`
//! jumps for a gap not less than the constant (`0x78D7B0`, 4.0), to the
//! unhalved `0x4915D7`, and the code reads it so (`0x78D7B0 <= gap`
//! takes `0x7F39A0` whole). The executable is canon; the nine
//! `rain_fade_gap` vectors differ from ours in that branch alone.
//!
//! Arithmetic follows `tools/research-next/n7_tint.py`.

use crate::native_math::f;

/// `0x78425C`: a slot is active from this intensity.
const ACTIVE_FROM: f64 = 0.009_999_999_776_482_582;
/// `0x787AF0`: 1/128. `0x79B954`: 127.5.
const ONE_OVER_128: f64 = 0.007_812_5;
const HALF_RANGE: f64 = 127.5;
/// `0x7A27CC`, `0x7A27D0`: the copy's half texel numerators.
const HALF_TEXEL: f64 = -0.5;
/// `0x79AC10`, `0x79AC14`: the logical canvas to clip.
const CLIP_X: f64 = 0.003_125_000_046_566_128_7;
const CLIP_Y: f64 = 0.004_166_666_883_975_267;
/// `0x7F39A4`, `0x7F39A8`, `0x784260`, `0x78D7B0`: the projected effect's
/// scale range, its halving and the gap over which it applies.
const FADE_LOW: f64 = 1.200_000_047_683_715_8;
const FADE_HIGH: f64 = 10.0;
const HALF: f64 = 0.5;
const GAP: f64 = 4.0;

/// A slot of the screen-effects manager (`0x5D75E0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Slot {
    pub mode: u32,
    pub age: u32,
    pub active: u32,
    /// The 22 words the slot's data holds as the packet writes them: three
    /// colour floats, 128, the intensity, 0 and sixteen of the caller's tail.
    pub data: [f64; 22],
    pub count: u32,
}

impl Slot {
    /// A slot nothing has written.
    pub fn empty() -> Self {
        let mut data = [0.0; 22];
        data[3] = 128.0;
        Slot {
            mode: 0,
            age: 0,
            active: 0,
            data,
            count: 0,
        }
    }
}

/// `0x61F120`'s write of slot 2: the three colour words as unsigned floats,
/// 128, the intensity and the callback, then the caller's `tail`; the age
/// from 6 on restarts at 0.
pub fn rain_slot(rgb: [u32; 3], intensity: f64, age: u32, tail: [f64; 16]) -> Slot {
    let mut data = [0.0; 22];
    for (slot, word) in data.iter_mut().zip(rgb) {
        *slot = f(f64::from(word));
    }
    data[3] = 128.0;
    data[4] = f(intensity);
    data[5] = 0.0;
    data[6..].copy_from_slice(&tail);
    Slot {
        mode: 0,
        age: if age >= 6 { 0 } else { age },
        active: u32::from(f(intensity) >= ACTIVE_FROM),
        data,
        count: 1,
    }
}

/// What `0x5C7860` made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tint {
    pub pretruncate: [f64; 3],
    pub rgb: [u32; 3],
    pub packed: u32,
}

/// `0x5C7860`: slot 2's colour, overridden whole by an active slot 0's.
pub fn tint_color(slot2: &Slot, slot0: &Slot) -> Tint {
    let mut values = [0.0f64; 3];
    for slot in [slot2, slot0] {
        if slot.active == 0 {
            continue;
        }
        let weight = f(slot.data[4]);
        let channel = |c: f64| {
            let word = f(c).trunc() as i64 as u32;
            (f64::from(word) * ONE_OVER_128 - 1.0) * weight + 1.0
        };
        let scaled = [
            channel(slot.data[0]) * HALF_RANGE,
            channel(slot.data[1]) * HALF_RANGE,
            channel(slot.data[2]) * HALF_RANGE,
        ];
        values = [scaled[0], f(scaled[1]), f(scaled[2])];
    }
    let rgb = values.map(|v| (v.trunc() as i64 & 255) as u32);
    Tint {
        pretruncate: values,
        rgb,
        packed: (rgb[0] << 16) | (rgb[1] << 8) | rgb[2],
    }
}

/// `0x5CB7B0`..`0x5CB7DE`: the tint runs where a slot is active and the
/// option is set.
pub fn tint_gate(slot2: &Slot, slot0: &Slot, option: u32) -> bool {
    (slot2.active != 0 || slot0.active != 0) && option != 0
}

/// `0x5D7580`'s end of frame for an active slot: its age counts up, and a
/// slot of mode 0 or 2 clears.
pub fn end_frame_slot(slot: &Slot) -> Slot {
    let mut out = slot.clone();
    if out.active == 1 {
        out.age = out.age.wrapping_add(1);
        if matches!(out.mode, 0 | 2) {
            out.active = 0;
        }
    }
    out
}

/// The tint's quad: four clip positions, four UVs and the colour as RGBA.
#[derive(Clone, Debug, PartialEq)]
pub struct Quad {
    pub clip: [[f64; 4]; 4],
    pub uv: [[f64; 4]; 4],
    pub rgba: [f64; 4],
}

/// The triangle fan's two triangles over the quad's corners.
pub const FAN: [[usize; 3]; 2] = [[0, 1, 2], [0, 2, 3]];

/// `0x5C7140` over a target of `width` by `height`, painted `colour`.
pub fn quad(width: u32, height: u32, colour: u32) -> Quad {
    let du = f(-HALF_TEXEL / f64::from(width));
    let dv = f(-HALF_TEXEL / f64::from(height));
    let x = [0.0, 640.0, 640.0, 0.0];
    let y = [0.0, 0.0, 480.0, 480.0];
    let clip =
        std::array::from_fn(|k| [f(x[k] * CLIP_X - 1.0), f(-(y[k] * CLIP_Y - 1.0)), 1.0, 1.0]);
    let uv = [
        [f(du), f(dv), 1.0, 1.0],
        [f(1.0 + du), f(dv), 1.0, 1.0],
        [f(1.0 + du), f(1.0 + dv), 1.0, 1.0],
        [f(du), f(1.0 + dv), 1.0, 1.0],
    ];
    let rgba = [16u32, 8, 0, 24].map(|shift| f(f64::from((colour >> shift) & 255) / 255.0));
    Quad { clip, uv, rgba }
}

/// `FE`'s pixel program over the white texture: `2 t v` in RGB, `t v` in
/// alpha.
pub fn fe_pixel(sample: [f64; 4], vertex: [f64; 4]) -> [f64; 4] {
    [
        f(2.0 * f(sample[0] * vertex[0])),
        f(2.0 * f(sample[1] * vertex[1])),
        f(2.0 * f(sample[2] * vertex[2])),
        f(sample[3] * vertex[3]),
    ]
}

/// The `DESTCOLOR / SRCCOLOR` blend of a raw colour over a destination,
/// each channel `src dst + dst src`, in the normalised target.
pub fn tint_blend(raw: [f64; 4], destination: [f64; 4]) -> [f64; 4] {
    let src = raw.map(|x| x.clamp(0.0, 1.0));
    std::array::from_fn(|k| {
        f(src[k] * f(destination[k]) + f(destination[k]) * src[k]).clamp(0.0, 1.0)
    })
}

/// What `0x490920` mode 2 takes of the fade.
#[derive(Clone, Debug, PartialEq)]
pub struct Fade {
    pub draw: bool,
    pub scale: f64,
    pub vector_factor: Option<f64>,
    pub scaled_vector: Option<[f64; 3]>,
}

/// `0x490920`: the projected effect's scale for the weather's fade, in mode 2
/// (`old_scale` kept otherwise), halved for the vector where the gap is under
/// 4 (the packet halves it above 4; see the module).
pub fn fade_projection(
    enabled: bool,
    mode: u32,
    fade: f64,
    old_scale: f64,
    gap: f64,
    vector: [f64; 3],
) -> Fade {
    if !enabled {
        return Fade {
            draw: false,
            scale: old_scale,
            vector_factor: None,
            scaled_vector: None,
        };
    }
    let scale = if mode == 2 {
        f(FADE_LOW + (FADE_HIGH - FADE_LOW) * f(fade))
    } else {
        f(old_scale)
    };
    let factor = if mode == 2 && f(gap) < GAP {
        f(scale * HALF)
    } else {
        scale
    };
    Fade {
        draw: true,
        scale,
        vector_factor: Some(factor),
        scaled_vector: (mode == 2).then(|| vector.map(|v| f(f(v) * factor))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tint at no rain is the identity (half grey doubled), at full
    /// rain about the fog's colour over 128.
    #[test]
    fn the_tint_runs_from_grey_to_the_fog_colour() {
        let none = rain_slot([64, 128, 192], 0.0, 0, [0.0; 16]);
        assert_eq!(none.active, 0);
        let mut slot = rain_slot([64, 128, 192], 0.01, 0, [0.0; 16]);
        assert_eq!(slot.active, 1);
        let light = tint_color(&slot, &Slot::empty());
        assert!(
            light.rgb.iter().all(|c| (126..=128).contains(c)),
            "{light:?}"
        );
        slot.data[4] = 1.0;
        let full = tint_color(&slot, &Slot::empty());
        assert_eq!(full.rgb, [63, 127, 191]);
        assert_eq!(tint_color(&Slot::empty(), &Slot::empty()).packed, 0);
        // 2 * 127 / 255 against a white world is 1: the tint at no rain.
        let doubled = tint_blend(
            fe_pixel(
                [0.5, 0.5, 0.5, 1.0],
                [127.0 / 255.0, 127.0 / 255.0, 127.0 / 255.0, 0.0],
            ),
            [1.0, 1.0, 1.0, 1.0],
        );
        assert!(doubled[0] > 0.99 && doubled[3] == 0.0, "{doubled:?}");
    }
}
