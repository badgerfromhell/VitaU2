//! The garage camera (item 65): the original's camera mover (`0x44CE00`,
//! timed by `0x44D190`) easing between the views `garage_views` holds, the
//! car turned on its turntable where `0x4A6670` stands it, and the part
//! the camera can centre on (ours: Developer > Screen > Shop
//! camera on the part).
//!
//! Everything is in the set's frame (`shop_set`): the platform's centre at
//! the origin, the camera looking along +y from about y = -4, z up.

use crate::garage_views::{self, View};

/// Where the car stands in the set: disc 0 of `0x7F45AC`'s three, where the
/// car lot's platform turns the chosen car and where every set's `DISC01`
/// stands (at y = 5.4377, `shopsetprobe`). The views aim there, 9.4 m from
/// the eye; a car at the origin, 4 m away, left every part the views show
/// out of the frame (`garageframe`).
pub const CAR_SPOT: [f32; 2] = [0.0, 5.4];

/// The eye's y the player's zoom holds it to (`0x44CE00` mode 1,
/// `0x78712C` and `0x787130`).
pub const EYE_Y_RANGE: [f32; 2] = [-6.5, -0.1];

/// `0x44D190`'s shortest move (`0x787118`), seconds.
const SHORTEST_MOVE: f32 = 0.3;
/// Its shortest while the front end's idle tour runs (`0x8363FC`).
pub const TOUR_MOVE: f32 = 10.0;

/// A part's box in the car's frame (x forward, y left, z up, from the
/// model's origin), for the camera to centre on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Focus {
    pub low: [f32; 3],
    pub high: [f32; 3],
    /// A part on both sides of the car (the skirts, a pair of wheels, the
    /// mirrors): the camera centres on the side facing it.
    pub sides: bool,
}

impl Focus {
    /// The point to centre on in the car's frame, the car turned to
    /// `heading` (radians) in the set.
    pub fn point(&self, heading: f32) -> [f32; 3] {
        let mut point: [f32; 3] =
            std::array::from_fn(|axis| 0.5 * (self.low[axis] + self.high[axis]));
        if self.sides {
            // The car's +y side faces the eye, down y, while its normal
            // (-sin, cos) points that way.
            point[1] = if heading.cos() < 0.0 {
                self.high[1]
            } else {
                self.low[1]
            };
        }
        point
    }
}

/// A point of the car's frame in the set: the car on [`CAR_SPOT`], turned
/// to `heading` (radians), its model's origin `lift` over the set's.
pub fn place(point: [f32; 3], heading: f32, lift: f32) -> [f32; 3] {
    let (sin, cos) = heading.sin_cos();
    [
        CAR_SPOT[0] + cos * point[0] - sin * point[1],
        CAR_SPOT[1] + sin * point[0] + cos * point[1],
        lift + point[2],
    ]
}

/// The camera mover: the view it eases from and to and how far, the point
/// it centres on, and the player's turn and zoom.
#[derive(Clone, Debug)]
pub struct Mover {
    pub class: usize,
    /// Where the ease starts, its look-at wherever the camera looked then.
    from: View,
    to: View,
    /// The point to centre on, in the car's frame (ours).
    focus: Option<[f32; 3]>,
    /// How far from `from` to `to`, 0 to 1, over `duration` seconds.
    blend: f32,
    duration: f32,
    /// The right stick's turn of the turntable, radians (ours).
    pub turn: f32,
    /// The right stick's move of the eye along y, metres (`0x44CE00` mode
    /// 1).
    pub zoom: f32,
    /// The idle tour runs (`0x8363FC`): every move takes [`TOUR_MOVE`] at
    /// least.
    pub touring: bool,
}

impl Mover {
    /// At the class's default view, which a shop opens on.
    pub fn new(class: usize) -> Self {
        let view = garage_views::DEFAULT[class.min(1)];
        Self {
            class,
            from: view,
            to: view,
            focus: None,
            blend: 1.0,
            duration: SHORTEST_MOVE,
            turn: 0.0,
            zoom: 0.0,
            touring: false,
        }
    }

    /// The ease, `0x44CE00`'s cosine.
    fn eased(&self) -> f32 {
        (1.0 - (std::f32::consts::PI * self.blend.clamp(0.0, 1.0)).cos()) * 0.5
    }

    /// The turntable now, degrees, turning the shorter way round
    /// (`0x4C1D40`).
    fn turntable(&self) -> f32 {
        let turn = (self.to.turntable - self.from.turntable + 540.0).rem_euclid(360.0) - 180.0;
        self.from.turntable + turn * self.eased()
    }

    /// The car's heading in the set, radians: the turntable and the
    /// player's turn.
    pub fn heading(&self) -> f32 {
        self.turntable().to_radians() + self.turn
    }

    /// Whether the ease has ended.
    #[cfg(test)]
    fn settled(&self) -> bool {
        self.blend >= 1.0
    }

    /// The view now; its look-at on the part while there is one, which
    /// follows the car as it turns.
    pub fn current(&self, lift: f32) -> View {
        let f = self.eased();
        let lerp = |a: f32, b: f32| a + (b - a) * f;
        let heading = self.heading();
        let look = match self.focus {
            Some(point) => place(point, heading, lift),
            None => self.to.look,
        };
        View {
            slot: self.to.slot,
            turntable: self.turntable(),
            rate: self.to.rate,
            fov: lerp(self.from.fov, self.to.fov),
            look: std::array::from_fn(|axis| lerp(self.from.look[axis], look[axis])),
            eye: std::array::from_fn(|axis| lerp(self.from.eye[axis], self.to.eye[axis])),
        }
    }

    /// Moves to `view`, or stays on the view it has where the original has
    /// none (`0x4A55E0`), centring on `focus` if given; `dt` is the frame's,
    /// which `0x44D190` times the eye's and the look-at's moves by. The move
    /// takes the largest of the turntable's turn, the field of view's
    /// change over `dt x 50` and the eye's and the look-at's moves over
    /// `2.2 x dt`, times 0.0055 s, and at least 0.3 s.
    pub fn aim(&mut self, view: Option<View>, focus: Option<Focus>, lift: f32, dt: f32) {
        let to = view.unwrap_or(self.to);
        let heading = to.turntable.to_radians() + self.turn;
        let point = focus.map(|focus| focus.point(heading));
        if to == self.to && point == self.focus {
            return;
        }
        let from = self.current(lift);
        let look = match point {
            Some(point) => place(point, heading, lift),
            None => to.look,
        };
        let distance = |a: [f32; 3], b: [f32; 3]| {
            ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
        };
        let dt = dt.max(1e-3);
        let turn = ((to.turntable - from.turntable + 540.0).rem_euclid(360.0) - 180.0).abs();
        let longest = turn
            .max((to.fov - from.fov).abs() / (dt * 50.0))
            .max(distance(from.look, look) / (2.2 * dt))
            .max(distance(from.eye, to.eye) / (2.2 * dt));
        self.duration = (longest * 0.0055).max(if self.touring {
            TOUR_MOVE
        } else {
            SHORTEST_MOVE
        });
        self.from = from;
        self.to = to;
        self.focus = point;
        self.blend = 0.0;
    }

    /// Whether the move has arrived (`0x444DC0`).
    pub fn arrived(&self) -> bool {
        self.blend >= 1.0
    }

    /// Moves the ease on by `dt` seconds.
    pub fn advance(&mut self, dt: f32) {
        self.blend = (self.blend + dt / self.duration.max(0.01)).min(1.0);
    }

    /// The camera's eye and look-at in the set, and its field of view in
    /// degrees, the player's zoom on the eye's y.
    pub fn camera(&self, lift: f32) -> ([f32; 3], [f32; 3], f32) {
        let current = self.current(lift);
        let mut eye = current.eye;
        // Every view of the original's stands behind the range's near end; the
        // windshield's decal view (ours, `decal_view`) stands past it.
        eye[1] = (eye[1] + self.zoom).clamp(EYE_Y_RANGE[0], EYE_Y_RANGE[1].max(eye[1]));
        (eye, current.look, current.fov)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A point's place on the Vita's screen, -1 to 1 edge to edge, through
    /// a camera at `eye` looking at `look` with the original's field of
    /// view `fov`, widened as `main.rs`'s `scene_fov_y` widens it.
    fn on_screen(eye: [f32; 3], look: [f32; 3], fov: f32, point: [f32; 3]) -> [f32; 2] {
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let dot = |a: [f32; 3], b: [f32; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let unit = |a: [f32; 3]| {
            let length = dot(a, a).sqrt();
            [a[0] / length, a[1] / length, a[2] / length]
        };
        let forward = unit(sub(look, eye));
        let right = unit([forward[1], -forward[0], 0.0]);
        let up = [
            right[1] * forward[2] - right[2] * forward[1],
            right[2] * forward[0] - right[0] * forward[2],
            right[0] * forward[1] - right[1] * forward[0],
        ];
        let half_x = (fov * 78.67 / 71.52).to_radians() * 0.5;
        let half_x = half_x.tan();
        let half_y = half_x * 544.0 / 960.0;
        let d = sub(point, eye);
        let depth = dot(d, forward);
        [dot(d, right) / depth / half_x, dot(d, up) / depth / half_y]
    }

    /// The 240SX's stock parts, out of its geometry (`shopsetprobe`), and
    /// its model's origin over the disc: the wheels' radius less their ride
    /// height on the disc's 0.16.
    const FRONT_BUMPER: Focus = Focus {
        low: [1.04, -0.8, -0.03],
        high: [2.34, 0.8, 0.42],
        sides: false,
    };
    const HOOD: Focus = Focus {
        low: [0.86, -0.7, 0.41],
        high: [2.16, 0.7, 0.65],
        sides: false,
    };
    const FRONT_WHEELS: Focus = Focus {
        low: [1.08, -0.92, -0.23],
        high: [1.70, 0.92, 0.39],
        sides: true,
    };
    const LIFT: f32 = 0.16 + 0.234;

    fn settled(view: View, focus: Option<Focus>) -> Mover {
        let mut mover = Mover::new(0);
        mover.aim(Some(view), focus, LIFT, 1.0 / 60.0);
        mover.advance(10.0);
        mover
    }

    /// On the disc the original's views show their parts: the front bumper,
    /// the hood and the front brake's wheel land inside the frame, where
    /// the car at the set's origin put them past its edges.
    #[test]
    fn the_views_frame_their_parts_on_the_disc() {
        for (slot, part) in [(1, FRONT_BUMPER), (9, HOOD), (27, FRONT_WHEELS)] {
            let view = garage_views::lookup(0, false, slot, None).expect("a view");
            let mover = settled(view, None);
            let (eye, look, fov) = mover.camera(LIFT);
            let heading = mover.heading();
            let centre = place(part.point(heading), heading, LIFT);
            let screen = on_screen(eye, look, fov, centre);
            assert!(
                screen[0].abs() < 0.5 && screen[1].abs() < 0.5,
                "slot {slot} at {screen:?}"
            );
            let at_origin = [centre[0] - CAR_SPOT[0], centre[1] - CAR_SPOT[1], centre[2]];
            let before = on_screen(eye, look, fov, at_origin);
            assert!(
                before[0].abs() > 1.0 || before[1].abs() > 1.0,
                "slot {slot} at the origin {before:?}"
            );
        }
    }

    /// Centred on the part (ours), the part's point sits in the middle of
    /// the frame once the ease ends, and a wheel's point is the face toward
    /// the eye.
    #[test]
    fn the_camera_centres_on_the_part() {
        for (slot, part) in [(1, FRONT_BUMPER), (29, FRONT_WHEELS)] {
            let view = garage_views::lookup(0, false, slot, None).expect("a view");
            let mover = settled(view, Some(part));
            let (eye, look, fov) = mover.camera(LIFT);
            let heading = mover.heading();
            let centre = place(part.point(heading), heading, LIFT);
            let screen = on_screen(eye, look, fov, centre);
            assert!(
                screen[0].abs() < 1e-3 && screen[1].abs() < 1e-3,
                "{screen:?}"
            );
        }
        // The rims' view turns the car's right side (-y) to the eye.
        let rims = garage_views::lookup(0, false, 29, None).expect("the rims' view");
        let point = FRONT_WHEELS.point(rims.turntable.to_radians());
        assert!((point[1] + 0.92).abs() < 1e-6);
    }

    /// A slot the table has no view for keeps the view; the ease starts
    /// where the camera is and lasts at least 0.3 s.
    #[test]
    fn a_slot_without_a_view_keeps_the_last() {
        let bumper = garage_views::lookup(0, false, 1, None).expect("a view");
        let mut mover = settled(bumper, None);
        assert_eq!(garage_views::lookup(0, false, 163, None), None);
        mover.aim(None, None, LIFT, 1.0 / 60.0);
        assert!(mover.settled());
        assert!(close(mover.current(LIFT), bumper));
        let hood = garage_views::lookup(0, false, 9, None).expect("a view");
        mover.aim(Some(hood), None, LIFT, 1.0 / 60.0);
        assert!(close(mover.current(LIFT), bumper));
        mover.advance(0.29);
        assert!(!mover.settled());
        mover.advance(10.0);
        assert!(close(mover.current(LIFT), hood));
    }

    /// Two views the same to a thousandth, the turntable round the circle.
    fn close(a: View, b: View) -> bool {
        let near = |x: f32, y: f32| (x - y).abs() < 1e-3;
        let turn = (a.turntable - b.turntable + 540.0).rem_euclid(360.0) - 180.0;
        turn.abs() < 1e-3
            && near(a.fov, b.fov)
            && (0..3).all(|axis| near(a.look[axis], b.look[axis]) && near(a.eye[axis], b.eye[axis]))
    }
}
