//! How a drawn frame's time becomes the player's physics steps (item 152,
//! `tools/research-physics-step/REPORT.md`).
//!
//! The original has no fixed step. `0x57EAD0` takes the frame's own time,
//! clamped to 0.05 s, and `0x609CE0` steps every car by it once a frame; the
//! car's mover (`0x5B72D0`) then cuts it into trunc(dt / 0.0044) + 1 equal
//! substeps. The port's car takes its steps at most 1/120 s long, each cut
//! into the tyres' own substeps of at most 4.4 ms (`car_tyre`), so a frame
//! here is k = ceil(dt x 120) equal steps of dt / k: the frame's whole time,
//! nothing carried, at 30 and 60 fps substeps of exactly 1/240 s as the
//! original's. Developer > Handling model > Step per frame, On; off, the
//! fixed 1/120 s steps and their carried remainder.

/// The longest step: the port's collision and suspension run once a step,
/// as often as they ran under the fixed steps.
pub const MAX_STEP: f32 = 1.0 / 120.0;

/// The frame's steps and their length for `seconds` of game time: none for
/// none, else k = ceil(seconds / `MAX_STEP`) of seconds / k.
pub fn plan(seconds: f32) -> (usize, f32) {
    if seconds <= 0.0 {
        return (0, 0.0);
    }
    // A hair under a whole number of steps is that number, not one more.
    let steps = ((seconds / MAX_STEP) - 1.0e-4).ceil().max(1.0) as usize;
    (steps, seconds / steps as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frame-to-step mapping at the frame rates the device runs: the
    /// whole frame in steps no longer than 1/120, the tyres' substeps 1/240
    /// at 30 and 60 fps.
    #[test]
    fn a_frame_is_its_own_time_in_steps_of_at_most_1_120() {
        for (fps, want) in [
            (60.0f32, 2usize),
            (45.0, 3),
            (30.0, 4),
            (25.0, 5),
            (20.0, 6),
        ] {
            let dt = 1.0 / fps;
            let (steps, h) = plan(dt);
            assert_eq!(steps, want, "{fps} fps");
            assert!(h <= MAX_STEP + 1.0e-7, "{fps} fps: {h}");
            assert!((h * steps as f32 - dt).abs() < 1.0e-6, "{fps} fps");
            // The tyres' substeps (`car_tyre`, ceil(h / 0.0044)).
            let sub = (h / 0.0044).ceil();
            if fps == 60.0 || fps == 30.0 {
                assert!((h / sub - 1.0 / 240.0).abs() < 1.0e-6, "{fps} fps");
            }
        }
        // The frame clamp's 0.05 s: six steps.
        assert_eq!(plan(0.05).0, 6);
        assert_eq!(plan(0.0), (0, 0.0));
    }

    /// The Jump Camera's slow motion (`0x5EA280`, 0.4): every frame steps,
    /// as the original's, where the fixed steps skipped one frame in five
    /// at 60 fps and took 1 and 2 in turn at 30.
    #[test]
    fn slow_motion_steps_every_frame() {
        for fps in [60.0f32, 30.0] {
            let dt = 0.4 / fps;
            let (steps, h) = plan(dt);
            assert_eq!(steps, if fps == 60.0 { 1 } else { 2 }, "{fps} fps");
            assert!((h * steps as f32 - dt).abs() < 1.0e-7);
        }
        // The fixed steps' pattern, for the record.
        let mut carried = 0.0f32;
        let pattern: Vec<u32> = (0..5)
            .map(|_| {
                carried += 0.4 / 60.0;
                let mut n = 0;
                while carried >= MAX_STEP {
                    carried -= MAX_STEP;
                    n += 1;
                }
                n
            })
            .collect();
        assert!(pattern.contains(&0), "{pattern:?}");
    }
}
