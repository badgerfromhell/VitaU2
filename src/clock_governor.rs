//! Developer > Screen > Clock speed's Dynamic (item 62, ours):
//! the Vita's clocks stepped up while the frames sag under 30 a second and
//! back down while they run well over it, so the heat, the battery and the
//! frame rate can be weighed on the device. The levels are 0, the clocks the
//! game started at; 1, the CPU at 444 MHz and the GPU at 166; 2, everything
//! at the highest a game may ask for. The smoothing and the delays are the
//! frame hold's (`frame_hold`), and so is the relapse: a level eased down
//! that the frames want back soon after waits twice as long the next time.

/// The frame rate Dynamic holds.
pub const TARGET_FPS: f32 = 30.0;
/// Over this, held, a level eases down.
pub const EASE_FPS: f32 = 45.0;
/// Seconds under [`TARGET_FPS`] before a level goes up: a hitch is not a sag.
pub const RAISE_AFTER_S: f32 = 1.5;
/// The ease's first and longest delays, seconds.
pub const EASE_AFTER_S: f32 = 10.0;
pub const EASE_AFTER_MAX_S: f32 = 120.0;
/// A change waits this long after the last, for the frames to show it.
pub const SETTLE_S: f32 = 2.0;
/// A raise this soon after an ease doubles the ease's delay.
const RELAPSE_S: f32 = 20.0;
const SMOOTHING_S: f32 = 0.5;
/// The highest level.
pub const TOP: usize = 2;

/// The clocks of levels 1 and 2, in MHz: the CPU's, the bus's, the GPU's
/// and the GPU crossbar's. Level 0 is the start's own.
pub const RAISED: [[i32; 4]; 2] = [[444, 222, 166, 111], [444, 222, 222, 166]];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Governor {
    level: usize,
    frame_ms: f32,
    low: f32,
    high: f32,
    since_change: f32,
    since_ease: f32,
    ease_after: f32,
}

impl Governor {
    /// Dynamic taken up at `level`.
    pub fn new(level: usize) -> Self {
        Self {
            level: level.min(TOP),
            frame_ms: 0.0,
            low: 0.0,
            high: 0.0,
            since_change: 0.0,
            since_ease: f32::INFINITY,
            ease_after: EASE_AFTER_S,
        }
    }

    pub fn level(&self) -> usize {
        self.level
    }

    /// The smoothed frame rate.
    pub fn fps(&self) -> f32 {
        if self.frame_ms > 0.0 {
            1000.0 / self.frame_ms
        } else {
            0.0
        }
    }

    /// One frame of `frame_ms` over `dt` seconds; the new level when it
    /// changed.
    pub fn step(&mut self, frame_ms: f32, dt: f32) -> Option<usize> {
        if dt <= 0.0 || !frame_ms.is_finite() || frame_ms <= 0.0 {
            return None;
        }
        self.frame_ms = if self.frame_ms > 0.0 {
            self.frame_ms + (frame_ms - self.frame_ms) * (1.0 - (-dt / SMOOTHING_S).exp())
        } else {
            frame_ms
        };
        self.since_change += dt;
        self.since_ease += dt;
        let fps = self.fps();
        if fps < TARGET_FPS {
            self.low += dt;
            self.high = 0.0;
        } else if fps > EASE_FPS {
            self.high += dt;
            self.low = 0.0;
        } else {
            self.low = 0.0;
            self.high = 0.0;
        }
        if self.since_ease > RELAPSE_S * 3.0 {
            self.ease_after = EASE_AFTER_S;
        }
        if self.since_change < SETTLE_S {
            return None;
        }
        if self.low >= RAISE_AFTER_S && self.level < TOP {
            if self.since_ease < RELAPSE_S {
                self.ease_after = (self.ease_after * 2.0).min(EASE_AFTER_MAX_S);
            }
            self.level += 1;
            self.low = 0.0;
            self.high = 0.0;
            self.since_change = 0.0;
            return Some(self.level);
        }
        if self.high >= self.ease_after && self.level > 0 {
            self.level -= 1;
            self.low = 0.0;
            self.high = 0.0;
            self.since_change = 0.0;
            self.since_ease = 0.0;
            return Some(self.level);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(governor: &mut Governor, fps: f32, seconds: f32) -> Vec<usize> {
        let dt = 1.0 / fps;
        let mut changes = Vec::new();
        let mut t = 0.0;
        while t < seconds {
            if let Some(level) = governor.step(1000.0 / fps, dt) {
                changes.push(level);
            }
            t += dt;
        }
        changes
    }

    /// A sag raises the clocks a level at a time, a settle apart; frames well
    /// over the target ease them back; a hitch moves nothing.
    #[test]
    fn a_sag_raises_and_plenty_eases() {
        let mut governor = Governor::new(0);
        assert!(run(&mut governor, 40.0, 5.0).is_empty());
        assert_eq!(governor.step(200.0, 0.2), None);
        assert!(run(&mut governor, 40.0, 2.0).is_empty());
        assert_eq!(run(&mut governor, 24.0, 2.5), vec![1]);
        // Still sagging: the second level a settle later.
        assert_eq!(run(&mut governor, 24.0, 4.0), vec![2]);
        assert!(run(&mut governor, 24.0, 5.0).is_empty());
        // Between the two: nothing moves.
        assert!(run(&mut governor, 38.0, 30.0).is_empty());
        assert_eq!(run(&mut governor, 55.0, 11.0), vec![1]);
        assert_eq!(run(&mut governor, 55.0, 11.0), vec![0]);
        assert_eq!(governor.level(), 0);
    }

    /// Eased down and wanted back at once: the next ease waits twice as long.
    #[test]
    fn a_relapse_doubles_the_ease() {
        let mut governor = Governor::new(1);
        assert_eq!(run(&mut governor, 55.0, 11.0), vec![0]);
        assert_eq!(run(&mut governor, 24.0, 2.5), vec![1]);
        assert!(run(&mut governor, 55.0, 12.0).is_empty());
        assert_eq!(run(&mut governor, 55.0, 10.0), vec![0]);
    }
}
