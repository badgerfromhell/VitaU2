//! The draft: a car in another's slipstream (`car+0x4DC`, research note N54 a,
//! read from `SPEED2.EXE`).
//!
//! **Who writes it** (`0x609CE0`, the cars' update): before each car's own
//! update, every car of the session (`0x890080`: the players, the racers and
//! the traffic) takes `0x5EBD80`'s sum; only the players and racers
//! (`[0, +0x18)` of the session's list) are counted as leaders, traffic
//! never.
//!
//! **One leader** (`0x5EBC20`, the follower `ECX`, the leader its argument):
//!
//! - nothing behind a leader under 1 m/s (`+0x430`, `0x8023D8`);
//! - the gap `d`, leader less follower (`+0x60`), its length `|d|` within
//!   `1e-5` to 60 m (`0x7845A0`, `0x8023EC`), both ends kept;
//! - the leader's velocity (`+0x70`) as a unit (`0x43CF10`: `(1, 0, 0)`
//!   when it is zero), its cosine with `d` over `|d|`, and of that the share
//!   past 0.95 (`0x7A55B8`): `t = (cos - 0.95) / (1 - 0.95)`, nothing under
//!   0 (a cone of about 18 degrees behind the leader's travel);
//! - the slipstream's length: the leader's speed on the graph `0x89CF30`
//!   (four points at `0x8023D0`, set by `0x77ECA0`: 0 m to 1 m/s, 10 m at
//!   5 m/s, 60 m at 150 m/s), times `t`; under `1e-5` nothing;
//! - the share of that length the gap takes, clamped to 0..1 (`0x401090`),
//!   on the table `0x8023F0` (six values at `0x802194` from 0 to 1, a step
//!   of 0.2: 1, 0.9, 0.75, 0.55, 0.3, 0).
//!
//! **The sum** (`0x5EBD80`): every leader but the car itself, in the
//! session's order, stopping once the sum reaches 0.9 (`0x7A55BC`), at most
//! 0.9.
//!
//! **Who reads it:** the aerodynamics' drag times `1 - draft` (`0x599170`
//! and `0x5A3380` write it to the aero object's `+0xC`, which `0x59E620`
//! multiplies into the drag), the racers' available acceleration
//! (`0x4038D0`, `1 - C+0x4DC`) and the style points' drafting (node 36,
//! `0x56F720`).
//!
//! Ours: the arithmetic in `f32` (the original's x87 keeps the sums in
//! extended precision until each store).

/// `0x7A55BC`: the most draft a car takes.
pub const CAP: f32 = 0.9;
/// `0x8023D8`: a leader's least speed, m/s.
pub const LEAST_SPEED: f32 = 1.0;
/// `0x7845A0`: the least gap, m, and the least slipstream length.
pub const NEAR: f32 = f32::from_bits(0x3727_C5AC);
/// `0x8023EC`: the longest gap, m.
pub const REACH: f32 = 60.0;
/// `0x7A55B8`: the cosine the cone starts at.
pub const CONE: f32 = f32::from_bits(0x3F73_3333);
/// `0x8023D0`: the slipstream's length (m) by the leader's speed (m/s).
pub const LENGTH: [(f32, f32); 4] = [(0.0, 0.0), (1.0, 0.0), (5.0, 10.0), (150.0, 60.0)];
/// `0x802194`: the draft by the share of the length the gap takes.
pub const FALLOFF: [f32; 6] = [
    1.0,
    f32::from_bits(0x3F66_6666),
    0.75,
    f32::from_bits(0x3F0C_CCCD),
    f32::from_bits(0x3E99_999A),
    0.0,
];
/// `0x787594`: a graph segment narrower than this takes its midpoint.
const FLAT: f32 = f32::from_bits(0x3586_37BD);

/// A car as the draft reads it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Car {
    /// `+0x60`.
    pub position: [f32; 3],
    /// `+0x70`.
    pub velocity: [f32; 3],
    /// `+0x430`: the speed, m/s.
    pub speed: f32,
}

/// `0x576790` on `0x89CF30`: the slipstream's length at a leader's speed,
/// linear between the points, the end points' values outside them.
pub fn length(speed: f32) -> f32 {
    let points = &LENGTH;
    let last = points.len() - 1;
    if speed <= points[0].0 {
        return points[0].1;
    }
    if speed >= points[last].0 {
        return points[last].1;
    }
    for pair in points.windows(2) {
        let ((x0, y0), (x1, y1)) = (pair[0], pair[1]);
        if speed < x0 || speed >= x1 {
            continue;
        }
        let (dx, dy) = (x1 - x0, y1 - y0);
        if dx.abs() <= FLAT {
            return y0 + dy * 0.5;
        }
        return y0 + dy * ((speed - x0) / dx);
    }
    points[0].1
}

/// `0x5764D0` on `0x8023F0`: the falloff table, six values over 0 to 1
/// (its minimum 0 at `+4`, its scale 5 at `+0xC`), linear between them.
pub fn falloff(share: f32) -> f32 {
    let u = (share - 0.0) * 5.0;
    let index = u as i32;
    if index < 0 || u < 0.0 {
        return FALLOFF[0];
    }
    let last = FALLOFF.len() - 1;
    if index as usize >= last {
        return FALLOFF[last];
    }
    let mut base = index as f32;
    if base > u {
        base -= 1.0;
    }
    let frac = u - base;
    (1.0 - frac) * FALLOFF[index as usize] + frac * FALLOFF[index as usize + 1]
}

/// `0x43CF10`: a unit vector, `(1, 0, 0)` for a zero one.
fn unit(v: [f32; 3]) -> [f32; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let inverse = 1.0 / length;
    [v[0] * inverse, v[1] * inverse, v[2] * inverse]
}

/// `0x5EBC20`: the draft `follower` takes from `leader`.
pub fn pair(follower: &Car, leader: &Car) -> f32 {
    if !(leader.speed >= LEAST_SPEED) {
        return 0.0;
    }
    let d = [
        leader.position[0] - follower.position[0],
        leader.position[1] - follower.position[1],
        leader.position[2] - follower.position[2],
    ];
    let gap = (d[0] * d[0] + d[2] * d[2] + d[1] * d[1]).sqrt();
    if gap.clamp(NEAR, REACH) != gap {
        return 0.0;
    }
    let u = unit(leader.velocity);
    let cosine = (u[2] * d[2] + u[1] * d[1] + d[0] * u[0]) / gap;
    let t = (cosine - CONE) / (1.0 - CONE);
    if t < 0.0 {
        return 0.0;
    }
    let reach = length(leader.speed) * t;
    if !(reach >= NEAR) {
        return 0.0;
    }
    falloff((gap / reach).clamp(0.0, 1.0))
}

/// `0x5EBD80`: car `index`'s draft from the `leaders` (the players and the
/// racers, in the session's order; `index` is skipped when it is one of
/// them).
pub fn draft(follower: &Car, index: Option<usize>, leaders: &[Car]) -> f32 {
    let mut sum = 0.0f32;
    for (k, leader) in leaders.iter().enumerate() {
        if Some(k) != index {
            sum += pair(follower, leader);
        }
        if sum >= CAP {
            return CAP;
        }
    }
    sum.min(CAP)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1.0e-4
    }

    fn leader(x: f32, speed: f32) -> Car {
        Car {
            position: [x, 0.0, 0.0],
            velocity: [speed, 0.0, 0.0],
            speed,
        }
    }

    #[test]
    fn the_constants_are_the_executables() {
        assert!(close(NEAR, 1.0e-5));
        assert!(close(CONE, 0.95));
        assert!(close(FALLOFF[1], 0.9));
        assert!(close(FALLOFF[3], 0.55));
        assert!(close(FALLOFF[4], 0.3));
        assert!(close(FLAT, 1.0e-6));
    }

    #[test]
    fn the_slipstream_grows_with_the_leaders_speed() {
        assert_eq!(length(-1.0), 0.0);
        assert_eq!(length(0.0), 0.0);
        assert_eq!(length(1.0), 0.0);
        assert!(close(length(3.0), 5.0));
        assert!(close(length(5.0), 10.0));
        assert!(close(length(77.5), 35.0));
        assert_eq!(length(150.0), 60.0);
        assert_eq!(length(400.0), 60.0);
    }

    #[test]
    fn the_falloff_runs_from_one_at_the_bumper_to_none_at_the_end() {
        assert_eq!(falloff(-0.5), 1.0);
        assert_eq!(falloff(0.0), 1.0);
        assert!(close(falloff(0.1), 0.95));
        assert!(close(falloff(0.2), 0.9));
        assert!(close(falloff(0.5), 0.65));
        assert!(close(falloff(0.9), 0.15));
        assert_eq!(falloff(1.0), 0.0);
        assert_eq!(falloff(3.0), 0.0);
    }

    /// Five metres behind a car at 30 m/s: 18.6 m of slipstream, a gap of
    /// 0.2685 of it, 0.849 of the drag taken.
    #[test]
    fn right_behind_a_fast_leader_the_draft_is_strong() {
        let follower = Car::default();
        let d = pair(&follower, &leader(5.0, 30.0));
        let reach = 10.0 + 25.0 * 50.0 / 145.0;
        let u = 5.0 / reach * 5.0;
        let expected = 0.9 * (2.0 - u) + 0.75 * (u - 1.0);
        assert!(close(d, expected), "{d} {expected}");
        assert!(close(d, 0.8486), "{d}");
    }

    #[test]
    fn no_draft_beside_behind_too_far_or_too_slow() {
        let follower = Car::default();
        // The leader too slow.
        assert_eq!(pair(&follower, &leader(5.0, 0.9)), 0.0);
        // The leader behind the follower.
        assert_eq!(pair(&follower, &leader(-5.0, 30.0)), 0.0);
        // Past 60 m.
        assert_eq!(pair(&follower, &leader(60.5, 150.0)), 0.0);
        // On top of it.
        assert_eq!(pair(&follower, &leader(0.0, 30.0)), 0.0);
        // Beside: 30 degrees off its travel is outside the cone.
        let side = Car {
            position: [
                5.0 * 30f32.to_radians().cos(),
                5.0 * 30f32.to_radians().sin(),
                0.0,
            ],
            velocity: [30.0, 0.0, 0.0],
            speed: 30.0,
        };
        assert_eq!(pair(&follower, &side), 0.0);
        // Past the slipstream's end at 30 m/s.
        assert_eq!(pair(&follower, &leader(19.0, 30.0)), 0.0);
    }

    /// Within the cone the length shrinks toward its edge.
    #[test]
    fn the_cone_shortens_the_slipstream_off_the_line() {
        let follower = Car::default();
        let angle = 10f32.to_radians();
        let off = Car {
            position: [5.0 * angle.cos(), 5.0 * angle.sin(), 0.0],
            velocity: [30.0, 0.0, 0.0],
            speed: 30.0,
        };
        let t = (angle.cos() - CONE) / (1.0 - CONE);
        let reach = length(30.0) * t;
        let expected = falloff((5.0 / reach).clamp(0.0, 1.0));
        assert!(close(pair(&follower, &off), expected));
        assert!(pair(&follower, &off) < pair(&follower, &leader(5.0, 30.0)));
    }

    /// A stopped leader's velocity points along x (`0x43CF10`), though its
    /// speed must still pass 1 m/s.
    #[test]
    fn a_zero_velocity_points_along_x() {
        let follower = Car::default();
        let still = Car {
            position: [5.0, 0.0, 0.0],
            velocity: [0.0; 3],
            speed: 30.0,
        };
        assert!(close(
            pair(&follower, &still),
            pair(&follower, &leader(5.0, 30.0))
        ));
    }

    #[test]
    fn the_sum_skips_the_car_and_stops_at_the_cap() {
        let follower = Car::default();
        let one = leader(5.0, 30.0);
        assert!(close(draft(&follower, None, &[one]), 0.8486));
        assert_eq!(draft(&follower, Some(0), &[one]), 0.0);
        assert_eq!(draft(&follower, None, &[one, one]), CAP);
        assert_eq!(draft(&follower, Some(1), &[one, one, one]), CAP);
        assert_eq!(draft(&follower, None, &[]), 0.0);
    }
}
