//! A queued placement waits for the ground under it (run 0338's World Map
//! teleport, which set the car over no ground and flipped it).
//!
//! **The original** moves the car only once the streamer has the place. A
//! relocation runs through the loading controller (`0x6038E0` state 1,
//! `HUD_World_Loading.fng`). It services the streamer (`0x88EB00`,
//! `0x5E86E0`) until its check (`0x5D6160`) says every section is in. Only
//! then is the car placed (`0x5FBED0` -> `0x5F52C0` -> `0x5F5010` ->
//! `0x5F49F0`) on the ground under its four wheels: four ground queries
//! (`0x5E72E0`), and only four hits move it. So it never starts under the
//! ground or above ground that has not arrived.
//!
//! **The port** waited for one record: the nearest centre among the
//! sections holding the place (`VitaResidencyIndex::target_record_at_position`).
//! Sections overlap. Run 0338's drift (-1126, -591) is in E24, E26 and E27.
//! Its ground is E24's, and the wait took E27's. The car was set 1.2 m over
//! nothing (`TELEPORT_DROP`), fell for 0.4 s, and E24's and E26's ground
//! merged under and through it: two wheels down, launched at 4.7 m/s.
//!
//! **Here:** every record whose rectangle holds the place or one of its four
//! wheels' points (`VitaResidencyIndex::records_holding`, the queued
//! record first) is loaded, one at a time, and placing waits until all their
//! physics is in the merged world. If a record never comes, [`CAP_S`] after
//! the wait began the queued record alone is enough, as before (ours; the
//! original's loading screen has no limit). A teleport always goes through
//! the queue, so it is set on its four wheels; the placements made at once
//! (the long-press reset to the spawn, a shop's exit, the fall's recovery)
//! are made at once only with every one of their records in, and queue
//! otherwise.

/// How long a placement waits for every holding record before its own
/// record alone will do (ours).
pub const CAP_S: f32 = 8.0;

/// The place and the four wheels' points, yaw only (`wheels` the car's
/// `[forward, left]` offsets; `chassis_ground::place_car_point` with no
/// pitch or roll).
pub fn points(position: [f32; 2], heading: f32, wheels: [[f32; 2]; 4]) -> [[f32; 2]; 5] {
    let (sin, cos) = heading.sin_cos();
    let mut out = [position; 5];
    for (slot, [forward, left]) in out[1..].iter_mut().zip(wheels) {
        *slot = [
            position[0] + cos * forward - sin * left,
            position[1] + sin * forward + cos * left,
        ];
    }
    out
}

/// The records to wait for: the queued one first, then every other
/// holding a point.
pub fn holding(target: usize, others: Vec<usize>) -> Vec<usize> {
    let mut out = vec![target];
    out.extend(others.into_iter().filter(|&record| record != target));
    out
}

/// What a waiting placement does this frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wait {
    /// Every record in: place the car.
    Place,
    /// Ask this record's physics.
    Load(usize),
    /// Records are coming (loading, merging or waiting to retry).
    Hold,
}

/// The wait's step: `ready` a record's physics loaded and merged,
/// `askable` one that is neither loaded, loading nor waiting to retry.
/// Past [`CAP_S`] the first record (the queued one) alone places.
pub fn step(
    holding: &[usize],
    ready: impl Fn(usize) -> bool,
    askable: impl Fn(usize) -> bool,
    waited_s: f32,
) -> Wait {
    let Some(&first) = holding.first() else {
        return Wait::Place;
    };
    if holding.iter().all(|&record| ready(record)) || (waited_s >= CAP_S && ready(first)) {
        return Wait::Place;
    }
    match holding
        .iter()
        .copied()
        .find(|&record| !ready(record) && askable(record))
    {
        Some(record) => Wait::Load(record),
        None => Wait::Hold,
    }
}

/// How long the queued placement has waited: the clock starts again when
/// another place is queued.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Clock {
    key: Option<[f32; 2]>,
    since: f32,
}

impl Clock {
    /// Seconds since `queued` (its position) was first seen, `now` a
    /// running clock; 0 with nothing queued.
    pub fn waited(&mut self, queued: Option<[f32; 2]>, now: f32) -> f32 {
        if queued != self.key {
            self.key = queued;
            self.since = now;
        }
        if queued.is_some() {
            now - self.since
        } else {
            0.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheels_turn_with_the_heading() {
        let wheels = [[1.5, 0.8], [1.5, -0.8], [-1.3, 0.8], [-1.3, -0.8]];
        let level = points([10.0, 20.0], 0.0, wheels);
        assert_eq!(level[0], [10.0, 20.0]);
        assert!((level[1][0] - 11.5).abs() < 1e-5 && (level[1][1] - 20.8).abs() < 1e-5);
        let turned = points([10.0, 20.0], std::f32::consts::FRAC_PI_2, wheels);
        // Facing +Y: forward is +Y, left is -X.
        assert!((turned[1][0] - 9.2).abs() < 1e-5 && (turned[1][1] - 21.5).abs() < 1e-5);
        assert!((turned[4][0] - 10.8).abs() < 1e-5 && (turned[4][1] - 18.7).abs() < 1e-5);
    }

    /// Run 0338: queued for E27, its ground E24's, E26 holding it too.
    #[test]
    fn every_holding_record_is_waited_for_and_asked_in_turn() {
        let (e24, e26, e27) = (80, 82, 83);
        let holding = holding(e27, vec![e27, e24, e26]);
        assert_eq!(holding, vec![e27, e24, e26]);
        // E27 in, as run 0338 placed: not yet.
        let ready = |r: usize| r == e27;
        assert_eq!(step(&holding, ready, |_| true, 0.5), Wait::Load(e24));
        // E24 loading: E26 is asked.
        assert_eq!(step(&holding, ready, |r| r != e24, 0.5), Wait::Load(e26));
        // Both coming: hold.
        assert_eq!(step(&holding, ready, |_| false, 0.5), Wait::Hold);
        // All in: place.
        assert_eq!(step(&holding, |_| true, |_| false, 0.5), Wait::Place);
        // Past the cap the queued record alone places; without it, not.
        assert_eq!(step(&holding, ready, |_| false, CAP_S), Wait::Place);
        assert_eq!(
            step(&holding, |r| r == e24, |_| true, CAP_S),
            Wait::Load(e27)
        );
        assert_eq!(step(&[], |_| false, |_| true, 0.0), Wait::Place);
    }

    #[test]
    fn the_clock_starts_again_for_another_place() {
        let mut clock = Clock::default();
        assert_eq!(clock.waited(None, 3.0), 0.0);
        assert_eq!(clock.waited(Some([1.0, 2.0]), 4.0), 0.0);
        assert_eq!(clock.waited(Some([1.0, 2.0]), 6.5), 2.5);
        assert_eq!(clock.waited(Some([5.0, 2.0]), 7.0), 0.0);
        assert_eq!(clock.waited(Some([5.0, 2.0]), 8.0), 1.0);
        assert_eq!(clock.waited(None, 9.0), 0.0);
        assert_eq!(clock.waited(Some([5.0, 2.0]), 10.0), 0.0);
    }
}
