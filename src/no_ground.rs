//! A car off every polygon (`0x604740`): what the original does with a car
//! whose place has no ground polygon under it, the building blocks its
//! collision leaves open included (`tools/research-noground/NOTES.md`).
//!
//! The original stands no wall there and has no kill plane, no world bounds
//! and no ground to fall back on: the wheels find nothing (`0x5E72E0` not
//! found, `0x59D250`'s -100) and the car falls. Every 32nd frame
//! (`0x7FB724`, `0x6048A0`), after the world's contact (`0x609CE0` calls
//! `0x604740` for every car of its list, the player, the racers and
//! traffic, `0x60A076`, after `0x5FFA50`), a car with a mover (`+0x28`)
//! asks its reset (`+0x96C`, `0x604928`) when, the collision grid of the
//! section holding its place attached (`0x5E68D0(car+0x5C4, pos, 0)`, the
//! context's grid `car+0x5CC`), no ground polygon holds its place, a metre
//! east of it nor a metre north of it, at any height (`0x5E7E80`: the query
//! at z 99999.1, its `found` alone). Out of every section no grid is
//! attached and nothing is asked.
//!
//! The car's next update (`0x6012B0`) spends the request by its role: the
//! player's reset (`0x6009A0`, `car_reset`), a racer's onto its controller's
//! road (`0x5FBED0`, `ai_test_race`), a traffic car re-placed on its lane
//! (`0x409770`) and, when the place it left has no ground (`0x5E7E80`
//! again), out of the world (`0x409960`).
//!
//! On Bayview's data the original's ground is the roads, lots and plazas:
//! every building block is open (`tools/research-noground/holes.py`). At
//! (-1545.8, 590.2), inside XB_Shore_HotelH, section C02's grid C22 is
//! attached 72.5 m inside its boundary and its 32 m cell holds no polygon,
//! so the original asks the reset of a car there within 32 frames. The
//! place it probes is the car's `+0x60`, the rigid body's position: its
//! centre of gravity in the world (`tools/research-run95/CAMERA.md`).
//!
//! Two more of the car's own resets sit beside it:
//! - **Under the ground** (`0x5ECBA0`, [`under_the_ground`]), in the car's
//!   update (`0x6012B0`, its descriptor's `+0x900` clear) after its mover's
//!   step and before the request is spent: with its body touching (the
//!   collision body's count, `[car+0x3C]+0x18`) and four wheels down
//!   (`+0x424`), the ground the original's query takes from its centre of
//!   gravity (`0x5E72E0` from `+0x60`, the section's grid) more than
//!   0.25 m (`0x784D28`) over the centre's height.
//! - **The lost route** (`0x604932`, [`route_check`]), in `0x604740` after
//!   the place on the race's route is kept (`0x5DA330(car+0x8D8, +0x60)`,
//!   `race_route::Place`): the place's road point (`+0x8E8`) more than
//!   5000 m (`0x7A5610`) from where it was asked (`+0x8E0`) asks the reset
//!   (the debug word `0x81CB88`, never written, being 0); more than 300 m
//!   (`0x7852A8`), on every 60th frame of a car with a mover, the place's
//!   point is forgotten so the next search is over every route
//!   (`0x5DA3D0`). Off every route the point is where it was asked, so in
//!   free roam (`0x88F298` holding none) neither is met.
//!
//! The frames are the world's (`0x7FB724`): one count for every car,
//! counted once a world frame with the 4000-tick clock (`0x57A17C`) and
//! from 0 when the world is made (`0x576CF0` from `0x5FF490`).

/// `0x6048A9`'s mask (`0x8000001F`): the frames the test runs on.
pub const PERIOD: i32 = 32;
/// `0x6048A6`: the counter's offset before the mask.
pub const PHASE: i32 = 7;
/// `0x784250`: how far east and north the second and third probes lie.
pub const STEP: f32 = 1.0;
/// `0x5E7EA7`'s immediate `0x47C34F8D`, 99999.1: the height `0x5E7E80`
/// queries from, over every polygon, so its `found` is any polygon at all.
pub const ANY_HEIGHT: f32 = f32::from_bits(0x47C3_4F8D);

/// `0x6048A0..0x6048B6`: whether the frame counter (`0x7FB724`) is one the
/// test runs on, `(frame + 7) % 32 == 0` in the counter's signed 32 bits
/// (the `and`, `jns`, `dec`, `or`, `inc` of a signed remainder).
pub fn due(frame: i64) -> bool {
    (frame as i32).wrapping_add(PHASE) % PERIOD == 0
}

/// The three places `0x604740` probes: the car's place (`+0x60`), a metre
/// east (`0x6048E2`) and a metre north (`0x604905`), each sum an `f32`.
pub fn probes(at: [f32; 2]) -> [[f32; 2]; 3] {
    [at, [at[0] + STEP, at[1]], [at[0], at[1] + STEP]]
}

/// `0x6048BF..0x604928`: with a grid `attached` at the car's place, whether
/// no probe finds ground (`found`, `0x5E7E80` in that grid), the probes
/// asked in order and the first found ending the test, as the original's.
pub fn off_every_polygon(
    attached: bool,
    found: &mut dyn FnMut([f32; 2]) -> bool,
    at: [f32; 2],
) -> bool {
    attached && probes(at).into_iter().all(|probe| !found(probe))
}

/// `0x604740`'s whole test: on a frame it runs on, a car with a mover whose
/// place is off every polygon asks its reset.
pub fn asks_reset(frame: i64, mover: bool, off: &mut dyn FnMut() -> bool) -> bool {
    due(frame) && mover && off()
}

/// `0x784D28`: how far over the centre of gravity's height the ground
/// under it must be for the car to be under the ground.
pub const UNDER: f32 = 0.25;

/// `0x5ECBA0`: with the body touching and four wheels down, whether the
/// ground the original's query takes from the centre of gravity, `ground`
/// (none found: never), is over the centre's height `z` by more than
/// [`UNDER`]. The sum and the comparison in the x87's precision
/// (`fld`, `fadd`, `fcompp`); the query only when the first two hold.
pub fn under_the_ground(
    body_touching: bool,
    wheels_down: usize,
    z: f32,
    ground: &mut dyn FnMut() -> Option<f32>,
) -> bool {
    body_touching
        && wheels_down == 4
        && ground().is_some_and(|height| f64::from(height) > f64::from(z) + f64::from(UNDER))
}

/// `0x7A5610`: a place's road point this far from where it was asked
/// loses the route.
pub const LOST: f32 = 5000.0;
/// `0x7852A8`: this far, the place's point is sought again.
pub const STRAYED: f32 = 300.0;
/// `0x6049A8`: the frames it is sought again on, every 60th.
pub const SEEK_PERIOD: i32 = 60;

/// What `0x604932..0x6049BB` does with a car's place on the race's route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteCheck {
    /// Nothing.
    Keep,
    /// Over [`LOST`]: its reset asked (`0x60496D`).
    Reset,
    /// Over [`STRAYED`] on a 60th frame with a mover: the place's point
    /// forgotten (`0x5DA3D0`).
    Seek,
}

/// `0x604932`: the place's road point `point` against where it was asked,
/// `query`, the distance in the x87's precision (`fsqrt`), strictly over
/// each line; the frame's remainder signed (`cdq`, `idiv`).
pub fn route_check(frame: i64, mover: bool, query: [f32; 2], point: [f32; 2]) -> RouteCheck {
    let dx = f64::from(query[0]) - f64::from(point[0]);
    let dy = f64::from(query[1]) - f64::from(point[1]);
    let distance = (dx * dx + dy * dy).sqrt();
    if distance > f64::from(LOST) {
        RouteCheck::Reset
    } else if distance > f64::from(STRAYED) && (frame as i32) % SEEK_PERIOD == 0 && mover {
        RouteCheck::Seek
    } else {
        RouteCheck::Keep
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The frames: 25, 57, 89 and so on, every 32nd from the 25th; the
    /// counter's negative values as the signed remainder gives them.
    #[test]
    fn it_runs_every_32nd_frame_from_the_25th() {
        let due_frames: Vec<i64> = (0..100).filter(|&f| due(f)).collect();
        assert_eq!(due_frames, vec![25, 57, 89]);
        assert!(due(-7));
        assert!(!due(-6));
        assert!(due(-39));
        // The counter wraps in its 32 bits.
        assert!(due(i64::from(i32::MAX) - 6));
        assert!(due(i64::from(u32::MAX) + 1 + 25));
    }

    /// Ground at any one probe keeps the car; the probes stop at the first
    /// found, in the original's order; no grid asks nothing.
    #[test]
    fn a_car_is_off_only_with_no_polygon_at_all_three_probes() {
        let mut asked = Vec::new();
        let mut none = |p: [f32; 2]| {
            asked.push(p);
            false
        };
        assert!(off_every_polygon(true, &mut none, [10.0, -5.0]));
        assert_eq!(asked, vec![[10.0, -5.0], [11.0, -5.0], [10.0, -4.0]]);

        let mut asked = Vec::new();
        let mut east = |p: [f32; 2]| {
            asked.push(p);
            p[0] > 10.5
        };
        assert!(!off_every_polygon(true, &mut east, [10.0, -5.0]));
        assert_eq!(asked, vec![[10.0, -5.0], [11.0, -5.0]]);

        let mut north = |p: [f32; 2]| p[1] > -4.5;
        assert!(!off_every_polygon(true, &mut north, [10.0, -5.0]));
        let mut never = |_: [f32; 2]| -> bool { panic!("no grid: no probe") };
        assert!(!off_every_polygon(false, &mut never, [10.0, -5.0]));
    }

    /// Under the ground only with the body touching, four wheels down and
    /// the ground found over the centre by more than a quarter metre; the
    /// query only once the first two hold.
    #[test]
    fn a_car_is_under_the_ground_only_touching_on_four_wheels() {
        let mut asked = 0;
        let over = |h: f32| move || -> Option<f32> { Some(h) };
        assert!(under_the_ground(true, 4, 10.0, &mut over(10.3)));
        assert!(!under_the_ground(true, 4, 10.0, &mut over(10.25)));
        assert!(!under_the_ground(true, 4, 10.0, &mut over(9.5)));
        assert!(!under_the_ground(true, 4, 10.0, &mut || None));
        let mut counted = || {
            asked += 1;
            Some(20.0)
        };
        assert!(!under_the_ground(false, 4, 10.0, &mut counted));
        assert!(!under_the_ground(true, 3, 10.0, &mut counted));
        assert_eq!(asked, 0);
        // Exactly a quarter over is not under (`test ah, 0x41`: equal
        // skips), the sum in the x87's precision.
        let z = 3000.1_f32;
        assert!(!under_the_ground(true, 4, z, &mut || Some(z + 0.25)));
        assert!(under_the_ground(true, 4, z, &mut || Some(z + 0.251)));
    }

    /// The lost route: over 5000 m at once on any frame; over 300 m the
    /// point forgotten only on a 60th frame with a mover; the point where
    /// it was asked (off every route) never.
    #[test]
    fn the_route_is_lost_past_5000_m_and_sought_again_past_300() {
        let at = [100.0, -50.0];
        assert_eq!(route_check(7, true, at, at), RouteCheck::Keep);
        assert_eq!(
            route_check(7, false, at, [100.0, 4950.5]),
            RouteCheck::Reset
        );
        assert_eq!(route_check(60, true, at, [100.0, 4949.0]), RouteCheck::Seek);
        assert_eq!(route_check(61, true, at, [100.0, 4949.0]), RouteCheck::Keep);
        assert_eq!(
            route_check(120, false, at, [100.0, 4949.0]),
            RouteCheck::Keep
        );
        assert_eq!(route_check(0, true, at, [100.0, 250.0]), RouteCheck::Keep);
        assert_eq!(route_check(-60, true, at, [400.5, -50.0]), RouteCheck::Seek);
        assert_eq!(route_check(120, true, at, [400.0, -50.0]), RouteCheck::Keep);
    }

    /// Off the frame, or with no mover, the place is never probed.
    #[test]
    fn only_a_car_with_a_mover_on_its_frame_is_tested() {
        let mut probed = 0;
        let mut off = || {
            probed += 1;
            true
        };
        assert!(!asks_reset(24, true, &mut off));
        assert!(!asks_reset(25, false, &mut off));
        assert!(asks_reset(25, true, &mut off));
        assert_eq!(probed, 1);
    }
}
