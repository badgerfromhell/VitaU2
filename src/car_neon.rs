//! The neon underglow's colour, and its light on the road (item 136,
//! `tools/research-run95/NEON.md` A).
//!
//! The original draws the underglow twice (`0x620AE0`): the `NEONBLUR` tubes
//! between the fitted parts' neon markers, and the car's own `<CAR>_NEON`
//! on the car shadow's 4 x 4 ground grid, the same loop's second pass, added
//! (`SRCALPHA/ONE`) at `sat(2 tex vc)`. Every player car ships the texture,
//! four soft bands round the car's edges on black, so the light lies on the
//! ground, soft at its edges.
//!
//! The colour (`0x6227CE..0x622D25`) moves from the part's first colour by
//! its difference (`0x61FC20`, read unsigned) times one `|sin|` at 4.7 rad/s
//! of the game's time, each channel held to 254, the alpha with a flicker of
//! one when `1.2 |sin 6.1 t sin 7.2 t|` reaches 1. Every part's RGB
//! difference is 0, so a PULSE neon's alpha alone swings, 16 to 65, about
//! one and a half times a second; a steady one stays at 64.

/// `0x7A6674`: the pulse's rate, radians a second.
pub const RATE: f32 = 4.7;
/// `0x7A666C`, `0x7A6670`: the flicker's two rates.
pub const FLICKER_RATES: [f32; 2] = [6.1, 7.2];
/// `0x7A6678`: the flicker's scale before it is truncated.
pub const FLICKER_SCALE: f32 = 1.2;

/// The underglow's colour at game time `seconds` (`0x6227CE..0x622D25`),
/// from the part's first colour and its second.
pub fn colour(first: [u8; 4], second: [u8; 4], seconds: f32) -> [u8; 4] {
    let pulse = (RATE * seconds).sin().abs();
    let flicker = (FLICKER_SCALE
        * ((FLICKER_RATES[0] * seconds).sin() * (FLICKER_RATES[1] * seconds).sin()).abs())
    .trunc() as i32;
    std::array::from_fn(|k| {
        // The difference as `0x61FC20` keeps it, one unsigned byte.
        let delta = i32::from(second[k].wrapping_sub(first[k]));
        let mut value = i32::from(first[k]) + (delta as f32 * pulse).trunc() as i32;
        if k == 3 {
            value += flicker;
        }
        value.clamp(0, 254) as u8
    })
}

/// The glow's alpha on the ground (`0x622A54..0x622A83`): `min(255,
/// 4 trunc(A X))`, `X` the car's up axis's height held to 0..1 times
/// `1 - fade`, the shadow's fade with the car's height (`car_shadow`): gone
/// at 3 m up or on its side.
pub fn glow_alpha(alpha: u8, up_z: f32, fade: f32) -> u8 {
    let x = up_z.clamp(0.0, 1.0) * (1.0 - fade.clamp(0.0, 1.0));
    (4 * (f32::from(alpha) * x).trunc() as i32).clamp(0, 255) as u8
}

/// The tubes' alpha (`0x60D7F0`): `min(254, 2 trunc(A fade))`, the fade
/// with the camera's distance.
pub fn tube_alpha(alpha: u8, fade: f32) -> u8 {
    (2 * (f32::from(alpha) * fade.clamp(0.0, 1.0)).trunc() as i32).clamp(0, 254) as u8
}

/// The engine neon's half-width (`0x7A6738`) and its halo's: 10 times as
/// wide at `trunc(A x 0.3)` (`0x7A65F8`, `0x7A65FC`).
pub const ENGINE_HALF_WIDTH: f32 = 0.0175;
pub const ENGINE_HALO: (f32, f32) = (10.0, 0.3);
/// The trunk neon's (`0x7A6740`), its halo 3.5 times at `trunc(A x 0.35)`
/// (`0x7A65E8`, `0x7A65EC`).
pub const TRUNK_HALF_WIDTH: f32 = 0.0225;
pub const TRUNK_HALO: (f32, f32) = (3.5, 0.35);

/// An engine or trunk tube's alpha (`0x60D7F0` with `0x615A10`'s scale):
/// `min(254, 2 trunc(A fade open))`, `open` the hood's or trunk's open
/// fraction (`0x434610`), so a shut one shows nothing.
pub fn inner_alpha(alpha: u8, fade: f32, open: f32) -> u8 {
    let scale = fade.clamp(0.0, 1.0) * open.max(0.0);
    (2 * (f32::from(alpha) * scale).trunc() as i32).clamp(0, 254) as u8
}

/// A halo's colour: the tube's with alpha `trunc(A x factor)`.
pub fn halo_colour([r, g, b, a]: [u8; 4], factor: f32) -> [u8; 4] {
    [
        r,
        g,
        b,
        (f32::from(a) * factor).trunc().clamp(0.0, 255.0) as u8,
    ]
}

/// `0x615A10`'s fade by the tube's distance from the eye (`NEON.md` A.8):
/// whole to 10 m (`0x7A6744`), gone at 75 m (`0x7A6748`).
pub fn tube_fade(distance: f32) -> f32 {
    ((75.0 - distance) / 65.0).clamp(0.0, 1.0)
}

/// The one clock every car's neon pulses on (`0x86518C`, the game's time),
/// and whether this frame writes the cars' colours: the colour's block
/// (`0x622772..0x622D25`) runs inside the car-shadow grid's pass, only with
/// the Car Shadow option above 0 (`0x622103`, `S13_LOOKS_SOUNDS.md` 1).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    pub seconds: f32,
    shadow_on: bool,
}

impl Clock {
    /// A frame of `dt` seconds; `shadow_on` the Car Shadow option above 0.
    pub fn advance(&mut self, dt: f32, shadow_on: bool) {
        self.seconds += dt;
        self.shadow_on = shadow_on;
    }
}

/// A car's own neon colour, its render object's `+0x358` (`NEON.md` A.3):
/// the build's 0, so no tube (`0x60D7F0` returns on alpha 0) and no glow,
/// until a frame draws the car (`0x620AE0`) with the Car Shadow option on;
/// with the option at 0 the car keeps the colour it last wrote, and a car
/// built while it is at 0 has none. Ours: the time it was last written
/// rather than the colour, so a neon fitted while the option is off shows
/// its own colours at that time rather than the last part's.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Written(Option<f32>);

impl Written {
    /// The car drawn this frame (`0x620AE0`, a projected size of 4 or more,
    /// `0x48ACB0`): its colour written from the clock while the option is
    /// on.
    pub fn draw(&mut self, clock: &Clock) {
        if clock.shadow_on {
            self.0 = Some(clock.seconds);
        }
    }

    /// Its neon's colour now: its pulse at the time last written, none
    /// before the first.
    pub fn colour(&self, [first, second]: [[u8; 4]; 2]) -> Option<[u8; 4]> {
        self.0.map(|seconds| colour(first, second, seconds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// INNER_NEON.md's tests: the engine's and trunk's tubes scale by the
    /// opening, shut nothing; the halo's alpha is the tube's times its
    /// factor.
    #[test]
    fn the_inner_neons_scale_by_the_opening() {
        assert_eq!(inner_alpha(64, 1.0, 0.0), 0);
        assert_eq!(inner_alpha(64, 1.0, 1.0), 128);
        assert_eq!(inner_alpha(200, 1.0, 1.0), 254);
        assert_eq!(inner_alpha(64, 0.5, 0.5), 32);
        assert_eq!(halo_colour([255, 0, 0, 64], ENGINE_HALO.1)[3], 19);
        assert_eq!(halo_colour([255, 0, 0, 64], TRUNK_HALO.1)[3], 22);
    }

    /// A steady neon (first and second alike, alpha 64) holds 64, or 65 on
    /// the flicker; a PULSE one (16 to 64) swings from 16 at a pulse's foot
    /// to 64 at its top, plus the flicker.
    #[test]
    fn a_pulse_neon_swings_its_alpha_alone() {
        let steady = [128, 0, 0, 64];
        for step in 0..400 {
            let c = colour(steady, steady, step as f32 * 0.01);
            assert_eq!(&c[..3], &[128, 0, 0]);
            assert!(c[3] == 64 || c[3] == 65, "{c:?}");
        }
        let (first, second) = ([0, 0, 128, 16], [0, 0, 128, 64]);
        assert_eq!(colour(first, second, 0.0), [0, 0, 128, 16]);
        // The top of a pulse: 4.7 t = pi / 2.
        let top = colour(first, second, std::f32::consts::FRAC_PI_2 / RATE);
        assert!(top[3] == 63 || top[3] == 64 || top[3] == 65, "{top:?}");
        // About one and a half pulses a second: the foot again at pi / 4.7.
        let foot = colour(first, second, std::f32::consts::PI / RATE);
        assert!(foot[3] <= 17, "{foot:?}");
    }

    /// `0x615A10`: whole at 10 m, half at 42.5 m, gone at 75 m.
    #[test]
    fn the_tubes_fade_from_10_to_75_m() {
        assert_eq!(tube_fade(10.0), 1.0);
        assert_eq!(tube_fade(42.5), 0.5);
        assert_eq!(tube_fade(75.0), 0.0);
        assert_eq!(tube_fade(3.0), 1.0);
    }

    /// `0x622103`: no colour before a car is first drawn with the shadow
    /// option on; with it off the colour stays where it was last written;
    /// back on, it reads the game's time again.
    #[test]
    fn the_shadow_option_holds_the_neon() {
        let pulse = [[255, 0, 0, 16], [255, 0, 0, 64]];
        let mut clock = Clock::default();
        let mut car = Written::default();
        clock.advance(0.1, false);
        car.draw(&clock);
        assert_eq!(car.colour(pulse), None);
        clock.advance(0.1, true);
        car.draw(&clock);
        let last = car.colour(pulse).unwrap();
        assert_eq!(last, colour(pulse[0], pulse[1], 0.2));
        for _ in 0..7 {
            clock.advance(0.05, false);
            car.draw(&clock);
            assert_eq!(car.colour(pulse), Some(last));
        }
        clock.advance(0.05, true);
        car.draw(&clock);
        assert_eq!(
            car.colour(pulse),
            Some(colour(pulse[0], pulse[1], clock.seconds))
        );
    }

    /// `NEON.md` A.3: each car keeps its own `+0x358`. One built while the
    /// option is at 0 has no colour, though the cars before it keep theirs;
    /// a car the view does not draw writes none either.
    #[test]
    fn a_car_built_with_the_option_off_has_no_neon() {
        let pulse = [[255, 0, 0, 16], [255, 0, 0, 64]];
        let mut clock = Clock::default();
        let mut old = Written::default();
        clock.advance(0.1, true);
        old.draw(&clock);
        clock.advance(0.1, false);
        let mut new = Written::default();
        old.draw(&clock);
        new.draw(&clock);
        assert_eq!(old.colour(pulse), Some(colour(pulse[0], pulse[1], 0.1)));
        assert_eq!(new.colour(pulse), None);
        // On again, only the drawn car writes.
        clock.advance(0.1, true);
        old.draw(&clock);
        assert_eq!(new.colour(pulse), None);
        new.draw(&clock);
        assert_eq!(new.colour(pulse), old.colour(pulse));
    }

    /// `NEON.md` A.7: a steady neon's glow is 255 upright on the ground, 204
    /// with the car's origin 0.6 m up (fade 0.2); none on its side or 3 m up.
    /// `0x60D7F0`: the tubes' alpha doubled, held to 254.
    #[test]
    fn the_glow_fades_up_and_over() {
        assert_eq!(glow_alpha(64, 1.0, 0.0), 255);
        assert_eq!(glow_alpha(64, 1.0, 0.2), 204);
        assert_eq!(glow_alpha(16, 1.0, 0.0), 64);
        assert_eq!(glow_alpha(64, 0.0, 0.0), 0);
        assert_eq!(glow_alpha(64, -1.0, 0.0), 0);
        assert_eq!(glow_alpha(64, 1.0, 1.0), 0);
        assert_eq!(tube_alpha(64, 1.0), 128);
        assert_eq!(tube_alpha(200, 1.0), 254);
        assert_eq!(tube_alpha(64, 0.5), 64);
    }
}
