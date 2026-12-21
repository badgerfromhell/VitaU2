//! The dyno scene (N8 of `tools/research-next/NEXT.md`,
//! `n8_handover_spec.json`): where the car stands, the rollers under its
//! wheels and the dyno's own camera. Pure: the scene's wiring is `main.rs`'s.
//!
//! - **The place** (`0x4FF160`, `n8_scene_join_spec.json`): Region G's track
//!   4706, its `ForwardStartLine` marker (`0x6A56B90A`, x -1682.30,
//!   y -1957.06) the anchor `DynoEnter` plays from; the room is section 121
//!   (stream record 6, `A21`), whose floor, interior and dyno are its own.
//! - **The rollers** (`0x56D1A0`, `0x56E610`): four `XO_DYNOROLLERA_1A_01`
//!   models, one under each wheel: the wheel's x and z in the car's geometry
//!   from its origin, x pushed out 0.26 (`f32[0x79DB88]`, its sign turning
//!   each wheel) and z by -0.175 (`[0x79DB8C]`), through the car's matrix to
//!   the world; the height is the ground's there plus -0.175. Each turns by
//!   its wheel's speed times the frame's time (`0x56E6E0`); its draw angle
//!   is that times 10430.378 (`[0x78423C]`, radians to an angle word).
//! - **The camera** (kind 21: `0x452600`, `0x44F300`, `0x446740`): an orbit
//!   about the car's matrix as it stood at the camera's making, 7.2 m out
//!   (5 to 7.2), pitch `0x70A0` to `0x8150`, yaw from `0xE270`; the two
//!   stick axes turn it 128 angle units a tick at full deflection, two
//!   buttons zoom by 0.98 and 1.02 a frame. Its view is
//!   `base * Rz(yaw) * Ry(pitch + 0x8000) * T(distance, 0, 0) * Rx(0x4000)
//!   * Ry(0xC000)`, row vectors, as O4's matrices; ticks are 60 a second
//!   with the remainder carried.
//!
//! Not here: `DynoEnter` and `DynoExit`'s camera and car tracks (O7's NIS
//! player, item 157), the run controller's states (`0x56E6E0`, DYNO.md 5.1)
//! with the car held on the rollers (mover 1, spring 150, damping 15), and
//! the rollers' model in the cook.

use crate::ai_driver::sine16;
use crate::test_track::{Kind, Marker};

/// Track 4706, the dyno (`0x4FF160`).
pub const TRACK: u32 = 4706;
/// The rollers' model (`0x56D050`, the string at `0x79DC1C`).
pub const ROLLER_MODEL: &str = "XO_DYNOROLLERA_1A_01";
/// `f32[0x79DB88]`: a roller's sideways push from its wheel.
pub const ROLLER_SIDE: f32 = 0.26;
/// `f32[0x79DB8C]`: a roller's height and its push along the car.
pub const ROLLER_HEIGHT: f32 = -0.175;
/// `f32[0x78423C]`: radians to an angle word.
pub const RADIANS_TO_WORD: f32 = 10_430.378;

/// `DynoEnter`'s anchor: track 4706's `ForwardStartLine`.
pub fn anchor(markers: &[Marker]) -> Option<&Marker> {
    markers
        .iter()
        .find(|marker| marker.track == TRACK && marker.kind == Kind::ForwardStartLine)
}

/// One roller's pose (`0x56D1A0`'s stores).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollerPose {
    /// Its x and z in the car's frame.
    pub local_x: f32,
    pub local_z: f32,
    /// Where the ground is asked for.
    pub query: [f32; 3],
    pub world: [f32; 3],
}

fn f(value: f64) -> f64 {
    f64::from(value as f32)
}

/// The four rollers under a car whose matrix (`+0x90`, row vectors, its
/// translation `[12..15]`) and position (`+0x60`) are given, its geometry's
/// origin and wheels in x and z, and the ground's height under each when
/// it was found (else the car's own height stands in).
pub fn roller_poses(
    matrix: &[f32; 16],
    car: [f32; 3],
    origin_xz: [f32; 2],
    wheels_xz: &[[f32; 2]; 4],
    ground: Option<[f32; 4]>,
) -> [RollerPose; 4] {
    let m = matrix.map(f64::from);
    let height = f64::from(ROLLER_HEIGHT);
    let mut side = f64::from(ROLLER_SIDE);
    std::array::from_fn(|i| {
        let [wx, wz] = wheels_xz[i].map(f64::from);
        let a = f(side + wx - f64::from(origin_xz[0]));
        // The first axis reads the still-wide z; the others its store.
        let wide = height + wz - f64::from(origin_xz[1]);
        let b = f(wide);
        let query: [f32; 3] = std::array::from_fn(|axis| {
            let along = if axis == 0 { wide } else { b };
            let rotated =
                f(((along * m[8 + axis] + a * m[axis]) + m[4 + axis] * 0.0) + m[12 + axis]);
            (rotated + f64::from(car[axis])) as f32
        });
        let mut world = query;
        let under = ground.map_or(f64::from(car[2]), |heights| f64::from(heights[i]));
        world[2] = (height + under) as f32;
        side = -side;
        RollerPose {
            local_x: a as f32,
            local_z: b as f32,
            query,
            world,
        }
    })
}

/// `0x56E6E0`: a roller's angle after a frame of its wheel turning at
/// `speed` (radians a second).
pub fn spin(angle: f32, speed: f32, dt: f32) -> f32 {
    angle - speed * dt
}

/// The angle word a roller is drawn at (`0x56E1D0`, truncated by
/// `0x75BED4` from the live wide product, so the product is taken in f64).
pub fn roller_word(angle: f32) -> u16 {
    (f64::from(angle) * f64::from(RADIANS_TO_WORD)) as i32 as u16
}

/// 4x4 row-vector matrices, O4's.
pub type Matrix = [f32; 16];

fn identity() -> Matrix {
    std::array::from_fn(|i| if i / 4 == i % 4 { 1.0 } else { 0.0 })
}

fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|at| {
        let (i, j) = (at / 4, at % 4);
        (0..4)
            .map(|k| f64::from(a[4 * i + k]) * f64::from(b[4 * k + j]))
            .sum::<f64>() as f32
    })
}

/// O4's rotation about axis 0, 1 or 2 by an angle word.
fn axis(id: usize, angle: u32) -> Matrix {
    let c = sine16(i64::from(angle) + 0x4000) as f32;
    let s = sine16(i64::from(angle)) as f32;
    match id {
        0 => [
            1.0, 0.0, 0.0, 0.0, 0.0, c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        1 => [
            c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
        _ => [
            c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ],
    }
}

/// A roller's model matrix (`0x56E1D0`, `0x56E280..0x56E5B8`): the turn
/// about the model's own y axis by the angle word, then the car's matrix
/// (`roller + 0x80`), the translation replaced by the roller's world place
/// and the last column 1. The cylinder lies along model y, across the car.
pub fn roller_matrix(angle: f32, car_matrix: &Matrix, position: [f32; 3]) -> Matrix {
    let mut matrix = multiply(&axis(1, u32::from(roller_word(angle))), car_matrix);
    matrix[12..15].copy_from_slice(&position);
    matrix[15] = 1.0;
    matrix
}

/// The camera's inputs (`0x44F2B0` binds these codes on both pads).
pub mod input {
    /// A stick axis, 0 to 255 with 128 at rest: turn about the car.
    pub const YAW: u8 = 0x48;
    pub const PITCH: u8 = 0x49;
    /// Buttons: in and out.
    pub const ZOOM_IN: u8 = 0x51;
    pub const ZOOM_OUT: u8 = 0x52;
}

/// `f32[0x784540]` and `[0x787AF0]`: a stick's rest and its scale.
const STICK_REST: f32 = 128.0;
const STICK_SCALE: f32 = 0.007_812_5;
/// The zoom's two steps (`0x446740`'s immediates).
const ZOOM_IN_STEP: f32 = 0.98;
const ZOOM_OUT_STEP: f32 = 1.02;
/// `f32[0x7EBEC4]`: angle units a tick at full deflection.
const TICK_UNITS: f32 = 128.0;
/// `f32[0x787590]` and `[0x7875BC]`: ticks a second and a tick's seconds.
const TICKS: f32 = 60.0;
const TICK_SECONDS: f32 = 1.0 / 60.0;

/// The dyno's camera (kind 21).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DynoCamera {
    pub distance: f32,
    pub maximum: f32,
    pub minimum: f32,
    pub multiplier: f32,
    pub pitch: u16,
    pub pitch_low: u16,
    pub pitch_high: u16,
    pub pitch_rate: f32,
    pub yaw: u16,
    pub yaw_rate: f32,
    /// `+0x70`: the car's inverse, taken at the making.
    pub base: Matrix,
}

/// What the camera shows: its view matrix, and its eye and forward in
/// the world.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct View {
    pub matrix: Matrix,
    pub eye: [f32; 3],
    pub forward: [f32; 3],
}

impl DynoCamera {
    /// `0x452600`: about the car at `car` (`+0x50`) with orientation
    /// `car_matrix` (`+0xD0`, row vectors).
    pub fn new(car: [f32; 3], car_matrix: &Matrix) -> Self {
        let mut base = identity();
        for r in 0..3 {
            for c in 0..3 {
                base[4 * r + c] = car_matrix[4 * c + r];
            }
        }
        for j in 0..3 {
            let wide = (0..3)
                .map(|i| -f64::from(car[i]) * f64::from(car_matrix[4 * j + i]))
                .sum::<f64>();
            base[12 + j] = wide as f32;
        }
        let distance = 7.2f32;
        Self {
            distance,
            maximum: distance,
            minimum: 5.0,
            multiplier: 1.0,
            pitch: 0x70A0,
            pitch_low: 0x70A0,
            pitch_high: 0x8150,
            pitch_rate: 0.0,
            yaw: 0xE270,
            yaw_rate: 0.0,
            base,
        }
    }

    fn rest(&mut self) {
        self.yaw_rate = 0.0;
        self.pitch_rate = 0.0;
        self.multiplier = 1.0;
    }

    /// `0x446740`: an input's new value; with no run (`run + 4` clear) the
    /// camera stands.
    pub fn input(&mut self, code: u8, value: u8, run: bool) {
        if !run {
            self.rest();
            return;
        }
        let stick = (f32::from(value) - STICK_REST) * STICK_SCALE;
        match code {
            input::YAW => self.yaw_rate = -stick,
            input::PITCH => self.pitch_rate = stick,
            input::ZOOM_IN => self.multiplier = if value != 0 { ZOOM_IN_STEP } else { 1.0 },
            input::ZOOM_OUT => self.multiplier = if value != 0 { ZOOM_OUT_STEP } else { 1.0 },
            _ => {}
        }
    }

    /// `0x44F300`: `ticks` sixtieths of a second on.
    pub fn update(&mut self, ticks: u32, run: bool) -> View {
        if !run {
            self.rest();
        }
        if self.multiplier.to_bits() != 1.0f32.to_bits() {
            let wide = f64::from(self.multiplier) * f64::from(self.distance);
            self.distance = wide as f32;
            if wide < f64::from(self.minimum) {
                self.distance = self.minimum;
            }
            if self.distance > self.maximum {
                self.distance = self.maximum;
            }
        }
        let scale = f64::from(ticks) * f64::from(TICK_UNITS);
        let yaw = (scale * f64::from(self.yaw_rate)).trunc() as i64;
        let pitch = (scale * f64::from(self.pitch_rate)).trunc() as i64;
        self.yaw = (i64::from(self.yaw) + yaw) as u16;
        self.pitch = ((i64::from(self.pitch) + pitch) as u16)
            .max(self.pitch_low)
            .min(self.pitch_high);
        let mut matrix = multiply(&self.base, &axis(2, u32::from(self.yaw)));
        matrix = multiply(&matrix, &axis(1, (u32::from(self.pitch) + 0x8000) & 0xFFFF));
        let mut out = identity();
        out[12] = self.distance;
        matrix = multiply(&matrix, &out);
        matrix = multiply(&matrix, &axis(0, 0x4000));
        matrix = multiply(&matrix, &axis(1, 0xC000));
        let eye = std::array::from_fn(|j| {
            -(((f64::from(matrix[12]) * f64::from(matrix[4 * j]))
                + f64::from(matrix[13]) * f64::from(matrix[4 * j + 1]))
                + f64::from(matrix[14]) * f64::from(matrix[4 * j + 2])) as f32
        });
        let column = [matrix[2], matrix[6], matrix[10]];
        let length = column
            .iter()
            .map(|v| v * v)
            .sum::<f32>()
            .sqrt()
            .max(f32::MIN_POSITIVE);
        View {
            matrix,
            eye,
            forward: column.map(|v| v / length),
        }
    }
}

/// `0x57A050`: whole ticks in `dt` plus the carried remainder, at least
/// one, and the remainder carried on.
pub fn ticks(dt: f32, carry: f32) -> (u32, f32) {
    let wide = f64::from(dt) + f64::from(carry);
    let ticks = (wide * f64::from(TICKS)).trunc() as i64;
    let remainder = (wide - ticks as f64 * f64::from(TICK_SECONDS)) as f32;
    (ticks.max(1) as u32, remainder)
}

/// The roller's bounds `max.X` that `0x56D080` asks of its mesh through
/// `0x611030`: its radius (`STREAML4RG.BUN` at 7,635,984).
pub const SUPPORT_RADIUS: f32 = 0.26;
/// `f32[0x79DB90]`: how far below the floor the rollers' centres stand for
/// the support (-0.215).
pub const SUPPORT_DROP: f32 = -0.215;

/// One roller as `0x56D080` reads it: its place (`roller + 0x70`) and the
/// car's forward axis it was posed with (`roller + 0x80`, the first row of
/// the car's `+0x90` copied by `0x56D1A0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SupportRoller {
    pub position: [f32; 3],
    pub forward: [f32; 3],
}

/// `0x56D080`: the height a roller lifts a wheel at `point` by: the point's
/// distance along the car from the roller's axis, `b`; none from `|b|` at
/// the radius on, else `sqrt(r^2 - b^2) - 0.215`, never below none. In the
/// x87's width, stored to `f32` by the caller.
pub fn support(roller: &SupportRoller, point: [f32; 3]) -> f64 {
    let w = f64::from;
    let b = (0..3)
        .map(|axis| (w(point[axis]) - w(roller.position[axis])) * w(roller.forward[axis]))
        .sum::<f64>();
    let r = f64::from(SUPPORT_RADIUS);
    if r <= b.abs() {
        return 0.0;
    }
    let height = (r * r - b * b).sqrt() + f64::from(SUPPORT_DROP);
    if height < 0.0 {
        0.0
    } else {
        height
    }
}

/// `0x56D4A0`: the most the four rollers lift a wheel at `point` by, from
/// none (`0x5A4410` stores it to the wheel's `+0x1F8` in race type 8, the
/// dyno's, for `0x598D50` to add to the ground under it).
pub fn support_max(rollers: &[SupportRoller; 4], point: [f32; 3]) -> f32 {
    let mut most = 0.0f32;
    for roller in rollers {
        let lift = support(roller, point);
        if f64::from(most) <= lift {
            most = lift as f32;
        }
    }
    most
}

/// The four rollers' supports from their poses and the matrix they were
/// posed with (row vectors, the forward axis first).
pub fn support_rollers(poses: &[RollerPose; 4], matrix: &Matrix) -> [SupportRoller; 4] {
    poses.map(|pose| SupportRoller {
        position: pose.world,
        forward: [matrix[0], matrix[1], matrix[2]],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The anchor is the marker `DynoEnter` plays from.
    #[test]
    fn the_anchor_is_track_4706s_start_line() {
        let Ok(bytes) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RG/TrackPosMarkersAll.bin") else {
            return;
        };
        let markers = crate::test_track::parse_markers(&bytes);
        let marker = anchor(&markers).expect("anchor");
        assert_eq!(marker.position, [-1682.2992, -1957.0615, 43.246376]);
        assert_eq!(
            (marker.angle / std::f32::consts::TAU * 65_536.0).round(),
            5460.0
        );
    }

    /// The rollers posed under a car at rest support none of its wheels'
    /// centres (each 0.26 from its two rollers), and lift a wheel rolled
    /// onto one by 4.5 cm at its top.
    #[test]
    fn a_wheel_rides_up_onto_a_roller() {
        let matrix = crate::nis_cars::IDENTITY;
        let wheels = [[1.3, 0.0], [1.3, 0.0], [-1.3, 0.0], [-1.3, 0.0]];
        let poses = roller_poses(&matrix, [0.0; 3], [0.0; 2], &wheels, Some([0.0; 4]));
        let rollers = support_rollers(&poses, &matrix);
        assert_eq!(support_max(&rollers, [1.3, 0.8, 0.3]), 0.0);
        let top = support_max(&rollers, [1.56, 0.8, 0.3]);
        assert!((top - 0.045).abs() < 1.0e-6, "{top}");
        assert_eq!(support_max(&rollers, [0.0, 0.0, 0.3]), 0.0);
    }
}
