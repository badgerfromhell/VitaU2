//! The original's Over Bright (`g_OverBrightEnable`, `0x870CFC`; item 57):
//! the bloom `0x5CAAD0` runs over each frame when Over Bright, Light Glow
//! and Light Trails are all on (`0x8707CE`). Read from
//! `SPEED2.EXE`, whose `.data` and code are canon; drawn on GXM
//! by `vita_bloom.c` and the two programs in `shaders/bloom_*.cg`.
//!
//! The chain, the path `0x5CC8B0` and `0x5CCA00` take with nothing else on
//! (`0x8708F4` = -1), each target half the frame's size (`0x5BB9xx`):
//!
//! 1. C = the frame at half size (a linear StretchRect into A, copied into
//!    C by the one-tap table `0x7FF190`);
//! 2. A = the bright pass of C (`IDI_OVERBRIGHT_FX`): `b = sat(4 (c -
//!    OFFSET))`, then `(b dot(b, GREY))^2`, alpha 0;
//! 3. twice (`0x7FF110`): B = A filtered across (`0x7FF1CC`), A = B filtered
//!    down (`0x7FF19C`), four taps each (`IDI_FILTER_FX`);
//! 4. A = A - C x `subtract` (BLENDOP REVSUBTRACT at BLENDFACTOR);
//! 5. S += A x `strength` (BLENDOP ADD at BLENDFACTOR);
//! 6. the frame += S (ONE, ONE).
//!
//! S is the light trails' target (`0x86F2E4`), full size in the original:
//! each frame `0x5CBB00` fades it by `FADE` (ZERO, BLENDFACTOR) and draws
//! the coronas into it, so the glow lingers, the blue longest, and the
//! coronas never reach the bright pass. Here S is half size (the same sums,
//! rounded at half size). With Options > Display > Light Trails on it holds
//! the coronas too and fades by the clock (`light_trails`, item 215;
//! [`Params::timed`]); with it off, ours, the glow alone, a step of the fade
//! a frame, the coronas drawn on the frame after the bright pass has read it.
//!
//! In game (`0x8654A4` = 6) the subtraction is 176 and the strength
//! `0x7FF114`'s byte; in the front end, which here is a shop's set, 160 and
//! 80. `0x7FF114` and the cutoff `0x7FF10C` start at 170 and 205 (`.data`)
//! and are written again after every frame's post effects by `0x5BC180`
//! (N60, `screen_fx::Glow`): at rest in game 22 and 185, the cutoff 129 in a
//! shop, the nitrous's layer 4 raising the strength toward 72 and lowering
//! the cutoff toward 62 over a filled bottle. [`Params::glow`] takes them;
//! Developer > World light > Over Bright's level the original's off keeps
//! the first frame's.

/// `OverBrightOffset`: `0x7FF10C`'s 205 over 255, times `0x784260`'s 0.5
/// (`0x5C641B`).
pub const OFFSET: f32 = 205.0 / 255.0 * 0.5;

/// `OverBrightGreyScale`'s colour, 150 over 255 (`0x5C63EB`'s immediate
/// `0x3F169697`; its fourth, 200 over 255, is not read by the `dp3`).
pub const GREY: f32 = 150.0 / 255.0;

/// The filter's passes (`0x7FF110`).
pub const PASSES: usize = 2;

/// One tap: its weight and its offset in texels (`0x5C5F70` takes a table's
/// rows as weight, x, y).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tap {
    pub weight: f32,
    pub texels: [f32; 2],
}

const fn tap(weight: f32, x: f32, y: f32) -> Tap {
    Tap {
        weight,
        texels: [x, y],
    }
}

/// `0x7FF1CC`, across.
pub const ACROSS: [Tap; 4] = [
    tap(1.0 / 3.0, 1.0, 0.0),
    tap(1.0 / 6.0, 3.0, 0.0),
    tap(1.0 / 3.0, -1.0, 0.0),
    tap(1.0 / 6.0, -3.0, 0.0),
];

/// `0x7FF19C`, down.
pub const DOWN: [Tap; 4] = [
    tap(1.0 / 3.0, 0.0, 1.0),
    tap(1.0 / 6.0, 0.0, 3.0),
    tap(1.0 / 3.0, 0.0, -1.0),
    tap(1.0 / 6.0, 0.0, -3.0),
];

/// The subtraction's BLENDFACTOR, in game and in the front end
/// (`0x5CCAC3`: `0xB0B0B0B0` or `0xA0A0A0A0`).
pub const SUBTRACT: [u8; 2] = [176, 160];

/// The strength's BLENDFACTOR, in game (`0x7FF114`) and in the front end
/// (`0x7875B8`'s 80.0).
pub const STRENGTH: [u8; 2] = [170, 80];

/// The light trails' fade a frame, red, green and blue (`0x5CBB57`'s
/// BLENDFACTOR `0xFF785AAA`).
pub const FADE: [u8; 3] = [120, 90, 170];

/// The half-size targets' size.
pub const WIDTH: u32 = 480;
pub const HEIGHT: u32 = 272;

/// The bright pass of one texel (`IDI_OVERBRIGHT_FX`), as the program does.
pub fn bright(colour: [f32; 3]) -> [f32; 3] {
    let b = colour.map(|c| (4.0 * (c - OFFSET)).clamp(0.0, 1.0));
    let grey = GREY * (b[0] + b[1] + b[2]);
    b.map(|c| {
        let lit = c * grey;
        (lit * lit).min(1.0)
    })
}

/// A frame's parameters, as `nfsu2_bloom_run` takes them: the subtraction,
/// the strength's three channels (the strength times the gain), the fade's
/// three and the bright pass's offset.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Params {
    pub subtract: f32,
    pub strength: f32,
    /// What the strength is scaled by for the frame's length, 1 for the
    /// original's step a frame.
    pub gain: [f32; 3],
    pub fade: [f32; 3],
    /// `OverBrightOffset`, the cutoff's byte over 255 times 0.5.
    pub offset: f32,
}

impl Params {
    /// In game or in a shop's set; `strength` scales the original's (ours,
    /// 1.0 canon); without `afterglow` S keeps nothing from the frame
    /// before, as when the bloom has just come on.
    pub fn new(in_game: bool, strength: f32, afterglow: bool) -> Self {
        let place = usize::from(!in_game);
        Self {
            subtract: f32::from(SUBTRACT[place]) / 255.0,
            strength: (f32::from(STRENGTH[place]) / 255.0 * strength).max(0.0),
            gain: [1.0; 3],
            fade: if afterglow {
                FADE.map(|channel| f32::from(channel) / 255.0)
            } else {
                [0.0; 3]
            },
            offset: OFFSET,
        }
    }

    /// `0x5BC180`'s strength and cutoff (`screen_fx::GlowOut`): in game the
    /// strength's byte at the same scale `new` took, and the cutoff's offset
    /// in game and out.
    pub fn glow(mut self, in_game: bool, strength: f32, brightness: i32, cutoff: f32) -> Self {
        if in_game {
            self.strength = (brightness.clamp(0, 255) as f32 / 255.0 * strength).max(0.0);
        }
        self.offset = cutoff;
        self
    }

    /// The fade and the glow's gain by the frame's length
    /// (`light_trails::Rates`), in place of a step a frame.
    pub fn timed(mut self, fade: [f32; 3], gain: [f32; 3]) -> Self {
        self.fade = fade;
        self.gain = gain;
        self
    }

    pub fn to_array(self) -> [f32; 8] {
        [
            self.subtract,
            self.strength * self.gain[0],
            self.strength * self.gain[1],
            self.strength * self.gain[2],
            self.fade[0],
            self.fade[1],
            self.fade[2],
            self.offset,
        ]
    }

    /// What S settles at for a glow `a` held still, channel by channel: `a
    /// strength / (1 - fade)`.
    pub fn steady(self, a: f32) -> [f32; 3] {
        std::array::from_fn(|k| a * self.strength * self.gain[k] / (1.0 - self.fade[k]))
    }
}

/// A filter's four taps for the blur program, `(du, dv, weight, 0)` each,
/// the offsets over the source's size.
pub fn taps(table: &[Tap; 4]) -> [f32; 16] {
    let mut out = [0.0; 16];
    for (index, tap) in table.iter().enumerate() {
        out[index * 4] = tap.texels[0] / WIDTH as f32;
        out[index * 4 + 1] = tap.texels[1] / HEIGHT as f32;
        out[index * 4 + 2] = tap.weight;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The programs carry the same constants as the reference here.
    #[test]
    fn the_programs_carry_the_constants() {
        let bright = include_str!("../shaders/bloom_bright_f.cg");
        assert!(bright.contains("uOffset"));
        assert!(bright.contains(&format!("{GREY:.8}")), "{GREY:.8}");
        let blur = include_str!("../shaders/bloom_blur_f.cg");
        assert!(blur.contains("uTaps[4]"));
    }

    /// Nothing under the offset glows, mid-grey hardly, and from 0.6 up
    /// everything whole; a warm lamp's blue a third.
    #[test]
    fn only_what_is_well_over_the_offset_glows() {
        assert_eq!(bright([0.4, 0.4, 0.4]), [0.0; 3]);
        let grey = bright([0.5; 3]);
        assert!((grey[0] - 0.0736).abs() < 0.001, "{grey:?}");
        assert_eq!(bright([0.6; 3]), [1.0; 3]);
        let lamp = bright([1.0, 0.8, 0.5]);
        assert_eq!([lamp[0], lamp[1]], [1.0, 1.0]);
        assert!((lamp[2] - 0.305).abs() < 0.002, "{lamp:?}");
    }

    /// In game the glow settles blue, the fade holding blue longest; the
    /// front end's is weaker; the afterglow off keeps a frame's alone.
    #[test]
    fn the_glow_settles_blue_in_game() {
        let game = Params::new(true, 1.0, true);
        assert_eq!(game.subtract, 176.0 / 255.0);
        assert_eq!(game.strength, 170.0 / 255.0);
        let steady = game.steady(0.25);
        assert!(steady[2] > steady[0] && steady[0] > steady[1], "{steady:?}");
        assert!((steady[2] - 0.5).abs() < 1.0e-6);
        let shop = Params::new(false, 1.0, true);
        assert_eq!(
            (shop.subtract, shop.strength),
            (160.0 / 255.0, 80.0 / 255.0)
        );
        assert_eq!(Params::new(true, 2.0, false).fade, [0.0; 3]);
        // `0x5BC180`'s: at rest 22 at the strength's scale, the cutoff 185.
        let rest = Params::new(true, 1.0, true).glow(true, 1.0, 22, 185.0 / 255.0 * 0.5);
        assert_eq!(rest.strength, 22.0 / 255.0);
        assert_eq!(rest.to_array()[7], 185.0 / 255.0 * 0.5);
        assert_eq!(rest.to_array()[1..4], [22.0 / 255.0; 3]);
        assert_eq!(rest.to_array()[4..7], rest.fade);
        let shop = Params::new(false, 1.0, true).glow(false, 1.0, 22, 0.25);
        assert_eq!((shop.strength, shop.offset), (80.0 / 255.0, 0.25));
        assert_eq!(Params::new(true, 2.0, false).strength, 340.0 / 255.0);
        // By the clock, as bright held still at 25 frames a second as the
        // original's step is at 60.
        let rates = crate::light_trails::Rates::over(1.0 / 25.0, true);
        let timed = game.timed(rates.fade, rates.gain);
        for (timed, steady) in timed.steady(0.25).into_iter().zip(steady) {
            assert!((timed - steady).abs() < 1.0e-5, "{timed} {steady}");
        }
        assert!(timed.to_array()[3] > timed.to_array()[1]);
        let across = taps(&ACROSS);
        assert_eq!(across[4], 3.0 / 480.0);
        assert_eq!(across[6], 1.0 / 6.0);
        assert_eq!(taps(&DOWN)[1], 1.0 / 272.0);
    }
}
