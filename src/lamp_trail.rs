//! The nitrous's light trails (item 68): while the car boosts, its lamps
//! are drawn again along where it was over the last frames (`0x61AE90`).
//!
//! Once a frame `0x61AD80` moves a ring of three on and keeps the car's
//! matrix in the next slot. `0x61AE90` then walks three segments of the ring
//! (the slots after the newest, in the order its counter 3, 2, 1 gives
//! them) in eight steps each (`0x802920`), the car's matrix of a segment's
//! first slot put at each step's place, and draws the lamps there with the
//! headlamps off (`0x615630`'s flag 8) at `0.5 x fill` (`0x784260`). It runs
//! only with Light Glow on, a car moving on (`+0x42C` over 0), and the
//! nitrous boosting (`0x5ECDB0`); for every car of `0x890080`, so a racer's
//! too, which also trails at a half (`0x7A675C`) while it is offered for an
//! outrun (`render +0x208C`) or leads one, boosting or not ([`intensity`]).
//!
//! The ring starts again after a jump of over 20 m, a teleport or a reset,
//! which the original would draw as a trail across the gap (ours).

/// `0x802920`: the steps a segment.
pub const STEPS: usize = 8;

/// `0x784260`: the lamps' intensity is the fill times this.
pub const FILL_SCALE: f32 = 0.5;

/// A move of more than this in a frame starts the ring again, m (ours).
pub const JUMP: f32 = 20.0;

/// `0x7A675C`: the lamps' intensity on a trail drawn without the boost.
pub const MARKED: f32 = 0.5;

/// `0x61AE90`'s rule for one car (`0x61AFE6..0x61B07E`): the trail's lamps'
/// intensity, or none. Drawn while the car moves on (`+0x42C` over 0) and
/// boosts (`0x5ECDB0`), at the bottle's `fill` (`0x5925B0`) times
/// [`FILL_SCALE`], or is `marked` (a racer offered for an outrun, or an
/// outrun's leading racer), at [`MARKED`]; the boost's share wins.
pub fn intensity(forward_speed: f32, boosting: bool, fill: f32, marked: bool) -> Option<f32> {
    if forward_speed > 0.0 {
        if boosting {
            Some(FILL_SCALE * fill)
        } else if marked {
            Some(MARKED)
        } else {
            None
        }
    } else {
        None
    }
}

/// The ring of the car's last three matrices, column-major 4 x 4 (the
/// translation in 12, 13 and 14).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Trail {
    matrices: [[f32; 16]; 3],
    index: usize,
    kept: usize,
}

fn place(matrix: &[f32; 16]) -> [f32; 3] {
    [matrix[12], matrix[13], matrix[14]]
}

impl Trail {
    /// `0x61AD80`: the next slot takes this frame's matrix.
    pub fn record(&mut self, matrix: [f32; 16]) {
        if self.kept > 0 {
            let last = place(&self.matrices[self.index]);
            let now = place(&matrix);
            let moved = (0..3)
                .map(|axis| (now[axis] - last[axis]).powi(2))
                .sum::<f32>();
            if moved > JUMP * JUMP {
                self.kept = 0;
            }
        }
        self.index = (self.index + 1) % 3;
        self.matrices[self.index] = matrix;
        self.kept = (self.kept + 1).min(3);
    }

    /// Forget the frames kept.
    pub fn clear(&mut self) {
        self.kept = 0;
    }

    /// `0x61AE90`'s placements, 24 once three frames are kept, none before.
    pub fn placements(&self) -> Vec<[f32; 16]> {
        if self.kept < 3 {
            return Vec::new();
        }
        let mut out = Vec::with_capacity(3 * STEPS);
        for segment in (1..=3).rev() {
            let at = self.index + segment;
            let from = (at + 1) % 3;
            let to = (at + 2) % 3;
            let (a, b) = (place(&self.matrices[from]), place(&self.matrices[to]));
            for step in 1..=STEPS {
                let t = step as f32 / STEPS as f32;
                let mut matrix = self.matrices[from];
                for axis in 0..3 {
                    matrix[12 + axis] = (b[axis] - a[axis]) * t + a[axis];
                }
                out.push(matrix);
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32) -> [f32; 16] {
        let mut matrix = [0.0; 16];
        matrix[0] = 1.0;
        matrix[5] = 1.0;
        matrix[10] = 1.0;
        matrix[15] = 1.0;
        matrix[12] = x;
        matrix
    }

    /// Three frames along a line give 24 places over their span, each
    /// segment from its first slot to its second; nothing before the
    /// third, and a jump starts again.
    #[test]
    fn three_frames_give_their_span() {
        let mut trail = Trail::default();
        trail.record(at(0.0));
        trail.record(at(1.0));
        assert!(trail.placements().is_empty());
        trail.record(at(2.0));
        let places = trail
            .placements()
            .iter()
            .map(|matrix| matrix[12])
            .collect::<Vec<_>>();
        assert_eq!(places.len(), 24);
        // Newest 2 m in slot index; the segments run 0 -> 1, 2 -> 0, 1 -> 2.
        assert_eq!(places[0], 0.125);
        assert_eq!(places[7], 1.0);
        assert_eq!(places[8], 1.75);
        assert_eq!(places[15], 0.0);
        assert_eq!(places[23], 2.0);
        assert!(places.iter().all(|x| (0.0..=2.0).contains(x)));
        trail.record(at(40.0));
        assert!(trail.placements().is_empty());
    }

    /// `0x61AE90`'s rule: the boost at half the fill, a marked car at a
    /// half, the boost first; nothing standing or rolling back.
    #[test]
    fn a_trail_is_the_boost_or_the_mark_moving_on() {
        assert_eq!(intensity(10.0, true, 0.8, false), Some(0.4));
        assert_eq!(intensity(10.0, true, 0.8, true), Some(0.4));
        assert_eq!(intensity(10.0, false, 0.8, true), Some(0.5));
        assert_eq!(intensity(10.0, false, 0.8, false), None);
        assert_eq!(intensity(0.0, true, 0.8, true), None);
        assert_eq!(intensity(-3.0, false, 0.8, true), None);
    }
}
