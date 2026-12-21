//! The belt mover (item 160, N10 b, `n10_belt_*_spec.json`): mover 4
//! (`0x5A9030`, frame `0x59EC80`), which carries a racer with no drive
//! geometry loaded under it along its driver's planned path, each piece
//! checked against the research fixtures.
//!
//! - **Selection** ([`select`], `0x5F46A0`) and **residency** ([`residency`],
//!   `0x5F6CD0`): a car whose drive geometry is lost is put on the belt; its
//!   return wakes it back to a physical mover.
//! - **The refresh** ([`Belt::refresh`], `0x5918A0`): the driver's path
//!   resampled to equal chords in place ([`resample`], `0x405120`), made the
//!   line, the car projected onto it from a falling-distance seed ([`seed`],
//!   [`Line::project`]) and the parameter law set ([`initialize`],
//!   `0x591690`): a quadratic in the time since, toward 0.899 of the
//!   driver's target speed under the car's available acceleration.
//! - **The frame** ([`Belt::step`], [`Belt::frame`]): the stop, the crest
//!   predictor when resident, the XY velocity eased toward the line's 0.4 s
//!   ahead, the lateral acceleration's mean and the grip, the heading, the
//!   offset across the line, the pose (flat along the velocity, tilted by
//!   the line's slope), the yaw rate and the velocity's commit; then the
//!   four wheels ([`wheel`], `0x59CB90`) and the synthetic gear
//!   ([`gear_rpm`], `0x5F50A0`). The hand-back ([`Belt::hand_back`],
//!   `0x59EB90`) gives a physical mover the line's speed.
//! - The kernels: [`ScalarFilter`] (`0x574E30`, `0x574F40`, `0x574890`), a
//!   cubic ease to a target, 0x30 bytes; [`MeanRing`] (`0x579DF0`), 30
//!   samples; [`grip`] (`0x591950`); [`Line`] (`0x57A300` in mode 2,
//!   `0x591AD0`..`0x591BE0`) and [`predict`] (`0x59EA20`).
//!
//! The belt's lateral multipliers and limits are all compiled 0
//! (`0x7A17F0..0x7A1818`): its car keeps its line, the grip only choosing
//! the lateral filters' durations. Not run: the wheel effects (`0x59DBB0`)
//! and the serializer (`0x59E930`).
//!
//! Arithmetic follows the packets': values stored to memory are rounded to
//! `f32` ([`st`]); the x87 stack carries `f64` in between ("wide").

/// Rounds a wide value to what a store to memory keeps.
fn st(value: f64) -> f64 {
    f64::from(value as f32)
}

/// The compiled constants the kernels read (`0x784250..0x7845A0`,
/// `0x7A17C0..0x7A1820`, `0x7FBEF0`, `0x8021D4..0x802224`), as the packet
/// decoded them from the executable.
mod constant {
    pub const ONE: f64 = 1.0;
    pub const HALF: f64 = 0.5;
    pub const SIX: f64 = 6.0;
    pub const THREE: f64 = 3.0;
    /// `0x78425C`: the f32 hundredth, promoted wide at the subtraction
    /// (N57b B22).
    pub const HUNDREDTH: f64 = 0.009_999_999_776_482_582;
    /// `0x7845A0`: a force this small has no sign.
    pub const SIGN_EPSILON: f64 = 9.999_999_747_378_752e-6;
    /// `0x7FBEF0`.
    pub const GRAVITY: f64 = 9.800_000_190_734_863;
    /// `0x7A17EC`: the curve knots at 0.9 and 1.1 of the threshold.
    pub const KNOT_SPREAD: f64 = 0.100_000_001_490_116_12;
    /// `0x7A1804`.
    pub const KNOT_THIRD: f64 = 1.5;
    /// `0x7A1810`, `0x7A180C`: the lateral filters' durations on entering
    /// and leaving a slide.
    pub const SLIDE_DURATION: f64 = 1.0;
    pub const GRIP_DURATION: f64 = 0.300_000_011_920_928_96;
    /// `0x7A1808`: the lateral rates' factor on leaving a slide.
    pub const RATE_FACTOR: f64 = 0.0;

    /// `0x8021D4..0x802204`: the engine speed band ends, 1000 and 8500 for
    /// the low band, then a pair for each of bands 1 to 5.
    pub const RPM_LOW: [f64; 2] = [1000.0, 8500.0];
    pub const RPM_BANDS: [[f64; 2]; 5] = [
        [6500.0, 8500.0],
        [5500.0, 9000.0],
        [6500.0, 7200.0],
        [6600.0, 7000.0],
        [-2.0, 25.379_999_160_766_6],
    ];
    /// `0x802204`: below it the gear is reverse.
    pub const REVERSE_BELOW: f64 = -2.0;
    /// `0x802208..0x80221C`: the speeds that end each band.
    pub const THRESHOLDS: [f64; 6] = [
        25.379_999_160_766_6,
        40.889_999_389_648_44,
        56.470_001_220_703_125,
        72.059_997_558_593_75,
        80.0,
        89.510_002_136_230_47,
    ];
    /// `0x802220`, `0x802224`: the engine speed's and the road speed's
    /// slews, no dt factor.
    pub const RPM_SLEW: f64 = 50.0;
    pub const SPEED_SLEW: f64 = 1.0;
    /// `0x784358`: the predictor's step, a tenth of its horizon.
    pub const PREDICT_STEP: f64 = 0.100_000_001_490_116_12;
    /// `0x7FBED8`, `0x784258`: the engine speed override's "none".
    pub const NO_RPM_OVERRIDE: f64 = 100.0;

    /// `0x787594`: a lookup span narrower than this gives its middle.
    pub const NARROW: f64 = 9.999_999_974_752_427e-7;
    /// `0x7A17C4`: the start's projection onto the line, within 5 mm.
    pub const PROJECTION_TOLERANCE: f64 = 0.004_999_999_888_241_291;
    /// `0x7A17C0`: the time to the target speed when the driver gives none,
    /// the offset's duration and its rate's factor.
    pub const DEFAULT_TIME: f64 = 0.5;
    /// `0x7A17D0`: the parameter acceleration's floor, by the scale.
    pub const ACCEL_FLOOR: f64 = -20.0;
    /// `0x7A1820`: the share of the driver's target speed the belt aims at.
    pub const TARGET_SHARE: f64 = 0.898_999_989_032_745_4;
    /// `0x7A17E4`, `0x7A17E8`: the XY velocity filters' duration and how far
    /// ahead they aim; the constructor's yaw term.
    pub const XY_DURATION: f64 = 0.400_000_005_960_464_5;
    pub const XY_AHEAD: f64 = 0.400_000_005_960_464_5;
    /// `0x7A17F4`: how far ahead the lateral acceleration is sampled.
    pub const LATERAL_AHEAD: f64 = 0.300_000_011_920_928_96;
    /// `0x7A1800`, `0x7A17F0`: the curvature's weights on the mean and on
    /// the offset filter's second derivative.
    pub const MEAN_WEIGHT: f64 = 1.0;
    pub const SECOND_WEIGHT: f64 = 0.0;
    /// `0x7A17FC`, `0x7A17F8`: the grip's share of the lateral velocity and
    /// of the offset's target; both 0, so the belt car holds its line.
    pub const LATERAL_VELOCITY: f64 = 0.0;
    pub const LATERAL_OFFSET: f64 = 0.0;
    /// `0x78425C`: a parameter speed and acceleration under this, by the
    /// scale, stop the belt.
    pub const STOP_BELOW: f64 = 0.009_999_999_776_482_582;
    /// `0x78459C`: an angle word's radians.
    pub const WORD: f64 = 9.587_379_463_482_648e-5;
    /// `0x78423C`: radians' angle words.
    pub const RADIANS_TO_WORD: f32 = f32::from_bits(0x4622_F983);
    /// `0x7843EC`: a step at most this long normalises the velocity to the
    /// forward speed instead of dividing by it.
    pub const TINY_STEP: f64 = 9.999_999_747_378_752e-5;
    /// `0x78435C`: a scale at most this small hands back no speed.
    pub const HANDBACK_SCALE: f64 = 0.001_000_000_047_497_451_3;
    /// `0x7A181C`: the wheel effects' reach from the camera.
    pub const EFFECTS_REACH: f64 = 200.0;
}

/// The cubic filter (`0x574E30`), 0x30 bytes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScalarFilter {
    pub current: f32,
    pub rate: f32,
    pub target: f32,
    pub target_rate: f32,
    pub duration: f32,
    /// `+0x28`: where the ease ends, in units of its duration.
    pub end: f32,
    /// `+0x2C`: 0 done, 1 easing, 2 to be regenerated.
    pub status: i16,
    /// `+0x2E`: 0 once the belt has initialised it, so a regeneration
    /// becomes an ease; non-zero keeps regenerating each frame.
    pub init: i16,
    pub elapsed: f32,
    /// `+0x10..0x1C`: the cubic's coefficients A, B, C, D.
    pub coeff: [f32; 4],
}

impl ScalarFilter {
    /// A new filter as the packet's fixtures make one.
    pub fn new(duration: f32) -> ScalarFilter {
        ScalarFilter {
            current: 0.0,
            rate: 0.0,
            target: 0.0,
            target_rate: 0.0,
            duration,
            end: 1.0,
            status: 2,
            init: 0,
            elapsed: 0.0,
            coeff: [0.0; 4],
        }
    }

    /// Sets the target (`0x574B10`/`0x574B50` for the belt's filters): a
    /// target other than the current value regenerates the ease.
    pub fn retarget(&mut self, value: f32) {
        self.target = value;
        if self.target != self.current {
            self.status = 2;
        }
    }

    /// Advances the filter `dt` seconds (`0x574E30`).
    pub fn step(&mut self, dt: f32) {
        if self.status != 1 && self.status != 2 {
            return;
        }
        if self.status == 2 {
            self.elapsed = 0.0;
            if self.init == 0 {
                self.status = 1;
            }
            let diff = f64::from(self.target) - f64::from(self.current);
            let rate = f64::from(self.rate);
            let target_rate = f64::from(self.target_rate);
            self.coeff = [
                (target_rate + rate - (diff + diff)) as f32,
                (diff * constant::THREE - target_rate - (rate + rate)) as f32,
                self.rate,
                self.current,
            ];
        }
        // The comparison with the end is made on the wide value before it
        // is stored.
        let u = f64::from(dt) / f64::from(self.duration) + f64::from(self.elapsed);
        self.elapsed = u as f32;
        if u >= f64::from(self.end) {
            self.status = 0;
            if self.end >= 1.0 {
                self.current = self.target;
                self.rate = self.target_rate;
            }
        } else {
            let [a, b, c, d] = self.coeff.map(f64::from);
            let ua = u * a;
            self.current = ((((ua + b) * u) + c) * u + d) as f32;
            self.rate = (((ua * constant::THREE) + (b + b)) * u + c) as f32;
        }
    }

    /// The second derivative of the cubic at the filter's elapsed time
    /// (`0x574890`), in the normalised units.
    pub fn second_derivative(&self) -> f32 {
        let u = st(f64::from(self.elapsed) / f64::from(self.duration));
        let b = f64::from(self.coeff[1]);
        (u * f64::from(self.coeff[0]) * constant::SIX + (b + b)) as f32
    }
}

/// The running mean of the last 30 lateral accelerations (`0x579DF0`).
#[derive(Clone, Debug, PartialEq)]
pub struct MeanRing {
    pub count: usize,
    pub cursor: usize,
    pub sum: f32,
    pub mean: f32,
    pub samples: [f32; MeanRing::CAPACITY],
}

impl MeanRing {
    pub const CAPACITY: usize = 30;

    pub fn new() -> MeanRing {
        MeanRing {
            count: 0,
            cursor: 0,
            sum: 0.0,
            mean: 0.0,
            samples: [0.0; Self::CAPACITY],
        }
    }

    /// Pushes a sample, the oldest leaving the sum once the ring is full.
    pub fn push(&mut self, value: f32) {
        let at = self.cursor;
        self.count = (self.count + 1).min(Self::CAPACITY);
        let wide = f64::from(value) + f64::from(self.sum);
        self.sum = (wide - f64::from(self.samples[at])) as f32;
        self.samples[at] = value;
        self.mean = (f64::from(self.sum) / self.count as f64) as f32;
        self.cursor = (at + 1) % Self::CAPACITY;
    }
}

impl Default for MeanRing {
    fn default() -> MeanRing {
        MeanRing::new()
    }
}

/// The tyre and mass inputs of the grip law, the runtime geometry's
/// (`CarTypeInfo + 0x110`; the file record's `+0x110 + offset`): `d8`/`f8`
/// the front and rear tyre blocks' scales, `dc`/`fc` their grip, `e0`/`100`
/// their sliding grip, `110` the mass, `264`/`268` the aero terms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub d8: f32,
    pub f8: f32,
    pub dc: f32,
    pub fc: f32,
    pub e0: f32,
    pub f100: f32,
    pub f110: f32,
    pub f264: f32,
    pub f268: f32,
}

/// What the grip law returns.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grip {
    /// The curve knots `(force, result)` the lookup read: the old state's
    /// curve, its X1..X3 set to 0.9, 1.1 and 1.5 of the threshold.
    pub rows: [[f32; 2]; 4],
    pub requested: f32,
    pub requested_wide: f64,
    pub threshold_wide: f64,
    /// The new state: sliding when the force asked outruns the threshold
    /// (equality keeps it gripping).
    pub sliding: bool,
    /// The state changed, so the lateral filters' durations are set
    /// ([`Self::duration`]) and, on leaving a slide, their rates scaled.
    pub changed: bool,
    pub duration: Option<f32>,
    /// The lateral filters' rates after the call.
    pub rates: [f32; 2],
    pub result: f32,
    pub result_wide: f64,
}

/// The normal and sliding curves' result column (`0x7FC880`, `0x7FC8A0`);
/// the force column is rebuilt from the threshold on every call.
const NORMAL_CURVE: [f32; 4] = [0.0, 0.1, 0.4, 0.7];
const SLIDE_CURVE: [f32; 4] = [0.0, 0.4, 0.6, 1.0];

/// A piecewise-linear lookup clamped at both ends (`0x576790`); a span
/// narrower than `0x787594` gives its middle.
fn look_up(rows: &[[f32; 2]], x: f64) -> f64 {
    if x <= f64::from(rows[0][0]) {
        return f64::from(rows[0][1]);
    }
    for pair in rows.windows(2) {
        let (x0, y0) = (f64::from(pair[0][0]), f64::from(pair[0][1]));
        let (x1, y1) = (f64::from(pair[1][0]), f64::from(pair[1][1]));
        if x < x1 {
            let (dx, dy) = (x1 - x0, y1 - y0);
            return if dx.abs() > constant::NARROW {
                y0 + (x - x0) / dx * dy
            } else {
                y0 + dy * constant::HALF
            };
        }
    }
    f64::from(rows[rows.len() - 1][1])
}

/// The belt's grip (`0x591950`): `value` the lateral force wanted (the
/// mean acceleration, signed), `sliding` the stored grip state, `initial`
/// and `scale` the route parameter's velocity and scale, `rates` the lateral
/// filters' rates.
pub fn grip(
    value: f32,
    sliding: bool,
    initial: f32,
    scale: f32,
    geo: &Geometry,
    rates: [f32; 2],
) -> Grip {
    let value = f64::from(value);
    let magnitude = value.abs();
    let sign = if magnitude <= constant::SIGN_EPSILON {
        0.0
    } else {
        st(value / magnitude)
    };
    let g = |x: f32| f64::from(x);
    let requested = (g(geo.d8) + g(geo.f8)) * constant::HALF * g(geo.f110) * magnitude;
    let downforce =
        (f64::from(initial) / f64::from(scale)) * (g(geo.f268) + g(geo.f264)) * constant::HALF;
    let factor = if sliding {
        (g(geo.e0) + g(geo.f100)) * constant::HALF
    } else {
        (g(geo.dc) + g(geo.fc)) * constant::HALF
    };
    let threshold = (constant::GRAVITY * g(geo.f110) + downforce) * factor;
    let column = if sliding { SLIDE_CURVE } else { NORMAL_CURVE };
    let mut rows = [[0.0f32; 2]; 4];
    for (row, y) in rows.iter_mut().zip(column) {
        row[1] = y;
    }
    for (i, knot) in [
        constant::ONE - constant::KNOT_SPREAD,
        constant::ONE + constant::KNOT_SPREAD,
        constant::KNOT_THIRD,
    ]
    .into_iter()
    .enumerate()
    {
        rows[i + 1][0] = (knot * threshold) as f32;
    }
    let new = requested > threshold;
    let changed = new != sliding;
    let duration = changed.then(|| {
        (if new {
            constant::SLIDE_DURATION
        } else {
            constant::GRIP_DURATION
        }) as f32
    });
    let rates = if changed && !new {
        rates.map(|rate| (f64::from(rate) * constant::RATE_FACTOR) as f32)
    } else {
        rates
    };
    let result = look_up(&rows, st(requested)) * sign;
    Grip {
        rows,
        requested: requested as f32,
        requested_wide: requested,
        threshold_wide: threshold,
        sliding: new,
        changed,
        duration,
        rates,
        result: result as f32,
        result_wide: result,
    }
}

/// The synthetic gear and engine speed the belt car shows (`0x5F50A0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GearRpm {
    /// `+0x540`, the road speed after the slew.
    pub speed: f32,
    pub speed_wide: f64,
    /// `+0x434`.
    pub gear: i32,
    /// The band the speed fell in, `None` when none held it.
    pub band: Option<usize>,
    /// The engine speed before its slew, and the stored `+0x440`.
    pub rpm_target: f32,
    pub rpm: f32,
}

/// The gear and engine speed for a belt car at `speed`, last frame's road
/// speed, gear and engine speed, and the two overrides (`0x8900FC` for the
/// road speed, positive to apply; `0x7FBED8` for the engine speed, 100 for
/// none).
pub fn gear_rpm(
    speed: f32,
    old_speed: f32,
    old_gear: i32,
    old_rpm: f32,
    speed_override: f32,
    rpm_override: f32,
) -> GearRpm {
    let mut value = f64::from(if speed_override > 0.0 {
        speed_override
    } else {
        speed
    });
    let top = constant::THRESHOLDS[5];
    if value >= top {
        value = top - constant::HUNDREDTH;
    }
    let hi = st(f64::from(old_speed) + constant::SPEED_SLEW);
    let lo = st(f64::from(old_speed) - constant::SPEED_SLEW);
    value = value.max(lo).min(hi);

    let mut gear = old_gear;
    let mut rpm = 0.0f64;
    let mut band = None;
    if value < constant::THRESHOLDS[0] {
        gear = if value < constant::REVERSE_BELOW {
            0
        } else {
            2
        };
        band = Some(0);
        let x = value.abs().min(constant::THRESHOLDS[0]);
        rpm = st(
            x / constant::THRESHOLDS[0] * (constant::RPM_LOW[1] - constant::RPM_LOW[0])
                + constant::RPM_LOW[0],
        );
    } else {
        for j in 1..=5 {
            if value < constant::THRESHOLDS[j] {
                band = Some(j);
                gear = (j as i32 + 2).min(6);
                let lower = constant::THRESHOLDS[j - 1];
                let proportion = (value - lower) / (constant::THRESHOLDS[j] - lower);
                let [from, to] = constant::RPM_BANDS[j - 1];
                rpm = st(proportion * (to - from) + from);
                break;
            }
        }
    }
    let rpm_target = rpm;
    let overridden = f64::from(rpm_override) != constant::NO_RPM_OVERRIDE;
    if gear == old_gear {
        let prior = f64::from(if overridden { rpm_override } else { old_rpm });
        let upper = st(prior + constant::RPM_SLEW);
        let lower = prior - constant::RPM_SLEW;
        rpm = st(rpm.max(lower).min(upper));
    }
    if overridden {
        rpm = f64::from(rpm_override);
    }
    GearRpm {
        speed: value as f32,
        speed_wide: value,
        gear,
        band,
        rpm_target: rpm_target as f32,
        rpm: rpm as f32,
    }
}

/// The belt's driving line: the route's chord-resampled points as the
/// uniform Catmull-Rom curve the settled kernel samples (`0x57A300`, mode 2:
/// controls past either end continue the end segment linearly), read at a
/// parameter that is a quadratic of the elapsed time (`0x591AD0`,
/// `0x591B70`, `0x591BE0`).
#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub points: Vec<[f32; 3]>,
}

/// One sample of the line at an elapsed time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// The curve parameter and its rate in parameters a second.
    pub parameter: f32,
    pub rate: f32,
    pub position: [f32; 3],
    pub velocity: [f32; 3],
    pub acceleration: [f32; 3],
    pub derivative1: [f32; 3],
    pub derivative2: [f32; 3],
}

impl Line {
    fn control(&self, n: i64) -> [f64; 3] {
        let p = |i: usize| self.points[i].map(f64::from);
        let len = self.points.len() as i64;
        if n < 0 {
            let (a, b) = (p(0), p(1));
            [0, 1, 2].map(|j| a[j] + n as f64 * (b[j] - a[j]))
        } else if n >= len {
            let (a, b) = (p(self.points.len() - 1), p(self.points.len() - 2));
            [0, 1, 2].map(|j| a[j] + (n - len + 1) as f64 * (a[j] - b[j]))
        } else {
            p(n as usize)
        }
    }

    /// The curve's position, first and second derivative at `t`.
    fn curve(&self, t: f64) -> ([f64; 3], [f64; 3], [f64; 3]) {
        let index = t.floor();
        let u = t - index;
        let k = index as i64;
        let [p0, p1, p2, p3] = [-1, 0, 1, 2].map(|i| self.control(k + i));
        let mut out = ([0.0; 3], [0.0; 3], [0.0; 3]);
        for j in 0..3 {
            let c0 = p1[j];
            let c1 = (p2[j] - p0[j]) * 0.5;
            let c2 = p0[j] - 2.5 * p1[j] + 2.0 * p2[j] - 0.5 * p3[j];
            let c3 = -0.5 * p0[j] + 1.5 * p1[j] - 1.5 * p2[j] + 0.5 * p3[j];
            out.0[j] = c0 + c1 * u + c2 * u * u + c3 * u * u * u;
            out.1[j] = c1 + 2.0 * c2 * u + 3.0 * c3 * u * u;
            out.2[j] = 2.0 * c2 + 6.0 * c3 * u;
        }
        out
    }

    /// The line at `t` seconds, the parameter `(t * a * 0.5 + initial) * t +
    /// start` (all as stored).
    pub fn sample(&self, t: f32, initial: f32, accel: f32, start: f32) -> Sample {
        let t = f64::from(t);
        let at = t * f64::from(accel);
        let parameter =
            (((at * constant::HALF) + f64::from(initial)) * t + f64::from(start)) as f32;
        let rate = (at + f64::from(initial)) as f32;
        let (position, first, second) = self.curve(f64::from(parameter));
        let mut position = position.map(|x| x as f32);
        let first = first.map(|x| x as f32);
        let second = second.map(|x| x as f32);
        if parameter < 0.0 {
            position[2] = position[2].max(self.points[0][2]);
        }
        let rate_wide = f64::from(rate);
        let velocity = first.map(|x| (f64::from(x) * rate_wide) as f32);
        let rate2 = st(rate_wide * rate_wide);
        let acceleration = [0, 1, 2].map(|j| {
            (st(f64::from(second[j]) * rate2) + st(f64::from(first[j]) * f64::from(accel))) as f32
        });
        Sample {
            parameter,
            rate,
            position,
            velocity,
            acceleration,
            derivative1: first,
            derivative2: second,
        }
    }
}

/// One step of the predictor's trace.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PredictStep {
    pub time: f32,
    pub segment: f64,
    pub error: f64,
    /// The error was not positive: the segment's origin moved to this
    /// sample.
    pub reset: bool,
}

/// The body's pose while its drive geometry is loaded (`+0x5CC`): the
/// frame runs the crest predictor and stands the car by `0x5F5010`.
#[derive(Clone, Copy)]
pub enum Resident<'a> {
    /// The rotation `0x5F5010` gave, supplied (the research's vectors).
    Rotation([f32; 12]),
    /// `0x5F5010`'s own fit (`0x5F49F0`): the centre and the heading word
    /// in, the centre's height and the forward, left and up rows out, or
    /// `None` with a wheel off the ground.
    Ground(&'a dyn Fn([f32; 3], u16) -> Option<(f32, [[f32; 3]; 3])>),
}

/// `0x5F49F0` with a wheel off the ground: the heading's turn about up
/// alone (`0x5BAE60` on the identity).
pub fn heading_rows(heading: u16) -> [[f32; 3]; 3] {
    let angle = f32::from(heading) * (std::f32::consts::TAU / 65_536.0);
    let (sin, cos) = angle.sin_cos();
    [[cos, sin, 0.0], [-sin, cos, 0.0], [0.0, 0.0, 1.0]]
}

/// The belt predictor's result (`0x59EA20`).
#[derive(Clone, Debug, PartialEq)]
pub struct Prediction {
    pub gravity: f64,
    /// The largest rise of the ballistic path above the line over the
    /// horizon: how far the line dips away from a falling car.
    pub maximum: f32,
    /// A maximum over 1 asks the racer's controller for `4000`
    /// (`+0x730`, via `0x591540`).
    pub controller730: Option<u32>,
    /// Its nine steps, in order (held in place, item 62).
    pub trace: [PredictStep; 9],
}

/// Looks nine steps of a tenth of `horizon` ahead along the line from
/// `elapsed` for a crest the car would leave (`0x59EA20`).
#[allow(clippy::too_many_arguments)]
pub fn predict(
    line: &Line,
    elapsed: f32,
    horizon: f32,
    initial: f32,
    scale: f32,
    accel: f32,
    start: f32,
    geo: &Geometry,
) -> Prediction {
    let g = |x: f32| f64::from(x);
    let gravity = st(
        (g(initial) / g(scale) * (g(geo.f268) + g(geo.f264)) * constant::HALF) / g(geo.f110)
            + constant::GRAVITY,
    );
    let current = line.sample(elapsed, initial, accel, start);
    let mut last_z = current.position[2];
    let mut z_velocity = current.velocity[2];
    let mut last_time = 0.0f32;
    let mut maximum = 0.0f32;
    let mut trace = [PredictStep {
        time: 0.0,
        segment: 0.0,
        error: 0.0,
        reset: false,
    }; 9];
    for i in 1..10 {
        let wide = f64::from(i) * g(horizon) * constant::PREDICT_STEP;
        let time = wide as f32;
        let segment = st(wide - g(last_time));
        // The sample time is reloaded as stored before the elapsed time is
        // added.
        let time_arg = (g(time) + g(elapsed)) as f32;
        let out = line.sample(time_arg, initial, accel, start);
        let error =
            ((segment * -gravity + g(z_velocity)) * segment + g(last_z)) - g(out.position[2]);
        let reset = error <= 0.0;
        if reset {
            last_time = time;
            last_z = out.position[2];
            z_velocity = out.velocity[2];
        } else if error >= g(maximum) {
            maximum = error as f32;
        }
        trace[i as usize - 1] = PredictStep {
            time,
            segment,
            error,
            reset,
        };
    }
    Prediction {
        gravity,
        maximum,
        controller730: (g(maximum) > constant::ONE).then_some(4000),
        trace,
    }
}

/// `0x7E8D70` (`.data`, 1): a racer far from every human rides the belt
/// even where its drive geometry is loaded ([`far_belt`]).
pub const FAR_BELT_ON: bool = true;
/// `0x783504`: the least forward speed (`car+0x42C`), m/s.
pub const FAR_BELT_SPEED: f32 = 5.0;
/// `0x78350C`: the least distance from the nearest human car (`0x5F1160`,
/// across x, y and z), metres.
pub const FAR_BELT_REACH: f32 = 120.0;
/// `0x783508`: the least of the race's clock (`race+0x14` in ticks),
/// seconds.
pub const FAR_BELT_CLOCK: f32 = 30.0;

/// What `0x402180` reads of a racer and its controller `K`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FarBelt {
    /// A drag (`0x89E7D8`, `0x890108`) or a drift (`0x89E7D9`,
    /// `0x890104`).
    pub drag: bool,
    pub drift: bool,
    /// The driver's planned path's points (`[K+8]+0x10`, its count byte).
    pub path_points: usize,
    /// The belt's crest timer (`K+0x730`) and the contact's full-physics
    /// timer (`K+0x734`) running (`0x401820`).
    pub crest_timer: bool,
    pub contact_timer: bool,
    /// `car+0x42C`: its signed forward speed.
    pub forward_speed: f32,
    /// `car+0x424`: its wheels down.
    pub wheels_down: usize,
    /// Its action's type (`K+0x6F8`'s `+0x204`), none with no action.
    pub action: Option<i32>,
    /// Metres to the nearest human car (`0x5F1160`).
    pub nearest_human: f32,
    /// The race's clock, seconds.
    pub clock: f32,
    /// Its race entry has its result (`car+0x1C`, `0x5EE250`).
    pub result: bool,
}

/// `0x402180`, which the controller's full planning reads under
/// `0x7E8D70` (`0x42B259..0x42B2B5`): a resident racer that holds it is put
/// on the belt (mover 4), and a belt car whose drive geometry is loaded
/// and that does not hold it goes back to the race's own mover
/// (`0x5F4400`). It holds out of a drag and a drift, with a planned path
/// of three points or more, neither timer running, at 5 m/s or more
/// forward with a wheel down, its action none of 8, Get Unstuck (9), 0xA,
/// I just got hit! (0xB) and the rollover (0xD), 120 m or more from every
/// human car, the race's clock at 30 s or more and no result. The track
/// 1099 test (`0x89E7A0` 0x44B with `0x86B320` and `0x86B328` 4) and the
/// descriptor's byte `+0x901` of -2 (`K`'s `virtual78`, `0x610510`) are
/// not read: the port has neither.
pub fn far_belt(car: &FarBelt) -> bool {
    !car.drag
        && !car.drift
        && car.path_points >= 3
        && !car.crest_timer
        && !car.contact_timer
        && car.forward_speed >= FAR_BELT_SPEED
        && car.wheels_down >= 1
        && car
            .action
            .is_some_and(|kind| !matches!(kind, 8 | 9 | 0xA | 0xB | 0xD))
        && car.nearest_human >= FAR_BELT_REACH
        && car.clock >= FAR_BELT_CLOCK
        && !car.result
}

/// What the mover selection decides (`0x5F46A0`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Selection {
    pub mode: i32,
    /// A new mover was made: the old one destroyed, `car+0x34`/`+0x28` and
    /// the indexed arrays cleared, the mode's constructor called.
    pub changed: bool,
    /// The body's `+0x5C`, set for full physics and the mellow mover.
    pub body5c: Option<bool>,
}

/// The mover selection (`0x5F46A0`): `current` the car's mover, `request`
/// the one asked for, `resident` the car's `+0x5C0` (its drive geometry is
/// loaded), `car24` its controller's kind (1 the human's). A human
/// descriptor (type 1, `+0x900` clear) takes the global override
/// (`0x8021AC`) when it is not -1, before the unchanged mover returns; a car
/// with no drive geometry under it is put on the belt (4), or on nothing (0)
/// when its controller is the human's.
pub fn select(
    current: i32,
    request: i32,
    resident: bool,
    car24: i32,
    descriptor_type: i32,
    flag900: bool,
    override_mode: i32,
) -> Selection {
    let mut request = request;
    if override_mode != -1 && descriptor_type == 1 && !flag900 {
        request = override_mode;
    }
    if current == request {
        return Selection {
            mode: current,
            changed: false,
            body5c: None,
        };
    }
    if !resident && request != 0 && request != 4 {
        request = if car24 == 1 { 0 } else { 4 };
    }
    Selection {
        mode: request,
        changed: true,
        body5c: (0..6)
            .contains(&request)
            .then_some(request == 1 || request == 3),
    }
}

/// What a change in the car's drive geometry does (`0x5F6CD0`).
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Residency {
    /// `car+0x5C0` after the call.
    pub resident: bool,
    pub changed: bool,
    /// Lost: each wheel's flags cleared (`0x592040`, `0x592080`).
    pub wheels_cleared: bool,
    /// Gained: the pose set on the ground (`0x5F5010`).
    pub posed: bool,
    /// Lost by a physical mover: the belt asked for (`virtual10` returns
    /// true for the full and mellow movers; the belt's `0x404800` false).
    pub belt: bool,
    /// Gained, unless the controller's `+0x77D` blocks it and if the body
    /// takes it (`virtual54(0)`): `0x5ED5C0(car, 1)`, the way back to a
    /// physical mover by R4's recovery.
    pub wake: bool,
}

pub fn residency(
    old: bool,
    present: bool,
    physical: bool,
    controller77d: bool,
    body_eligible: bool,
) -> Residency {
    if old == present {
        return Residency {
            resident: old,
            ..Residency::default()
        };
    }
    Residency {
        resident: present,
        changed: true,
        wheels_cleared: !present,
        posed: present,
        belt: !present && physical,
        wake: present && !controller77d && body_eligible,
    }
}

/// A line resampled to equal chords (`0x405120`).
#[derive(Clone, Debug, PartialEq)]
pub struct Resampled {
    pub points: Vec<[f32; 3]>,
    /// The chords' sum, written to the path's `+0x1C4`.
    pub total: f32,
    /// Each point's distance along the old line and its index.
    pub distances: Vec<[f32; 2]>,
    /// Where each new point falls on the old line, by index.
    pub parameters: Vec<f32>,
    pub reciprocal: f32,
}

/// A point between two of the line's (`0x405020`), the parameter held to
/// the line.
fn linear_sample(points: &[[f32; 3]], t: f32) -> [f32; 3] {
    let last = points.len() - 1;
    let t = f64::from(t).clamp(0.0, last as f64);
    let index = t as usize;
    if index >= last {
        return points[last];
    }
    if t == index as f64 {
        return points[index];
    }
    let u = st(t - index as f64);
    let v = 1.0 - u;
    let (a, b) = (points[index], points[index + 1]);
    [0, 1, 2].map(|j| (st(v * f64::from(a[j])) + u * f64::from(b[j])) as f32)
}

/// The line's points spread to equal chords (`0x405120`): the cumulative
/// XYZ chord lengths, each point's new place by `0x576790` over them, then
/// the old line sampled there. Fewer than three points are left alone.
pub fn resample(points: &[[f32; 3]]) -> Option<Resampled> {
    let count = points.len();
    if count < 3 {
        return None;
    }
    let reciprocal = st(1.0 / (count - 1) as f64);
    let mut total = 0.0f64;
    let mut distances = Vec::with_capacity(count);
    for (i, p) in points.iter().enumerate() {
        if i > 0 {
            let q = points[i - 1];
            let d = [0, 1, 2].map(|j| f64::from(p[j]) - f64::from(q[j]));
            total += (d[2] * d[2] + d[0] * d[0] + d[1] * d[1]).sqrt();
        }
        distances.push([total as f32, i as f32]);
    }
    let total = st(total);
    let parameters: Vec<f32> = (0..count)
        .map(|i| look_up(&distances, st(i as f64 * total * reciprocal)) as f32)
        .collect();
    Some(Resampled {
        points: parameters
            .iter()
            .map(|&t| linear_sample(points, t))
            .collect(),
        total: total as f32,
        distances,
        parameters,
        reciprocal: reciprocal as f32,
    })
}

/// The search's seed (`0x570730`): from the first point along strictly
/// falling distances, an equal one keeping the earlier point. Not the
/// nearest point overall.
#[derive(Clone, Debug, PartialEq)]
pub struct Seed {
    pub index: usize,
    pub distance: f32,
    pub visited: Vec<usize>,
}

fn distance_zxy(a: [f32; 3], b: [f32; 3]) -> f64 {
    let d = [0, 1, 2].map(|j| f64::from(a[j]) - f64::from(b[j]));
    (d[2] * d[2] + d[0] * d[0] + d[1] * d[1]).sqrt()
}

pub fn seed(points: &[[f32; 3]], query: [f32; 3]) -> Seed {
    let mut index = 0;
    let mut distance = distance_zxy(query, points[0]) as f32;
    let mut visited = vec![0];
    for (i, p) in points.iter().enumerate().skip(1) {
        let d = distance_zxy(query, *p);
        visited.push(i);
        if d >= f64::from(distance) {
            break;
        }
        index = i;
        distance = d as f32;
    }
    Seed {
        index,
        distance,
        visited,
    }
}

impl Line {
    /// `0x5774C0` in mode 2: the parameter nearest `query`, from `seed`, by
    /// Newton's steps held to 1 and halved each time they turn back; the
    /// parameter is neither wrapped nor held to the line.
    pub fn project(&self, query: [f32; 3], seed: f64, tolerance: f64) -> f64 {
        let mut t = seed;
        let (mut limit, mut previous_step, mut previous_error) = (1.0f64, 0.0f64, 0.0f64);
        for _ in 0..998 {
            let (position, tangent, _) = self.curve(t);
            let speed =
                (tangent[0] * tangent[0] + tangent[1] * tangent[1] + tangent[2] * tangent[2])
                    .sqrt();
            if speed == 0.0 {
                return t;
            }
            let error = (0..3)
                .map(|j| (f64::from(query[j]) - position[j]) * tangent[j])
                .sum::<f64>()
                / speed;
            if error.abs() < tolerance
                || (previous_step != 0.0 && -((error - previous_error) / previous_step) == 0.0)
            {
                return t;
            }
            let step = (error / speed).clamp(-limit, limit);
            t += step;
            if step * previous_step < 0.0 {
                limit *= 0.5;
            }
            previous_step = step;
            previous_error = error;
        }
        t
    }
}

/// `0x43CF10`: a vector to unit length by its reciprocal, +x when it has
/// none.
fn unit(v: [f32; 3]) -> [f32; 3] {
    let w = v.map(f64::from);
    let norm = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
    if norm == 0.0 {
        return [1.0, 0.0, 0.0];
    }
    let reciprocal = 1.0 / norm;
    w.map(|x| (x * reciprocal) as f32)
}

fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    let (a, b) = (a.map(f64::from), b.map(f64::from));
    [
        (a[1] * b[2] - a[2] * b[1]) as f32,
        (a[2] * b[0] - a[0] * b[2]) as f32,
        (a[0] * b[1] - a[1] * b[0]) as f32,
    ]
}

/// A dot product summed in `order`, as each caller's instructions do.
fn dot(a: [f32; 3], b: [f32; 3], order: [usize; 3]) -> f64 {
    let p = [0, 1, 2].map(|j| f64::from(a[j]) * f64::from(b[j]));
    p[order[0]] + p[order[1]] + p[order[2]]
}

const UP: [f32; 3] = [0.0, 0.0, 1.0];

/// How the parameter acceleration came out (`0x591690`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Clamp {
    Upper,
    Lower,
    Unclamped,
}

/// The parameter law and the offset's seed (`0x591690`, after the start's
/// projection).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Init {
    pub scale: f32,
    pub initial: f32,
    pub accel: f32,
    pub clamp: Clamp,
    /// The line's side at the start: its unit derivative across +z.
    pub right: [f32; 3],
    pub offset: f32,
    pub offset_rate: f32,
}

/// `0x591690`'s law: the scale (parameters a metre), the parameter's
/// velocity from the car's signed speed, its acceleration toward 0.899 of
/// the driver's target speed in the driver's time (0.5 s when none), held
/// under the car's available acceleration (`0x4038D0`, `available`) and,
/// only when not held there, over -20 m/s²; then the car's offset across
/// the line (`difference` the line's point less the car's) and its rate.
#[allow(clippy::too_many_arguments)]
pub fn initialize(
    count: usize,
    total: f32,
    signed_speed: f32,
    target: f32,
    time: f32,
    available: f64,
    difference: [f32; 3],
    tangent: [f32; 3],
    velocity: [f32; 3],
) -> Init {
    let scale = st((count as f64 - 1.0) / f64::from(total));
    let initial = st(f64::from(signed_speed) * scale);
    let numerator = st(f64::from(target) * constant::TARGET_SHARE * scale - initial);
    let denominator = if time > 0.0 {
        f64::from(time)
    } else {
        constant::DEFAULT_TIME
    };
    let mut accel = st(numerator / denominator);
    let cap = available * scale;
    let clamp = if accel > cap {
        accel = st(cap);
        Clamp::Upper
    } else {
        let floor = constant::ACCEL_FLOOR * scale;
        if accel < floor {
            accel = st(floor);
            Clamp::Lower
        } else {
            Clamp::Unclamped
        }
    };
    let right = cross(unit(tangent), UP);
    Init {
        scale: scale as f32,
        initial: initial as f32,
        accel: accel as f32,
        clamp,
        right,
        offset: (-dot(difference, right, [2, 1, 0])) as f32,
        offset_rate: (constant::DEFAULT_TIME * st(dot(right, velocity, [2, 1, 0]))) as f32,
    }
}

/// The frame's stop (`0x59EC80`): no line, a parameter speed and
/// acceleration both too small, or a start past the line's last point.
pub fn stops(count: usize, scale: f32, initial: f32, accel: f32, start: f32) -> bool {
    let scale_w = f64::from(scale);
    let slow = scale > 0.0
        && (f64::from(initial) / scale_w).abs() < constant::STOP_BELOW
        && (f64::from(accel) / scale_w).abs() < constant::STOP_BELOW;
    count < 2 || slow || f64::from(start) > count as f64
}

/// The frame's times (`0x59EC80`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Times {
    pub elapsed: f32,
    pub forward_speed: f32,
    /// Where the XY velocity is sampled: the wide elapsed time plus 0.4.
    pub xy: f32,
    /// Where the lateral acceleration is sampled: the stored time plus 0.3.
    pub lateral: f32,
}

pub fn advance(elapsed: f32, dt: f32, scale: f32, initial: f32, accel: f32) -> Times {
    let wide = f64::from(elapsed) + f64::from(dt);
    Times {
        elapsed: wide as f32,
        forward_speed: ((wide * f64::from(accel) + f64::from(initial)) / f64::from(scale)) as f32,
        xy: (wide + constant::XY_AHEAD) as f32,
        lateral: (st(wide) + constant::LATERAL_AHEAD) as f32,
    }
}

/// The parameter and its rate at `t` (`0x591AD0`'s quadratic).
pub fn parameter_at(t: f32, initial: f32, accel: f32, start: f32) -> (f32, f32) {
    let t = f64::from(t);
    let at = t * f64::from(accel);
    (
        ((at * constant::HALF + f64::from(initial)) * t + f64::from(start)) as f32,
        (at + f64::from(initial)) as f32,
    )
}

/// `vector` stretched to `speed` (`0x43CF90`).
fn normalize_to(vector: [f32; 3], speed: f32) -> [f32; 3] {
    let w = vector.map(f64::from);
    let norm = (w[0] * w[0] + w[1] * w[1] + w[2] * w[2]).sqrt();
    if norm == 0.0 {
        return [speed, 0.0, 0.0];
    }
    if speed == 0.0 {
        return [0.0; 3];
    }
    let factor = 1.0 / (norm / f64::from(speed));
    w.map(|x| (x * factor) as f32)
}

/// The pose with no drive geometry under the car (`0x59EC80`): forward
/// along the filtered velocity, flat, tilted by the line's slope; the side
/// `up x forward`; up `forward x side`. Rows `+0x90`, `+0xA0`, `+0xB0`;
/// the tail `+0xC0..0xCC` left as it was.
fn free_pose(sampled: [f32; 3], combined: [f32; 3]) -> [[f32; 3]; 3] {
    let flat = unit([combined[0], combined[1], 0.0]);
    let t = unit(sampled);
    let factor = (1.0 - f64::from(t[2]) * f64::from(t[2])).sqrt();
    let forward = [
        (f64::from(flat[0]) * factor) as f32,
        (f64::from(flat[1]) * factor) as f32,
        t[2],
    ];
    let side = unit(cross(UP, forward));
    [forward, side, cross(forward, side)]
}

/// `0x441000`: `v` turned by the rows of `m` and moved by its translation,
/// in its instructions' order.
fn transform(m: &[f32; 16], v: [f32; 3]) -> [f32; 3] {
    let m = m.map(f64::from);
    let v = v.map(f64::from);
    [
        ((m[8] * v[2] + m[4] * v[1]) + m[0] * v[0]) + m[12],
        ((m[9] * v[2] + m[1] * v[0]) + m[5] * v[1]) + m[13],
        ((m[10] * v[2] + m[2] * v[0]) + m[6] * v[1]) + m[14],
    ]
    .map(|x| x as f32)
}

/// A wheel's place on the car (the record's `+0x120 + 0x30 i`, its radius
/// `+0x130`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelSpec {
    pub xyz: [f32; 3],
    pub radius: f32,
}

/// A wheel as the belt leaves it (`0x59CB90`): `W` its own fields, `car`
/// the car's per wheel.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct BeltWheel {
    /// `car+0x330`, `+0x340`: the spin and the roll angle, radians.
    pub spin: f32,
    pub angle: f32,
    /// `car+0x40E` for a front wheel: the driver's steering word.
    pub steering: u16,
    /// `car+0x390`: on the ground.
    pub contact: bool,
    /// `car+0x394`, `+0x3A4`: the surface and the most seen.
    pub surface: i32,
    pub max_surface: i32,
    /// `W+0x30`: the local turn (`0x5921B0`), and the world matrix.
    pub local: [f32; 16],
    pub world: [f32; 16],
    /// `W+0xF0`: the contact's velocity.
    pub point_velocity: [f32; 3],
    /// `W+0x140..0x158`: the ground under it and its normal.
    pub ground: [f32; 3],
    pub normal: [f32; 3],
    /// `car+0x3B4`, `+0x3B8`: the slips along and across.
    pub long_slip: f32,
    pub lateral_slip: f32,
}

/// The original's angle-word rotations (`0x5BADA0` about y, `0x5BAE60`
/// about z), row-major with the translation in the last row.
fn axis_y(word: u16) -> [f32; 16] {
    let (c, s) = word_trig(word);
    [
        c, 0.0, -s, 0.0, 0.0, 1.0, 0.0, 0.0, s, 0.0, c, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn axis_z(word: u16) -> [f32; 16] {
    let (c, s) = word_trig(word);
    [
        c, s, 0.0, 0.0, -s, c, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

/// The cosine and sine of an angle word (`0x43C2B0`).
fn word_trig(word: u16) -> (f32, f32) {
    use crate::ai_driver::sine16;
    (
        sine16(i64::from(word) + 0x4000) as f32,
        sine16(i64::from(word)) as f32,
    )
}

/// A 4x4 product, `a` then `b` (the matrix kernels `0x63CEDB` selects;
/// their summation orders differ by an ulp or two).
fn product(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    std::array::from_fn(|n| {
        let (i, j) = (n / 4, n % 4);
        (0..4)
            .map(|k| f64::from(a[4 * i + k]) * f64::from(b[4 * k + j]))
            .sum::<f64>() as f32
    })
}

const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// The wheel's local matrix (`0x5921B0`): its roll word, then a front
/// wheel's steering, at its place on the car; and the brake's, steering
/// alone. Returns the roll word too.
pub fn wheel_local(
    index: usize,
    angle: f32,
    steering: u16,
    xyz: [f32; 3],
) -> ([f32; 16], [f32; 16], u16) {
    let word = (f64::from(angle) * f64::from(constant::RADIANS_TO_WORD)).trunc() as i64 as u16;
    let mut local = axis_y(word);
    let mut brake = IDENTITY;
    if index < 2 {
        let yaw = axis_z(steering);
        local = product(&local, &yaw);
        brake = yaw;
    }
    for m in [&mut local, &mut brake] {
        m[12..15].copy_from_slice(&xyz);
        m[15] = 1.0;
    }
    (local, brake, word)
}

/// `0x59CC10..0x59CE76`: the car's pose times the wheel's local matrix,
/// each element summed in the instructions' order.
const WORLD_ORDERS: [[[usize; 4]; 4]; 4] = [
    [[3, 1, 0, 2], [3, 1, 0, 2], [1, 0, 3, 2], [1, 0, 2, 3]],
    [[2, 1, 3, 0], [2, 1, 0, 3], [2, 1, 3, 0], [2, 1, 0, 3]],
    [[2, 1, 3, 0], [2, 1, 0, 3], [2, 1, 3, 0], [2, 1, 0, 3]],
    [[2, 1, 3, 0], [2, 1, 0, 3], [2, 1, 3, 0], [2, 1, 0, 3]],
];

pub fn wheel_world(pose: &[f32; 16], local: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0f32; 16];
    for column in 0..4 {
        for row in 0..4 {
            let mut p = [0.0f64; 4];
            for (k, value) in p.iter_mut().enumerate().take(3) {
                *value = f64::from(pose[4 * k + row]) * f64::from(local[4 * column + k]);
            }
            p[3] = if row < 3 {
                f64::from(pose[12 + row]) * f64::from(local[4 * column + 3])
            } else {
                f64::from(local[4 * column + 3])
            };
            let order = WORLD_ORDERS[column][row];
            let mut value = p[order[0]];
            for &k in &order[1..] {
                value += p[k];
            }
            out[4 * column + row] = value as f32;
        }
    }
    out
}

/// What the ground query (`0x5E7E70`) gives a wheel: the height, the
/// normal and the surface.
pub type GroundHit = (f32, [f32; 3], i32);

/// One wheel's update (`0x59CB90`): its spin from the forward speed, its
/// roll angle advanced by the belt's elapsed time, its matrices, the
/// contact's velocity, the ground and the slips. `count` is the car's
/// wheels down (`+0x424`), raised when this one lands. With no ground the
/// wheel keeps its last.
#[allow(clippy::too_many_arguments)]
pub fn wheel(
    old: &BeltWheel,
    index: usize,
    spec: &WheelSpec,
    elapsed: f32,
    forward_speed: f32,
    steering: u16,
    pose: &[f32; 16],
    velocity: [f32; 3],
    omega: [f32; 3],
    ground: Option<GroundHit>,
    extra_height: f32,
    force_surface: bool,
    count: &mut u32,
) -> BeltWheel {
    let spin = (f64::from(forward_speed) / f64::from(spec.radius)) as f32;
    let angle = (f64::from(old.spin) * f64::from(elapsed) + f64::from(old.angle)) as f32;
    let steering = if index < 2 { steering } else { 0 };
    let (local, _, _) = wheel_local(index, angle, steering, spec.xyz);
    let world = wheel_world(pose, &local);
    let arm = [0, 1, 2].map(|i| (f64::from(world[12 + i]) - f64::from(pose[12 + i])) as f32);
    let turn = cross(arm, omega);
    let point_velocity = [0, 1, 2].map(|i| (f64::from(turn[i]) + f64::from(velocity[i])) as f32);
    let mut out = BeltWheel {
        spin,
        angle,
        steering,
        contact: true,
        local,
        world,
        point_velocity,
        ..*old
    };
    if let Some((height, normal, surface)) = ground {
        let surface = if force_surface { 1 } else { surface };
        out.surface = surface;
        out.max_surface = old.max_surface.max(surface);
        out.ground = [
            world[12],
            world[13],
            (f64::from(height) + f64::from(extra_height)) as f32,
        ];
        out.normal = normal;
    }
    if !old.contact {
        *count += 1;
    }
    let forward = [pose[0], pose[1], pose[2]];
    let side = [pose[4], pose[5], pose[6]];
    out.long_slip = (f64::from(forward_speed) - dot(velocity, forward, [2, 1, 0])) as f32;
    out.lateral_slip = (-dot(velocity, side, [2, 1, 0])) as f32;
    out
}

/// The car as the belt reads and writes it.
#[derive(Clone, Debug, PartialEq)]
pub struct BeltCar {
    /// `+0x60`: its centre of mass.
    pub position: [f32; 3],
    /// `+0x40C`.
    pub heading: u16,
    /// `+0x70`, `+0x110`.
    pub velocity: [f32; 3],
    pub omega: [f32; 3],
    /// `+0x42C`: the forward speed, signed; `+0x430` the speed.
    pub forward_speed: f32,
    pub speed: f32,
    /// `+0x90..0xCC`: the body's forward, side and up rows, and the tail.
    pub rotation: [f32; 16],
    /// `+0x50`: the model's origin, the centre less the turned centre.
    pub origin: [f32; 3],
    /// The record's `+0x110`.
    pub cog: [f32; 3],
    pub wheels: [BeltWheel; 4],
    /// `+0x424`: wheels down.
    pub contacts: u32,
    /// `+0x434`, `+0x440`, `+0x540`: the synthetic gear, engine speed and
    /// road speed.
    pub gear: i32,
    pub rpm: f32,
    pub road_speed: f32,
}

impl BeltCar {
    /// A car at `position` heading `heading` (a word) at `speed`, turning
    /// `yaw_rate` rad/s, with the identity's tail.
    pub fn new(
        position: [f32; 3],
        heading: u16,
        speed: f32,
        yaw_rate: f32,
        cog: [f32; 3],
    ) -> BeltCar {
        let (c, s) = word_trig(heading);
        BeltCar {
            position,
            heading,
            velocity: [
                (f64::from(c) * f64::from(speed)) as f32,
                (f64::from(s) * f64::from(speed)) as f32,
                0.0,
            ],
            omega: [0.0, 0.0, yaw_rate],
            forward_speed: speed,
            speed,
            rotation: IDENTITY,
            origin: position,
            cog,
            wheels: [BeltWheel::default(); 4],
            contacts: 0,
            gear: 2,
            rpm: 1000.0,
            road_speed: 0.0,
        }
    }

    /// The pose as the wheels read it: the rotation, its translation the
    /// centre (the helper overwrites the copied one with `+0x60`).
    pub fn pose(&self) -> [f32; 16] {
        let mut pose = self.rotation;
        pose[12..15].copy_from_slice(&self.position);
        pose[15] = 1.0;
        pose
    }
}

/// The driver as the belt reads it: its path (`D+0x10`, resampled in place
/// by the refresh), its stored length (`D+0x1D4`, read for a path of two
/// points), its target speed (`D+0x230`) and time (`D+0x234`), and the
/// car's available acceleration at a speed along a direction (`0x4038D0`
/// with the belt's derivative, `ai_planner::acceleration`).
pub struct Driving<'a> {
    pub nodes: &'a mut Vec<[f32; 3]>,
    pub total: f32,
    pub target: f32,
    pub time: f32,
    pub available: &'a dyn Fn(f32, [f32; 3]) -> f64,
}

/// The belt mover's state (`0x5A9030`, 0x4C bytes).
#[derive(Clone, Debug, PartialEq)]
pub struct Belt {
    /// `+0xC`, `+0x10`: the time since the refresh and the line's
    /// parameters a metre.
    pub elapsed: f32,
    pub scale: f32,
    /// `+0x14`: the curve through the driver's resampled path.
    pub line: Line,
    /// `+0x18`: the offset across the line.
    pub offset: ScalarFilter,
    /// `+0x1C`, `+0x20`, `+0x24`: the parameter's start, velocity and
    /// acceleration.
    pub start: f32,
    pub initial: f32,
    pub accel: f32,
    /// `+0x28`: the XY velocity's filters; `+0x2C` the lateral velocity's.
    pub xy: [ScalarFilter; 2],
    pub lateral: [ScalarFilter; 2],
    /// `+0x30`: the lateral acceleration's mean.
    pub ring: MeanRing,
    /// `+0x34`: sliding.
    pub sliding: bool,
    /// `+0x48`: the line was made from a path.
    pub valid: bool,
}

/// What a frame did.
#[derive(Clone, Debug, PartialEq)]
pub struct FrameTrace {
    /// Stopped: the route refreshed and the car's speeds cleared, the car
    /// not moved.
    pub stopped: bool,
    pub prediction: Option<Prediction>,
    pub times: Option<Times>,
    pub curvature: f32,
    pub grip: Option<Grip>,
    pub velocity_before_commit: [f32; 3],
    /// The velocity divided by the step (`true`) or stretched to the
    /// forward speed.
    pub divided: bool,
}

impl Belt {
    /// The constructor (`0x5A9030`) and its refresh (`0x5918A0`): the XY
    /// filters seeded from the car's speed (`+0x430`) along its heading
    /// (`+0x40C`), their rates its yaw term (`0.4 x yaw rate x speed`,
    /// across the heading); the lateral filters still.
    pub fn new(car: &BeltCar, driving: &mut Driving) -> Belt {
        let still = ScalarFilter {
            duration: 1.0,
            status: 0,
            init: 1,
            ..ScalarFilter::new(1.0)
        };
        let speed = f64::from(car.speed);
        let (hc, hs) = word_trig(car.heading);
        let along = [
            (f64::from(hc) * speed) as f32,
            (f64::from(hs) * speed) as f32,
        ];
        let yaw = st(constant::XY_DURATION * f64::from(car.omega[2]) * speed);
        let (c, s) = word_trig(car.heading.wrapping_add(0x4000));
        let rates = [(f64::from(c) * yaw) as f32, (f64::from(s) * yaw) as f32];
        let mut xy = [still; 2];
        for (filter, (value, rate)) in xy.iter_mut().zip(along.into_iter().zip(rates)) {
            filter.current = value;
            filter.rate = rate;
            if filter.current != filter.target || filter.rate != filter.target_rate {
                filter.status = 2;
            }
        }
        let mut lateral = [still; 2];
        for filter in &mut lateral {
            filter.duration = constant::GRIP_DURATION as f32;
        }
        let mut belt = Belt {
            elapsed: 0.0,
            scale: 0.0,
            line: Line { points: Vec::new() },
            offset: still,
            start: 0.0,
            initial: 0.0,
            accel: 0.0,
            xy,
            lateral,
            ring: MeanRing::new(),
            sliding: false,
            valid: false,
        };
        belt.refresh(car, driving);
        belt
    }

    /// The route refresh (`0x5918A0`): every filter initialised; a path of
    /// two or more points resampled in place, made the line and the
    /// parameter law set from the car (`0x591690`); otherwise only the
    /// line's latch cleared, the old line kept.
    pub fn refresh(&mut self, car: &BeltCar, driving: &mut Driving) {
        self.offset.init = 0;
        for filter in self.xy.iter_mut().chain(self.lateral.iter_mut()) {
            filter.init = 0;
        }
        if driving.nodes.len() < 2 {
            self.valid = false;
            return;
        }
        let mut total = driving.total;
        if let Some(resampled) = resample(driving.nodes) {
            driving.nodes.clone_from(&resampled.points);
            total = resampled.total;
        }
        self.line = Line {
            points: driving.nodes.clone(),
        };
        self.initialize(car, driving, total);
        self.valid = true;
    }

    /// `0x591690`: the start projected onto the line, the parameter law, the
    /// offset's seed and the filters' durations.
    fn initialize(&mut self, car: &BeltCar, driving: &Driving, total: f32) {
        self.elapsed = 0.0;
        let found = seed(&self.line.points, car.position);
        self.start = self.line.project(
            car.position,
            found.index as f64,
            constant::PROJECTION_TOLERANCE,
        ) as f32;
        let (point, derivative, _) = self.line.curve(f64::from(self.start));
        let point = point.map(|x| x as f32);
        let derivative = derivative.map(|x| x as f32);
        let count = self.line.points.len();
        let scale = st((count as f64 - 1.0) / f64::from(total));
        let initial = st(f64::from(car.forward_speed) * scale);
        let available = (driving.available)((initial / scale) as f32, derivative);
        let difference =
            [0, 1, 2].map(|j| (f64::from(point[j]) - f64::from(car.position[j])) as f32);
        let init = initialize(
            count,
            total,
            car.forward_speed,
            driving.target,
            driving.time,
            available,
            difference,
            derivative,
            car.velocity,
        );
        self.scale = init.scale;
        self.initial = init.initial;
        self.accel = init.accel;
        self.offset.current = init.offset;
        self.offset.rate = init.offset_rate;
        if self.offset.current != self.offset.target || self.offset.rate != self.offset.target_rate
        {
            self.offset.status = 2;
        }
        self.offset.duration = constant::DEFAULT_TIME as f32;
        for filter in &mut self.xy {
            filter.duration = constant::XY_DURATION as f32;
        }
    }

    /// One frame of `dt` seconds (`0x59EC80`): the car moved along the line,
    /// then its four wheels (`0x59CB90`) and its gear and engine speed
    /// (`0x5F50A0`). `resident` is the body's rotation (`0x5F5010`) when
    /// its drive geometry is loaded, which also runs the crest predictor;
    /// `ground` the wheels' ground query; `force_surface` a drag's or
    /// Street X's surface 1. The wheel effects (`0x59DBB0`) are not run.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        car: &mut BeltCar,
        dt: f32,
        driving: &mut Driving,
        geo: &Geometry,
        wheels: &[WheelSpec; 4],
        steering: u16,
        resident: Option<Resident<'_>>,
        force_surface: bool,
        ground: &dyn Fn([f32; 3]) -> Option<GroundHit>,
    ) -> FrameTrace {
        let trace = self.step(car, dt, driving, geo, resident);
        if trace.stopped {
            return trace;
        }
        let pose = car.pose();
        let mut count = car.contacts;
        for (i, spec) in wheels.iter().enumerate() {
            let old = car.wheels[i];
            let at = transform(&pose, spec.xyz);
            car.wheels[i] = wheel(
                &old,
                i,
                spec,
                self.elapsed,
                car.forward_speed,
                steering,
                &pose,
                car.velocity,
                car.omega,
                ground(at),
                0.0,
                force_surface,
                &mut count,
            );
        }
        car.contacts = count;
        let gear = gear_rpm(car.speed, car.road_speed, car.gear, car.rpm, 0.0, 100.0);
        car.gear = gear.gear;
        car.rpm = gear.rpm;
        car.road_speed = gear.speed;
        trace
    }

    /// The frame up to the velocity's commit and the origin (`0x59EC80`),
    /// the wheels aside.
    pub fn step(
        &mut self,
        car: &mut BeltCar,
        dt: f32,
        driving: &mut Driving,
        geo: &Geometry,
        resident: Option<Resident<'_>>,
    ) -> FrameTrace {
        let mut trace = FrameTrace {
            stopped: false,
            prediction: None,
            times: None,
            curvature: 0.0,
            grip: None,
            velocity_before_commit: [0.0; 3],
            divided: false,
        };
        if stops(
            self.line.points.len(),
            self.scale,
            self.initial,
            self.accel,
            self.start,
        ) {
            self.refresh(car, driving);
            car.velocity = [0.0; 3];
            car.forward_speed = 0.0;
            car.speed = 0.0;
            trace.stopped = true;
            return trace;
        }
        if resident.is_some() {
            trace.prediction = Some(predict(
                &self.line,
                self.elapsed,
                0.5,
                self.initial,
                self.scale,
                self.accel,
                self.start,
                geo,
            ));
        }
        let times = advance(self.elapsed, dt, self.scale, self.initial, self.accel);
        self.elapsed = times.elapsed;
        let speed = times.forward_speed;
        let (initial, accel, start) = (self.initial, self.accel, self.start);
        let line = &self.line;
        let at = |t: f32| line.sample(t, initial, accel, start);
        let mut velocity = at(times.xy).velocity;
        for (filter, value) in self.xy.iter_mut().zip(velocity) {
            filter.retarget(value);
            filter.step(dt);
        }
        velocity[0] = self.xy[0].current;
        velocity[1] = self.xy[1].current;
        let later = at(times.lateral);
        let direction = unit(cross(later.velocity, UP));
        self.ring
            .push(dot(later.acceleration, direction, [0, 1, 2]) as f32);
        let curvature = (f64::from(self.ring.mean) * constant::MEAN_WEIGHT
            + f64::from(self.offset.second_derivative()) * constant::SECOND_WEIGHT)
            as f32;
        let rates = [self.lateral[0].rate, self.lateral[1].rate];
        let grip_out = grip(curvature, self.sliding, initial, self.scale, geo, rates);
        if grip_out.changed {
            for (i, filter) in self.lateral.iter_mut().enumerate() {
                if let Some(duration) = grip_out.duration {
                    filter.duration = duration;
                }
                if !grip_out.sliding {
                    filter.rate = grip_out.rates[i];
                    if filter.rate != filter.target_rate {
                        filter.status = 2;
                    }
                }
            }
        }
        self.sliding = grip_out.sliding;
        let factor = grip_out.result_wide * constant::LATERAL_VELOCITY * f64::from(speed);
        let mut delta = direction.map(|x| (f64::from(x) * factor) as f32);
        for (filter, value) in self.lateral.iter_mut().zip(delta) {
            filter.retarget(value);
            filter.step(dt);
        }
        delta[0] = self.lateral[0].current;
        delta[1] = self.lateral[1].current;
        let velocity = [0, 1, 2].map(|j| (f64::from(velocity[j]) + f64::from(delta[j])) as f32);
        let heading = crate::ai_driver::velocity_heading(velocity[0], velocity[1]);
        let current = at(self.elapsed);
        let right = unit(cross(current.velocity, UP));
        self.offset
            .retarget((f64::from(grip_out.result) * constant::LATERAL_OFFSET) as f32);
        self.offset.step(dt);
        let offset = f64::from(self.offset.current);
        let mut position = [0, 1, 2]
            .map(|j| (f64::from(current.position[j]) + f64::from(right[j]) * offset) as f32);
        // Resident, `0x5F5010` after the centre is placed: the fit on the
        // ground at the heading still stored (`+0x40C`, written below),
        // which with all four wheels found also sets the centre's height.
        let rows = match resident {
            Some(Resident::Rotation(m)) => {
                [[m[0], m[1], m[2]], [m[4], m[5], m[6]], [m[8], m[9], m[10]]]
            }
            Some(Resident::Ground(fit)) => match fit(position, car.heading) {
                Some((height, rows)) => {
                    position[2] = height;
                    rows
                }
                None => heading_rows(car.heading),
            },
            None => free_pose(current.velocity, velocity),
        };
        for (r, row) in rows.iter().enumerate() {
            car.rotation[4 * r..4 * r + 3].copy_from_slice(row);
            car.rotation[4 * r + 3] = 0.0;
        }
        let moved = [0, 1, 2].map(|j| (f64::from(position[j]) - f64::from(car.position[j])) as f32);
        let reciprocal = 1.0 / f64::from(dt);
        let turned = heading.wrapping_sub(car.heading) as i16;
        car.omega = [
            0.0,
            0.0,
            (f64::from(turned) * constant::WORD * reciprocal) as f32,
        ];
        trace.divided = f64::from(dt).abs() > constant::TINY_STEP;
        let committed = if trace.divided {
            moved.map(|x| (f64::from(x) * reciprocal) as f32)
        } else {
            normalize_to(moved, speed)
        };
        car.position = position;
        car.heading = heading;
        car.velocity = committed;
        car.forward_speed = speed;
        car.speed = dot(committed, committed, [1, 2, 0]).sqrt() as f32;
        let turned_cog = transform(&car.rotation, car.cog);
        car.origin = [0, 1, 2].map(|j| (f64::from(position[j]) - f64::from(turned_cog[j])) as f32);
        trace.times = Some(times);
        trace.curvature = curvature;
        trace.grip = Some(grip_out);
        trace.velocity_before_commit = velocity;
        trace
    }

    /// The destructor's hand-back (`0x59EB90`): a valid line gives the car
    /// its speed along the line now, `(a t + initial) / scale` when the
    /// scale is over 0.001, along the line's velocity; returns the
    /// velocity, the signed speed and the speed.
    pub fn hand_back(&self) -> Option<([f32; 3], f32, f32)> {
        if !self.valid {
            return None;
        }
        let speed = if f64::from(self.scale).abs() > constant::HANDBACK_SCALE {
            ((f64::from(self.accel) * f64::from(self.elapsed) + f64::from(self.initial))
                / f64::from(self.scale)) as f32
        } else {
            0.0
        };
        let velocity = if speed == 0.0 {
            [0.0; 3]
        } else {
            let sample = self
                .line
                .sample(self.elapsed, self.initial, self.accel, self.start);
            normalize_to(sample.velocity, speed)
        };
        Some((
            velocity,
            speed,
            dot(velocity, velocity, [1, 2, 0]).sqrt() as f32,
        ))
    }
}

impl Geometry {
    /// The grip law's inputs from a `CarTypeInfo` record: the tyre blocks'
    /// scales (`+0x1E8`, `+0x208`), grip (`+0x1EC`, `+0x20C`) and sliding
    /// grip (`+0x1F0`, `+0x210`), the mass (`+0x220`) and the aero terms
    /// (`+0x374`, `+0x378`).
    pub fn from_record(record: &[u8]) -> Option<Geometry> {
        let f = |at: usize| -> Option<f32> {
            Some(f32::from_le_bytes(record.get(at..at + 4)?.try_into().ok()?))
        };
        Some(Geometry {
            d8: f(0x1E8)?,
            f8: f(0x208)?,
            dc: f(0x1EC)?,
            fc: f(0x20C)?,
            e0: f(0x1F0)?,
            f100: f(0x210)?,
            f110: f(0x220)?,
            f264: f(0x374)?,
            f268: f(0x378)?,
        })
    }
}

impl WheelSpec {
    /// The four wheels of a `CarTypeInfo` record.
    pub fn from_record(record: &[u8]) -> Option<[WheelSpec; 4]> {
        let f = |at: usize| -> Option<f32> {
            Some(f32::from_le_bytes(record.get(at..at + 4)?.try_into().ok()?))
        };
        let mut out = [WheelSpec {
            xyz: [0.0; 3],
            radius: 0.0,
        }; 4];
        for (j, wheel) in out.iter_mut().enumerate() {
            let at = 0x120 + 0x30 * j;
            wheel.xyz = [f(at)?, f(at + 4)?, f(at + 8)?];
            wheel.radius = f(at + 0x10)?;
        }
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `0x402180`: a free roam racer just spawned 300 m off at the route
    /// point's 100 m/s rides the belt; each gate alone refuses it, at its
    /// edge where it has one (5 m/s, 120 m and 30 s held, a hair under not).
    #[test]
    fn a_racer_far_from_every_human_rides_the_belt() {
        let far = FarBelt {
            drag: false,
            drift: false,
            path_points: 5,
            crest_timer: false,
            contact_timer: false,
            forward_speed: 100.0,
            wheels_down: 4,
            action: Some(0x13),
            nearest_human: 300.0,
            clock: 120.0,
            result: false,
        };
        assert!(far_belt(&far));
        let edge = FarBelt {
            forward_speed: FAR_BELT_SPEED,
            nearest_human: FAR_BELT_REACH,
            clock: FAR_BELT_CLOCK,
            ..far
        };
        assert!(far_belt(&edge));
        let under = |x: f32| f32::from_bits(x.to_bits() - 1);
        for refused in [
            FarBelt { drag: true, ..far },
            FarBelt { drift: true, ..far },
            FarBelt {
                path_points: 2,
                ..far
            },
            FarBelt {
                crest_timer: true,
                ..far
            },
            FarBelt {
                contact_timer: true,
                ..far
            },
            FarBelt {
                forward_speed: under(FAR_BELT_SPEED),
                ..far
            },
            FarBelt {
                forward_speed: -20.0,
                ..far
            },
            FarBelt {
                wheels_down: 0,
                ..far
            },
            FarBelt {
                action: None,
                ..far
            },
            FarBelt {
                nearest_human: under(FAR_BELT_REACH),
                ..far
            },
            FarBelt {
                clock: under(FAR_BELT_CLOCK),
                ..far
            },
            FarBelt {
                result: true,
                ..far
            },
        ] {
            assert!(!far_belt(&refused), "{refused:?}");
        }
        for kind in [8, 9, 0xA, 0xB, 0xD] {
            assert!(!far_belt(&FarBelt {
                action: Some(kind),
                ..far
            }));
        }
        for kind in [0, 1, 4, 6, 7, 0xC, 0x13] {
            assert!(far_belt(&FarBelt {
                action: Some(kind),
                ..far
            }));
        }
    }

    /// The speed ceiling's step under the top threshold is the f32
    /// hundredth widened (`0x78425C`, `0x5F50A0`, N57b B22), not the decimal.
    #[test]
    fn the_ceiling_steps_down_by_the_f32_hundredth() {
        let top = constant::THRESHOLDS[5];
        let got = gear_rpm(95.0, top as f32, 6, 6000.0, 0.0, 100.0);
        assert_eq!(got.speed_wide, top - f64::from(0.01f32));
        assert_ne!(got.speed_wide, top - 0.01);
    }

    /// Grip at rest asks for nothing and keeps its state; leaving a slide
    /// zeroes the lateral rates (the compiled factor is 0).
    #[test]
    fn the_grip_state_changes_set_the_filters() {
        let geo = Geometry {
            d8: 1.0,
            f8: 1.0,
            dc: 1.0,
            fc: 1.0,
            e0: 1.0,
            f100: 1.0,
            f110: 1.0,
            f264: 0.0,
            f268: 0.0,
        };
        let held = grip(0.0, false, 0.0, 1.0, &geo, [1.0, 2.0]);
        assert!(!held.changed && held.rates == [1.0, 2.0] && held.result == 0.0);
        let slid = grip(20.0, false, 0.0, 1.0, &geo, [1.0, 2.0]);
        assert!(slid.sliding && slid.duration == Some(1.0));
        let recovered = grip(0.0, true, 0.0, 1.0, &geo, [1.0, 2.0]);
        assert!(!recovered.sliding && recovered.rates == [0.0, 0.0]);
        assert_eq!(recovered.duration, Some(0.3));
    }
}
