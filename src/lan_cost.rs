//! What a LAN race's session costs the frame (item 203; ours, for the
//! runs): the wait for the session's lock, and the time of its step (this
//! player's car sent, the others' taken), of its pump (the sockets, the
//! room, its events) and of the names over the cars. Each frame's parts are
//! summed, and a line written every [`EVERY`] frames with each part's mean
//! and worst frame.

use std::time::Instant;

/// The parts, in the line's order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    /// Every wait for the session's lock, the pump's and the step's.
    Lock,
    Step,
    Pump,
    Names,
}

const NAMES: [&str; 4] = ["lock", "step", "pump", "names"];
/// The frames of a line: five seconds or so of a race.
pub const EVERY: u32 = 150;

#[derive(Clone, Copy, Debug, Default)]
pub struct Cost {
    frames: u32,
    /// This frame's, the line's sums and its worst frames, microseconds.
    now: [u64; 4],
    sum: [u64; 4],
    worst: [u64; 4],
    /// The worst frame's whole.
    whole: u64,
}

impl Cost {
    fn add(&mut self, part: Part, us: u64) {
        self.now[part as usize] += us;
    }

    /// The time since `since` put to `part`, the next part's from now.
    pub fn lap(&mut self, part: Part, since: &mut Instant) {
        let now = Instant::now();
        self.add(part, now.duration_since(*since).as_micros() as u64);
        *since = now;
    }

    /// The frame ended; the line once [`EVERY`] have.
    pub fn frame(&mut self) -> Option<String> {
        let now = std::mem::take(&mut self.now);
        for (k, us) in now.into_iter().enumerate() {
            self.sum[k] += us;
            self.worst[k] = self.worst[k].max(us);
        }
        self.whole = self.whole.max(now.iter().sum());
        self.frames += 1;
        if self.frames < EVERY {
            return None;
        }
        let done = std::mem::take(self);
        let frames = f64::from(done.frames);
        let mut line = format!(
            "frame ms over {} frames, mean/worst: all {:.3}/{:.3}",
            done.frames,
            done.sum.iter().sum::<u64>() as f64 / frames / 1000.0,
            done.whole as f64 / 1000.0
        );
        for (k, name) in NAMES.iter().enumerate() {
            line.push_str(&format!(
                ", {name} {:.3}/{:.3}",
                done.sum[k] as f64 / frames / 1000.0,
                done.worst[k] as f64 / 1000.0
            ));
        }
        Some(line)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_has_each_parts_mean_and_worst_frame_and_starts_again() {
        let mut cost = Cost::default();
        for frame in 0..EVERY {
            // Two waits in a frame are one frame's; the pump's own spike.
            cost.add(Part::Lock, 10);
            cost.add(Part::Lock, 30);
            cost.add(Part::Step, 200);
            cost.add(Part::Pump, if frame == 7 { 1600 } else { 100 });
            let line = cost.frame();
            assert_eq!(line.is_some(), frame + 1 == EVERY);
            if let Some(line) = line {
                assert_eq!(
                    line,
                    "frame ms over 150 frames, mean/worst: all 0.350/1.840, \
                     lock 0.040/0.040, step 0.200/0.200, pump 0.110/1.600, \
                     names 0.000/0.000"
                );
            }
        }
        assert_eq!(cost.frames, 0);
        assert!(cost.frame().is_none());
    }
}
