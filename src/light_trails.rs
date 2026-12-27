//! The original's Light Trails (item 215; `0x870CE0`, on by default from
//! hardware tier 3). With Light Glow (`0x870CE4`) on too, `0x5CB565` sends
//! the coronas through `0x5CBB00`: into a target of their own (`0x86F2E4`,
//! the frame's size) that keeps what was drawn before, each rendered frame
//! times (120, 90, 170) / 255 ([`crate::bloom::FADE`]), and the target is
//! added to the picture; so a lamp leaves a trail, the blue the longest.
//! With it off the coronas are drawn on the picture itself. Read from
//! `SPEED2.EXE`.
//!
//! **The target** is Over Bright's S (`bloom`, `vita_bloom.c`), which stood
//! for it already: half the frame's size each way (ours; the original's is
//! full), so nothing is allocated for the trails. The coronas are drawn into
//! it before Over Bright's glow is, as the original's are.
//!
//! **The time** (ours): the original's fade is one step a rendered frame,
//! with no measure of time, so its trails are as long as its frame rate is
//! low. At the 60 frames a second the port takes as the PC's elsewhere,
//! [`Rates::over`] takes a frame of any length: the fade is the step's power,
//! and what is drawn into the target is scaled so that a lamp held still is
//! as bright as at 60 ([`Rates::gain`]).
//!
//! **Cuts**: the original clears the target when it is made (`0x5BB840`) and
//! never again; a cut's, a teleport's or a pause's old light fades out of it
//! in some ten frames, a sixth of a second. By the clock a load's length
//! takes it all, and a frame that did not draw the target the frame before
//! starts it from nothing.
//!
//! **What is in front of a corona** (ours): the original draws them with
//! the world's depth on its target; the half-size one has none here, and
//! loading the display's at its four samples costs 8 MB of reads. The
//! display's scene writes each corona's depth instead, as a code ([`code`])
//! in the frame's alpha, nearest first through its own depth test: a pixel
//! ends with the farthest corona in view there, and a corona nearer than that
//! is in view there too. `shaders/trail_f.cg` compares the two.
//!
//! Not in a shop's set, whose previewed lamps are drawn directly, nor in an
//! intro whose Depth of Field has the frame's alpha.

use crate::bloom::FADE;
use crate::world_flares::FlareQuad;

/// The frames a second the original's fade is taken at.
pub const RATE: f32 = 60.0;

/// A frame's fade of the target and the scale of what is drawn into it, red,
/// green and blue.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rates {
    pub fade: [f32; 3],
    pub gain: [f32; 3],
}

impl Rates {
    /// For a frame `seconds` after the last; without `kept` the target holds
    /// nothing worth keeping, as after any length of time.
    pub fn over(seconds: f32, kept: bool) -> Self {
        let step = FADE.map(|channel| f32::from(channel) / 255.0);
        let steps = seconds.max(0.0) * RATE;
        let fade = step.map(|step| if kept { step.powf(steps) } else { 0.0 });
        let gain = std::array::from_fn(|k| (1.0 - fade[k]) / (1.0 - step[k]));
        Self { fade, gain }
    }
}

/// The camera's axes as the coronas' corners take them.
#[derive(Clone, Copy, Debug)]
pub struct View {
    pub eye: [f32; 3],
    pub right: [f32; 3],
    pub up: [f32; 3],
    pub forward: [f32; 3],
}

/// The furthest depth with a code of its own, metres: past the coronas' last
/// (200 m, `world_flares`).
const REACH: f32 = 256.0;

/// A depth's code in the frame's alpha, 1 to 255, no less for a farther
/// one; 0 is a pixel with no corona in view. Finer near the camera: 28 cm
/// at 5 m, a metre at 60 m.
pub fn code(depth: f32) -> u8 {
    let share = (depth.max(0.0) / REACH).min(1.0).sqrt();
    1 + (share * 254.0) as u8
}

/// The most coronas a frame's trails take: their corners' indices are 16
/// bits.
pub const MOST: usize = 2048;
/// The textures a corona may have (`world_flares::FlareLayer::texture`).
pub const TEXTURES: usize = 3;

/// The frame's coronas for the two draws. `quads` is sorted by texture;
/// `positions` (x, y, z, u, v) and `lights` (`R | G << 8 | B << 16 | code <<
/// 24`) take four corners each; `indices` twelve each: first every corona's
/// two triangles nearest first, for the depth's codes, then again in the
/// textures' order. How many coronas each texture has. The three are only
/// written, the frame's pool being slow to read back.
pub fn fill(
    quads: &mut [FlareQuad],
    view: &View,
    positions: &mut [[f32; 5]],
    lights: &mut [u32],
    indices: &mut [u16],
) -> [usize; TEXTURES] {
    quads.sort_unstable_by_key(|quad| quad.texture);
    let mut counts = [0usize; TEXTURES];
    // A counting sort by the codes: where each code's coronas start.
    let mut starts = [0u16; 257];
    let depth_of = |quad: &FlareQuad| -> f32 {
        (0..3)
            .map(|axis| (quad.center[axis] - view.eye[axis]) * view.forward[axis])
            .sum()
    };
    let corners = positions
        .chunks_exact_mut(4)
        .zip(lights.chunks_exact_mut(4));
    for (quad, (positions, lights)) in quads.iter().zip(corners) {
        let code = code(depth_of(quad));
        starts[usize::from(code) + 1] += 1;
        if let Some(count) = counts.get_mut(usize::from(quad.texture)) {
            *count += 1;
        }
        let [r, g, b] = quad.color.map(u32::from);
        lights.fill(r | g << 8 | b << 16 | u32::from(code) << 24);
        for (corner, (across, upward, u, v)) in positions.iter_mut().zip([
            (-1.0f32, 1.0f32, 0.0f32, 0.0f32),
            (1.0, 1.0, 1.0, 0.0),
            (1.0, -1.0, 1.0, 1.0),
            (-1.0, -1.0, 0.0, 1.0),
        ]) {
            let place = |axis: usize| {
                quad.center[axis]
                    + (view.right[axis] * across + view.up[axis] * upward * quad.stretch)
                        * quad.half_size
            };
            *corner = [place(0), place(1), place(2), u, v];
        }
    }
    for code in 1..starts.len() {
        starts[code] += starts[code - 1];
    }
    let triangles = |quad: usize| {
        let first = (quad * 4) as u16;
        [0u16, 1, 2, 0, 2, 3].map(|corner| first + corner)
    };
    let (nearest, by_texture) = indices.split_at_mut(quads.len() * 6);
    for (index, (quad, slot)) in quads.iter().zip(by_texture.chunks_exact_mut(6)).enumerate() {
        slot.copy_from_slice(&triangles(index));
        let start = &mut starts[usize::from(code(depth_of(quad)))];
        let at = usize::from(*start) * 6;
        *start += 1;
        nearest[at..at + 6].copy_from_slice(&triangles(index));
    }
    counts
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The original's step at its rate, whole; the same light a second and
    /// the same brightness held still at any frame rate; nothing kept over
    /// a load.
    #[test]
    fn a_trail_is_as_long_and_as_bright_at_any_frame_rate() {
        let step = FADE.map(|channel| f32::from(channel) / 255.0);
        let sixty = Rates::over(1.0 / 60.0, true);
        for k in 0..3 {
            assert!((sixty.fade[k] - step[k]).abs() < 1.0e-5);
            assert!((sixty.gain[k] - 1.0).abs() < 1.0e-5);
        }
        // Red, green and blue of a lamp held still: 1.89, 1.55 and 3.
        let still = |rates: Rates, k: usize| rates.gain[k] / (1.0 - rates.fade[k]);
        for (k, bright) in [1.888_9f32, 1.545_5, 3.0].into_iter().enumerate() {
            for fps in [15.0f32, 20.0, 30.0, 45.0, 60.0, 120.0] {
                let rates = Rates::over(1.0 / fps, true);
                assert!((still(rates, k) - bright).abs() < 1.0e-3, "{fps} {k}");
                // A tenth of a second's fade, in one frame or in many.
                let whole = rates.fade[k].powf(0.1 * fps);
                assert!((whole - step[k].powf(6.0)).abs() < 1.0e-4, "{fps} {k}");
            }
        }
        // A sixth of a second leaves blue 2%, the others nothing to see.
        let sixth = Rates::over(1.0 / 6.0, true).fade;
        assert!(sixth[0] < 0.001 && sixth[1] < 0.001 && sixth[2] < 0.02);
        for rates in [Rates::over(3.0, true), Rates::over(1.0 / 30.0, false)] {
            for k in 0..3 {
                assert!(rates.fade[k] < 1.0 / 255.0);
                assert!((rates.gain[k] - 1.0 / (1.0 - step[k])).abs() < 1.0e-3);
            }
        }
        // No time, nothing moves.
        assert_eq!(Rates::over(0.0, true).fade, [1.0; 3]);
        assert_eq!(Rates::over(-1.0, true).gain, [0.0; 3]);
    }

    /// The codes keep the depths' order from the camera to past the last
    /// corona, never the empty pixel's 0.
    #[test]
    fn a_farther_corona_has_no_less_a_code() {
        let mut last = 0u8;
        for step in 0..4000 {
            let code = code(step as f32 * 0.1);
            assert!(code >= last && code >= 1);
            last = code;
        }
        assert_eq!(code(-1.0), 1);
        assert_eq!(code(1.0e9), 255);
        // Told apart: 20 cm at 5 m, 1.3 m at 100 m, 2 m at 200 m.
        assert!(code(5.0) < code(5.3));
        assert!(code(100.0) < code(101.7));
        assert!(code(197.0) < code(199.5));
    }

    fn quad(center: [f32; 3], texture: u8, red: u8) -> FlareQuad {
        FlareQuad {
            center,
            half_size: 0.5,
            stretch: 1.0,
            color: [red, 20, 10],
            alpha: 255,
            texture,
        }
    }

    const VIEW: View = View {
        eye: [10.0, 0.0, 1.0],
        right: [1.0, 0.0, 0.0],
        up: [0.0, 0.0, 1.0],
        forward: [0.0, 1.0, 0.0],
    };

    /// What the display's alpha and the target's test find at one pixel all
    /// of `depths` cover, the world standing at `wall` metres.
    fn seen(depths: &[f32], wall: f32) -> Vec<bool> {
        let mut nearest: Vec<usize> = (0..depths.len()).collect();
        nearest.sort_by_key(|&k| code(depths[k]));
        let mut alpha = 0u8;
        for &k in &nearest {
            if depths[k] <= wall {
                alpha = code(depths[k]);
            }
        }
        depths.iter().map(|&depth| alpha >= code(depth)).collect()
    }

    /// A corona behind the wall is not in view though a nearer one's pixel
    /// is the same.
    #[test]
    fn the_farthest_in_view_answers_for_the_rest() {
        let depths = [12.0, 40.0, 5.0, 90.0];
        assert_eq!(seen(&depths, 1000.0), [true; 4]);
        assert_eq!(seen(&depths, 41.0), [true, true, true, false]);
        assert_eq!(seen(&depths, 20.0), [true, false, true, false]);
        assert_eq!(seen(&depths, 2.0), [false; 4]);
    }

    /// The corners are the direct draw's, the first indices nearest first,
    /// the second each texture's together.
    #[test]
    fn the_coronas_are_laid_out_for_both_draws() {
        let mut quads = [
            quad([10.0, 50.0, 4.0], 2, 1),
            quad([12.0, 8.0, 1.0], 0, 2),
            quad([10.0, 120.0, 6.0], 0, 3),
            quad([9.0, 20.0, 1.0], 2, 4),
        ];
        let mut positions = [[0.0f32; 5]; 16];
        let mut lights = [0u32; 16];
        let mut indices = [0u16; 48];
        let counts = fill(&mut quads, &VIEW, &mut positions, &mut lights, &mut indices);
        assert_eq!(counts, [2, 0, 2]);
        assert!(quads
            .windows(2)
            .all(|pair| pair[0].texture <= pair[1].texture));
        let red = |index: u16| (lights[usize::from(index)] & 0xFF) as u8;
        // Nearest first: 8, 20, 50 and 120 m.
        let order: Vec<u8> = indices[..24].iter().step_by(6).map(|&i| red(i)).collect();
        assert_eq!(order, [2, 4, 1, 3]);
        for (quad, slot) in quads.iter().zip(indices[24..].chunks_exact(6)) {
            assert!(slot.iter().all(|&i| red(i) == quad.color[0]));
            assert_eq!([slot[0], slot[2]], [slot[3], slot[4]]);
            let depth = quad.center[1];
            assert_eq!((lights[usize::from(slot[0])] >> 24) as u8, code(depth));
            assert_eq!(lights[usize::from(slot[0])] >> 8 & 0xFFFF, 20 | 10 << 8);
        }
        let [x, y, z] = quads[0].center;
        assert_eq!(positions[0], [x - 0.5, y, z + 0.5, 0.0, 0.0]);
        assert_eq!(positions[2], [x + 0.5, y, z - 0.5, 1.0, 1.0]);
        // None.
        let none = fill(&mut [], &VIEW, &mut [], &mut [], &mut []);
        assert_eq!(none, [0; TEXTURES]);
    }

    /// The program weighs by the code as `code` packs it, the doubling and
    /// the gain in one.
    #[test]
    fn the_programs_carry_the_layout() {
        let vertex = include_str!("../shaders/trail_v.cg");
        for name in ["aPosition", "aTexcoord", "aLight", "wvp"] {
            assert!(vertex.contains(name), "{name}");
        }
        let fragment = include_str!("../shaders/trail_f.cg");
        for name in ["uScale", "vLight.a - 0.5f / 255.0f", "960.0f", "544.0f"] {
            assert!(fragment.contains(name), "{name}");
        }
    }
}
