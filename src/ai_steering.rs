//! An opponent's steering (item 160, S1 of
//! `tools/research-opponents/OPPONENTS.md`): the shared driver's steering
//! chain as the race run reads it (`tools/research-races/RACES.md` R4,
//! `0x421030` to `0x4218AF` and `0x421C27` to `0x422050`).
//!
//! Each frame on the ground the driver measures three errors to its target
//! point (`0x4054D0`): the heading's, the velocity's heading blended in from
//! 5 to 10 m/s, and the lateral angle to its path. Three filters keep each
//! one's recent dt, area and rate in rings of five (`0x576BB0`, `0x576970`);
//! their blend (weights by the squares, one sided when the two disagree)
//! steers by the control mode's linear law (`Ka`, `Kb`, `Kc`), or, for a
//! full-physics or ordinary racer, by the adaptive law (`0x409DA0`): three
//! coefficients, one adapted a frame against timestamped histories
//! (`0x4182C0`, `0x576AA0`), by the mover's parameter family, and below
//! 10 m/s taken from the speed's curves. In the air it holds its word, or
//! after `0x783958` s steers against the slip (`0x4218E4`). The result is
//! clamped to 45 degrees and slewed into the stored steering word by the
//! speed's range curve (`0x421C27`).
//!
//! The contact override (`0x42175D`) and the reverse gear's negation come
//! from the speed law's side (`ai_driver`, S2) as inputs.
//!
//! The arithmetic follows the research's transliteration
//! (`r4_steering_vectors.py`, `r4_control_eval.py`, `r4_slew_vectors.py`,
//! `r4_actuator_vectors.py`): wide intermediates, `f32` stores where the
//! instructions store.

use crate::ai_driver_tables as t;

/// `x` as an `f32` stores it.
pub fn f32w(x: f64) -> f64 {
    f64::from(x as f32)
}

pub fn clamp(x: f64, low: f64, high: f64) -> f64 {
    high.min(low.max(x))
}

pub fn sign(x: f64) -> f64 {
    if x > 0.0 {
        1.0
    } else if x < 0.0 {
        -1.0
    } else {
        0.0
    }
}

/// A ring of up to five samples (`0x579F20`, `0x576970`): `0x576992`
/// stores the sum as an `f32` but subtracts the displaced sample from the
/// wide one.
#[derive(Clone, Debug, PartialEq)]
pub struct Ring {
    pub capacity: u8,
    pub count: u8,
    pub index: u8,
    pub total: f32,
    pub mean: f32,
    pub samples: [f32; 5],
}

impl Ring {
    pub fn new(capacity: u8) -> Self {
        Self {
            capacity: capacity.clamp(1, 5),
            count: 0,
            index: 0,
            total: 0.0,
            mean: 0.0,
            samples: [0.0; 5],
        }
    }

    pub fn append(&mut self, value: f64) {
        let value = value as f32;
        self.count = (self.count + 1).min(self.capacity);
        let index = usize::from(self.index);
        let added = f64::from(self.total) + f64::from(value);
        self.total = (added - f64::from(self.samples[index])) as f32;
        self.samples[index] = value;
        self.mean = (f64::from(self.total) / f64::from(self.count)) as f32;
        self.index = ((index + 1) % usize::from(self.capacity)) as u8;
    }

    /// `0x5769D0`: every sample `value`, the count cleared; the index and
    /// the mean kept.
    fn fill(&mut self, value: f64) {
        let value = value as f32;
        for sample in &mut self.samples[..usize::from(self.capacity)] {
            *sample = value;
        }
        self.total = (f64::from(self.capacity) * f64::from(value)) as f32;
        self.count = 0;
    }
}

impl Default for Ring {
    fn default() -> Self {
        Self::new(5)
    }
}

/// A filter (`0x4016B0(area, rate, scale)`): the driver's P, Q and R are
/// (5, 5, 30), the speed law's (4, 4, 30).
#[derive(Clone, Debug, PartialEq)]
pub struct History {
    pub dt: Ring,
    pub area: Ring,
    pub rate: Ring,
    pub gain: f32,
    pub old: f32,
    pub error: f32,
}

impl Default for History {
    fn default() -> Self {
        Self::new(5, 5, 30.0)
    }
}

impl History {
    pub fn new(area: u8, rate: u8, scale: f32) -> Self {
        Self {
            dt: Ring::new(area),
            area: Ring::new(area),
            rate: Ring::new(rate),
            gain: scale,
            old: 0.0,
            error: 0.0,
        }
    }

    /// `0x57A010` (the area and rate) or `0x576C40` (the rate only); the dt
    /// ring is kept.
    pub fn reset(&mut self, value: f32, area: bool) {
        self.error = 0.0;
        self.old = value;
        if area {
            self.area.fill(f64::from(value));
        }
        self.rate.fill(f64::from(value));
    }

    /// `0x576BB0`: the new error, its trapezoid area and its rate.
    pub fn update(&mut self, error: f64, dt: f32, suppress_rate: bool, suppress_area: bool) {
        self.old = self.error;
        self.error = error as f32;
        let delta = f64::from(self.error) - f64::from(self.old);
        let dt = f64::from(dt);
        let area = if suppress_area {
            0.0
        } else {
            f32w((0.5 * delta + f64::from(self.old)) * dt)
        };
        let rate = if suppress_rate { 0.0 } else { f32w(delta / dt) };
        self.dt.append(dt);
        self.area.append(area);
        self.rate.append(rate);
    }

    /// The area's sum normalised by the dt's and the gain (wide, unstored).
    pub fn normalized(&self) -> f64 {
        if self.area.count == 0 {
            return 0.0;
        }
        f64::from(self.area.total) * f64::from(self.area.count)
            / (f64::from(self.dt.total) * f64::from(self.gain))
    }
}

/// The three errors (`0x4054D0`), radians.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Errors {
    pub heading: f32,
    pub velocity_blend: f32,
    pub lateral: f32,
    pub alpha: f64,
}

/// An angle word wrapped to plus or minus pi.
fn wrapped(word: i64) -> f32 {
    let mut angle = ((word & 0xFFFF) as f64 * f64::from(t::WORD_TO_RADIANS)) as f32;
    if f64::from(angle) > f64::from(t::PI) {
        angle = (f64::from(angle) - f64::from(t::TAU)) as f32;
    } else if f64::from(angle) < -f64::from(t::PI) {
        angle = (f64::from(angle) + f64::from(t::TAU)) as f32;
    }
    angle
}

/// The errors to the target point's word (`0x43E6D0`'s heading words): the
/// car's heading, its velocity's (blended in from 5 to 10 m/s, `0x7E9D34`),
/// and the lateral angle word (`atan2` of 5 and the path's lateral offset).
pub fn errors(
    target_word: i64,
    heading_word: i64,
    velocity_word: i64,
    speed: f32,
    lateral_word: i64,
) -> Errors {
    let heading = wrapped(heading_word - target_word);
    let alpha = clamp((f64::from(speed) - 5.0) / 5.0, 0.0, 1.0);
    let velocity = wrapped(velocity_word - target_word);
    let velocity_blend = if alpha <= 0.0 {
        heading
    } else {
        (f64::from(velocity) * alpha + (1.0 - alpha) * f64::from(heading)) as f32
    };
    Errors {
        heading,
        velocity_blend,
        lateral: wrapped(lateral_word),
        alpha,
    }
}

/// The two filters' blend (`0x421212` .. `0x421423`) and the linear law.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blend {
    pub w_p: f64,
    pub w_r: f64,
    pub error: f32,
    pub normalized_history: f32,
    pub mean_rate: f32,
    pub clamped_history: f64,
    pub clamped_rate: f64,
    pub steering_radians: f32,
}

fn weights(p: f32, r: f32) -> (f64, f64) {
    let (p, r) = (f64::from(p), f64::from(r));
    if p * r < 0.0 {
        return (1.0, 0.0);
    }
    let squared = f32w(f32w(p * p) + f32w(r * r));
    if squared < f64::from(t::EPSILON) {
        return (0.5, 0.5);
    }
    let reciprocal = f32w(1.0 / squared);
    (reciprocal * f32w(p * p), reciprocal * f32w(r * r))
}

/// P's and R's errors, normalised histories and mean rates blended, and the
/// linear law of control mode `mode`.
pub fn blend(p: f32, r: f32, hp: f64, hr: f64, tp: f32, tr: f32, mode: usize) -> Blend {
    let (w_p, w_r) = weights(p, r);
    let error = (w_p * f64::from(p) + w_r * f64::from(r)) as f32;
    let normalized_history = (w_p * hp + w_r * hr) as f32;
    let mean_rate = (w_p * f64::from(tp) + w_r * f64::from(tr)) as f32;
    let limit = f64::from(t::HISTORY_LIMIT);
    let clamped_history = clamp(f64::from(normalized_history), -limit, limit);
    let clamped_rate = clamp(f64::from(mean_rate), -1.0, 1.0);
    let steering_radians = (-f64::from(t::KA[mode]) * f64::from(error)
        - f64::from(t::KB[mode]) * clamped_rate
        - f64::from(t::KC[mode]) * clamped_history) as f32;
    Blend {
        w_p,
        w_r,
        error,
        normalized_history,
        mean_rate,
        clamped_history,
        clamped_rate,
        steering_radians,
    }
}

/// A timestamped history (`0x576AA0`): values in slots by write order, each
/// with its time, those older than the window dropped; a zero value at time
/// zero is an empty slot.
#[derive(Clone, Debug, PartialEq)]
pub struct TimedHistory {
    pub window: f32,
    pub values: Vec<f32>,
    pub times: Vec<f32>,
    pub count: u8,
    pub write: usize,
    pub oldest: usize,
    pub total: f32,
    pub mean: f32,
}

impl Default for TimedHistory {
    fn default() -> Self {
        let window = t::ADAPTIVE_PERIOD;
        // 45 samples a second over the window, rounded.
        let capacity = (f64::from(window) * 45.0 + 0.5).trunc() as usize;
        Self {
            window,
            values: vec![0.0; capacity],
            times: vec![0.0; capacity],
            count: 0,
            write: 0,
            oldest: 0,
            total: 0.0,
            mean: 0.0,
        }
    }
}

impl TimedHistory {
    pub fn append(&mut self, value: f64, time: f64) {
        let (value, time) = (value as f32, time as f32);
        let capacity = self.values.len();
        let write = self.write;
        if self.values[write] == 0.0 && self.times[write] == 0.0 {
            self.count = self.count.wrapping_add(1);
        } else {
            self.total = (f64::from(self.total) - f64::from(self.values[write])) as f32;
        }
        self.total = (f64::from(self.total) + f64::from(value)) as f32;
        self.values[write] = value;
        self.times[write] = time;
        let mut visited = 0;
        while f64::from(time) - f64::from(self.times[self.oldest]) > f64::from(self.window) {
            let oldest = self.oldest;
            if self.times[oldest] > 0.0 {
                self.total = (f64::from(self.total) - f64::from(self.values[oldest])) as f32;
                self.values[oldest] = 0.0;
                self.times[oldest] = 0.0;
                self.count = self.count.wrapping_sub(1);
            }
            self.oldest = (oldest + 1) % capacity;
            visited += 1;
            if visited > capacity {
                break;
            }
        }
        self.mean = if self.count != 0 {
            (f64::from(self.total) / f64::from(self.count)) as f32
        } else {
            f32::NAN
        };
        self.write = (write + 1) % capacity;
    }
}

/// `0x409EA0`: the feedback over a coefficient's history, held to 1,000.
pub fn normalize(feedback: f64, history: f64) -> f64 {
    if history.abs() > f64::from(1e-9f32) {
        return clamp(feedback / history, -1000.0, 1000.0);
    }
    if feedback.abs() <= f64::from(0.001f32) {
        return 0.0;
    }
    sign(feedback)
}

/// `0x4182C0`'s update by method (the racer's is 0).
pub fn term(method: u8, q: f64, gain: f64, error: f64, third: f64, denominator: f64) -> f64 {
    match method {
        0 => -q * gain * error,
        1 => -q * gain * error / (q * q + denominator),
        2 => -sign(error) * q * gain,
        3 => -sign(q) * gain * error,
        4 => -sign(error) * sign(q) * gain,
        5 => -gain * error * third,
        _ => 0.0,
    }
}

/// The adaptive object (`0x409B50`, its vtable `0x78463C`), the steering's
/// and the speed law's.
#[derive(Clone, Debug, PartialEq)]
pub struct Adaptive {
    pub method: u8,
    pub period: f32,
    pub thresholds: [f32; 3],
    pub gains: [f32; 3],
    /// The inputs' clamps (`A+0x04` ..).
    pub bounds: [[f32; 2]; 3],
    /// The coefficients' clamps (`A+0x24` ..).
    pub coefficient_bounds: [[f32; 2]; 3],
    pub weights: [f32; 3],
    pub denominator: f32,
    pub histories: [TimedHistory; 3],
    pub feedback: TimedHistory,
    pub old_error: f32,
}

impl Default for Adaptive {
    fn default() -> Self {
        let d = t::ADAPTIVE_DEFAULTS;
        Self {
            method: 0,
            period: d[0],
            thresholds: [d[1]; 3],
            gains: [d[7]; 3],
            bounds: [[d[4], d[5]]; 3],
            coefficient_bounds: [[d[2], d[3]]; 3],
            weights: [0.0; 3],
            denominator: d[6],
            histories: Default::default(),
            feedback: TimedHistory::default(),
            old_error: 0.0,
        }
    }
}

/// What one adaptive update did.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Adaptation {
    pub index: usize,
    pub normalized: f64,
    pub delta: f32,
}

impl Adaptive {
    /// One frame (`0x4182C0`): the coefficient the tick picks adapts, every
    /// history takes its delta at the tick's time, and the feedback the
    /// error's rate.
    pub fn update(
        &mut self,
        inputs: [f64; 3],
        error: f64,
        dt: f32,
        third: f64,
        tick: u32,
    ) -> Adaptation {
        let index = ((f64::from(tick) / f64::from(self.period)) * f64::from(t::TICK_SECONDS))
            .trunc() as u64 as usize
            % 3;
        let mut delta = 0.0f32;
        let mut normalized = 0.0;
        if inputs[index].abs() >= f64::from(self.thresholds[index]) {
            normalized = normalize(
                f64::from(self.feedback.mean),
                f64::from(self.histories[index].mean),
            );
            delta = term(
                self.method,
                normalized,
                f64::from(self.gains[index]),
                error,
                third,
                f64::from(self.denominator),
            ) as f32;
            let [low, high] = self.coefficient_bounds[index];
            self.weights[index] = clamp(
                f64::from(self.weights[index]) + f64::from(delta) * f64::from(dt),
                f64::from(low),
                f64::from(high),
            ) as f32;
        }
        let time = f32w(f64::from(tick) * f64::from(t::TICK_SECONDS));
        for (slot, history) in self.histories.iter_mut().enumerate() {
            history.append(if slot == index { f64::from(delta) } else { 0.0 }, time);
        }
        let rate =
            (error - f64::from(self.old_error)) / f64::from(dt).max(f64::from(t::FEEDBACK_DT_MIN));
        self.feedback.append(rate, time);
        self.old_error = error as f32;
        Adaptation {
            index,
            normalized,
            delta,
        }
    }

    /// `0x409DA0`: the clamped inputs by their coefficients.
    pub fn output(&self, inputs: [f64; 3]) -> f64 {
        let mut sum = 0.0;
        for ((value, [low, high]), weight) in inputs.iter().zip(self.bounds).zip(self.weights) {
            sum += clamp(*value, f64::from(low), f64::from(high)) * f64::from(weight);
        }
        sum
    }
}

/// A uniform curve at `x` (`0x5764D0`), its parameter stored as an `f32`.
pub fn uniform(curve: &t::Uniform, x: f32) -> f64 {
    let at = f32w((f64::from(x) - f64::from(curve.min)) * f64::from(curve.reciprocal));
    sample_at(curve, at)
}

/// The same with the parameter kept wide, as the slew samples its curves.
pub fn sample(curve: &t::Uniform, x: f64) -> f64 {
    sample_at(
        curve,
        (x - f64::from(curve.min)) * f64::from(curve.reciprocal),
    )
}

fn sample_at(curve: &t::Uniform, at: f64) -> f64 {
    let values = curve.values;
    if at < 0.0 {
        return f64::from(values[0]);
    }
    let index = at.trunc() as usize;
    if index >= values.len() - 1 {
        return f64::from(values[values.len() - 1]);
    }
    let fraction = at - index as f64;
    f64::from(values[index]) * (1.0 - fraction) + f64::from(values[index + 1]) * fraction
}

/// An XY table at `x` (`0x40C840`), its rows' x ascending.
pub fn xy(rows: &[[f32; 2]], x: f32) -> f64 {
    let x = f64::from(x);
    let row = |index: usize| (f64::from(rows[index][0]), f64::from(rows[index][1]));
    if rows.len() < 2 || x <= row(0).0 {
        return row(0).1;
    }
    if x >= row(rows.len() - 1).0 {
        return row(rows.len() - 1).1;
    }
    for pair in 0..rows.len() - 1 {
        let ((a, b), (c, d)) = (row(pair), row(pair + 1));
        if a <= x && x < c {
            let fraction = if (c - a).abs() <= f64::from(t::XY_EPSILON) {
                0.5
            } else {
                (x - a) / (c - a)
            };
            return b + (d - b) * fraction;
        }
    }
    row(0).1
}

/// The final slew (`0x421C27` .. `0x421E96`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Slew {
    pub limit_degrees: f64,
    pub target_normalized: f64,
    pub current_normalized: f64,
    pub rate: f64,
    pub returning: bool,
    pub delta: f64,
    pub output_degrees: f64,
    pub stored_u16: u16,
}

/// What the slew needs of the race and the car.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SlewMode {
    /// The control mode was 3 or 4 before the timers (`simpleFlag`).
    pub simple: bool,
    pub drag: bool,
    /// The drift's alternative driver, or a drift.
    pub alternate: bool,
    pub drift: bool,
}

/// `desired_radians` from `current_degrees`, held to the speed's range and
/// rate, and stored as the steering word.
pub fn slew(
    current_degrees: f64,
    desired_radians: f64,
    speed: f64,
    error: f64,
    dt: f64,
    mode: SlewMode,
    vehicle_scale: f64,
) -> Slew {
    let limit = if !mode.simple && !mode.drag && (mode.alternate || mode.drift) {
        45.0
    } else {
        clamp(
            sample(&t::SLEW_SPEED_RANGE, speed) * f64::from(t::SLEW_RANGE_SCALE),
            0.0,
            f64::from(t::SLEW_RANGE_MAX),
        )
    };
    let target = clamp(
        desired_radians / (limit * f64::from(t::RADIANS_PER_DEGREE)),
        -1.0,
        1.0,
    );
    let current = current_degrees / limit;
    let (rate, returning) = if mode.simple {
        let mut rate = sample(&t::SLEW_SIMPLE_SPEED, speed)
            * sample(
                &t::SLEW_SIMPLE_ERROR,
                (error * f64::from(t::DEGREES_PER_RADIAN)).abs(),
            )
            * f64::from(t::SLEW_SIMPLE_SCALE);
        let returning = (current > 0.0 && target < current) || (current < 0.0 && current < target);
        if returning {
            rate *= f64::from(t::SLEW_RETURN);
        }
        (rate, returning)
    } else {
        (f64::from(t::SLEW_RATE), false)
    };
    let step = rate * dt.max(f64::from(t::SLEW_DT_MIN));
    let delta = clamp(target - current, -step, step);
    let output_degrees = (current + delta) * limit * if mode.simple { vehicle_scale } else { 1.0 };
    let scaled = (output_degrees * f64::from(t::WORD_SCALE)).trunc() as i64;
    let stored_u16 = ((scaled as f64 / 360.0).trunc() as i64 & 0xFFFF) as u16;
    Slew {
        limit_degrees: limit,
        target_normalized: target,
        current_normalized: current,
        rate,
        returning,
        delta,
        output_degrees,
        stored_u16,
    }
}

/// The airborne steering (`0x4218E4`): in the air longer than `0x783958` s
/// against the slip (a mellow car's held to `0x78393C` degrees), sooner the
/// word it holds; the adaptive coefficients held under the family's
/// airborne bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Airborne {
    pub steering: f32,
    pub weights: [f32; 3],
}

pub fn airborne(
    age: f64,
    old_word: u16,
    slip: f32,
    mover: u8,
    weights: [f32; 3],
    model_flag: bool,
) -> Airborne {
    let angle = if age > f64::from(t::AIR_AGE) {
        let mut angle = -f64::from(slip);
        if mover == 3 {
            angle = clamp(
                angle,
                f32w(f64::from(t::AIR_ANGLE) * f64::from(t::NEG_RADIANS_PER_DEGREE)),
                f32w(f64::from(t::AIR_ANGLE) * f64::from(t::RADIANS_PER_DEGREE)),
            );
        }
        angle
    } else {
        let mut angle = f64::from(old_word) * f64::from(t::WORD_TO_RADIANS);
        if angle > f64::from(t::PI) {
            angle -= f64::from(t::TAU);
        } else if angle < f64::from(t::NEG_PI) {
            angle += f64::from(t::TAU);
        }
        angle
    };
    let family = if mover == 1 {
        if model_flag {
            &t::FAMILY_FULL_MODEL
        } else {
            &t::FAMILY_FULL
        }
    } else {
        &t::FAMILY_OTHER
    };
    let upper = [family[9], family[10], family[11]];
    Airborne {
        steering: clamp(angle, f64::from(t::STEER_MIN), f64::from(t::STEER_MAX)) as f32,
        weights: [0, 1, 2].map(|i| weights[i].min(upper[i])),
    }
}

/// Which law steered a frame.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Branch {
    Linear,
    Adaptive,
    Airborne,
}

/// The driver's steering state: the three filters, the adaptive object and
/// its inputs, the stored word, the mode timer (`D+0x248`) and the tick the
/// car left the ground.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Steering {
    pub histories: [History; 3],
    pub adaptive: Adaptive,
    pub adaptive_inputs: [f32; 3],
    pub word: u16,
    pub mode_timer: f32,
    pub air_tick: u32,
}

/// One frame's inputs.
#[derive(Clone, Copy, Debug)]
pub struct Frame {
    /// The race clock's ticks (4,000 a second).
    pub tick: u32,
    pub dt: f32,
    /// The car's mover (1 full physics, 3 mellow, 4 belt ...).
    pub mover: u8,
    /// The controller kind (3 a racer, 4 traffic).
    pub controller: u8,
    /// The car's speed and its forward component, m/s.
    pub speed: f32,
    pub forward: f32,
    /// The target point's, the car's and the velocity's heading words, and
    /// the lateral angle word.
    pub target_word: i64,
    pub body_word: i64,
    pub velocity_word: i64,
    pub lateral_word: i64,
    /// Either front wheel on the ground (the car's `+0x390`, `+0x391`).
    pub front: bool,
    /// The car's slip angle, radians (the airborne law's).
    pub slip: f32,
    /// The filters' reset request (`D+0x250`): 1 area and rate, 2 rate, 4
    /// no rate sample this frame.
    pub reset: u8,
    /// `D+0x24C`: the forced mode 6.
    pub forced: bool,
    /// The model's `+0x88A`.
    pub model_flag: bool,
    /// The setup's `+0x43`, or Street X (`0x401930`).
    pub street: bool,
    pub drag: bool,
    pub alternate: bool,
    pub drift: bool,
    /// The car is a race participant (the drag's third curve).
    pub participant: bool,
    /// The simple driver's vehicle scale (`car.ptr20.float270`).
    pub vehicle_scale: f32,
    /// The reverse gear's negation (the gear law's).
    pub negate: bool,
    /// The contact override's steering, when it qualifies.
    pub contact_steering: Option<f32>,
}

impl Default for Frame {
    fn default() -> Self {
        Self {
            tick: 1000,
            dt: 0.016,
            mover: 1,
            controller: 3,
            speed: 20.0,
            forward: 20.0,
            target_word: 0,
            body_word: 0,
            velocity_word: 0,
            lateral_word: 0,
            front: true,
            slip: 0.0,
            reset: 0,
            forced: false,
            model_flag: false,
            street: false,
            drag: false,
            alternate: false,
            drift: false,
            participant: true,
            vehicle_scale: 1.0,
            negate: false,
            contact_steering: None,
        }
    }
}

/// What one frame steered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steered {
    pub mode: usize,
    pub simple: bool,
    pub errors: Errors,
    /// The filters' blend, on the ground.
    pub blend: Option<Blend>,
    pub branch: Branch,
    pub adaptation: Option<Adaptation>,
    pub air: Option<Airborne>,
    /// The desired steering, radians, after the 45 degree clamp and before
    /// the reverse gear's negation.
    pub steering: f32,
    pub slew: Option<Slew>,
    pub local_dt: f32,
    /// The word before this frame.
    pub old_word: u16,
}

impl Steering {
    /// The control mode (`0x421030`): the mover's, 5 while the timer runs,
    /// 6 when forced; and whether it was simple (3 or 4) before them.
    fn mode(&mut self, frame: &Frame) -> (usize, bool) {
        let initial = match frame.mover {
            1 => 1,
            3 if frame.controller == 4 => 4,
            3 | 4 => 0,
            _ => 3,
        };
        let remaining = f64::from(self.mode_timer) - f64::from(frame.dt);
        self.mode_timer = remaining as f32;
        let mode = if frame.forced {
            6
        } else if remaining > 0.0 {
            5
        } else {
            initial
        };
        (mode, initial == 3 || initial == 4)
    }

    /// The frame's desired steering: the filters and the law on the ground,
    /// the airborne law in the air; not yet slewed.
    pub fn steer(&mut self, frame: &Frame) -> Steered {
        let old_word = self.word;
        let speed = frame.speed;
        let (mode, simple) = self.mode(frame);
        let local_dt = if f64::from(frame.dt) > f64::from(t::SLEW_DT_MIN) {
            frame.dt
        } else {
            f32::from_bits(0x38D1_B717)
        };
        let errors = errors(
            frame.target_word,
            frame.body_word,
            frame.velocity_word,
            speed,
            frame.lateral_word,
        );
        let measured = [errors.heading, errors.lateral, errors.velocity_blend];
        let mut reset = frame.reset;
        if reset == 1 || reset == 2 {
            for (history, &error) in self.histories.iter_mut().zip(&measured) {
                history.reset(error, reset == 1);
            }
            reset = 0;
        }
        let mut steered = Steered {
            mode,
            simple,
            errors,
            blend: None,
            branch: Branch::Linear,
            adaptation: None,
            air: None,
            steering: 0.0,
            slew: None,
            local_dt,
            old_word,
        };
        if !frame.front {
            if self.air_tick == 0 || self.air_tick == 0x7FFF_FFFF {
                self.air_tick = frame.tick;
            }
            // Signed 32-bit ticks (`0x421911`, N57b B14).
            let age = f64::from(frame.tick.wrapping_sub(self.air_tick) as i32)
                * f64::from(t::TICK_SECONDS);
            let air = airborne(
                age,
                old_word,
                frame.slip,
                frame.mover,
                self.adaptive.weights,
                frame.model_flag,
            );
            self.adaptive.weights = air.weights;
            steered.branch = Branch::Airborne;
            steered.air = Some(air);
            steered.steering = air.steering;
            return steered;
        }
        self.air_tick = 0;
        for (history, &error) in self.histories.iter_mut().zip(&measured) {
            history.update(f64::from(error), frame.dt, reset == 4, false);
        }
        let [p, _, r] = &self.histories;
        let blend = blend(
            p.error,
            r.error,
            p.normalized(),
            r.normalized(),
            p.rate.mean,
            r.rate.mean,
            mode,
        );
        steered.blend = Some(blend);
        let adaptive = !(simple || frame.mover == 4 || mode == 5);
        let mut steering = if !adaptive {
            blend.steering_radians
        } else {
            steered.branch = Branch::Adaptive;
            self.adaptive_inputs = [
                -blend.error,
                (-blend.clamped_history) as f32,
                (-blend.clamped_rate) as f32,
            ];
            let inputs = self.adaptive_inputs.map(f64::from);
            let family = if frame.mover == 1 {
                if frame.model_flag {
                    &t::FAMILY_FULL_MODEL
                } else {
                    &t::FAMILY_FULL
                }
            } else if frame.street {
                &t::FAMILY_STREET
            } else {
                &t::FAMILY_OTHER
            };
            let a = &mut self.adaptive;
            a.period = t::ADAPTIVE_PERIOD;
            a.thresholds = [t::ADAPTIVE_THRESHOLD; 3];
            a.gains = [family[0], family[1], family[2]];
            a.coefficient_bounds = [
                [family[4], family[3]],
                [family[6], family[5]],
                [family[8], family[7]],
            ];
            let degrees = f64::from(t::DEGREES_PER_RADIAN);
            let sign_rate = blend.clamped_rate.abs()
                * if blend.clamped_rate * f64::from(blend.error) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
            let curve = xy(
                &t::ERROR_CURVE,
                (f64::from(blend.error) * degrees).abs() as f32,
            );
            let feedback = f32w(f32w(sign_rate * degrees) - curve);
            steered.adaptation = Some(a.update(inputs, feedback, frame.dt, -100_000.0, frame.tick));
            if f64::from(frame.forward) < f64::from(t::SLOW_SPEED) {
                let third = if frame.drag && frame.participant {
                    &t::CURVE_7E9D6C
                } else {
                    &t::CURVE_7E9D58
                };
                a.weights = [&t::CURVE_7E9D44, &t::CURVE_7E9D80, third]
                    .map(|curve| uniform(curve, speed) as f32);
            }
            let mut steering = a.output(inputs) as f32;
            if f64::from(self.adaptive_inputs[2]) > f64::from(t::RATE_LIMIT) {
                steering = (f64::from(steering) * f64::from(t::RATE_MULTIPLIER)) as f32;
            }
            steering
        };
        if let Some(contact) = frame.contact_steering {
            steering = contact;
        }
        steered.steering = clamp(
            f64::from(steering),
            f64::from(t::STEER_MIN),
            f64::from(t::STEER_MAX),
        ) as f32;
        steered
    }

    /// The desired steering, negated in reverse, slewed into the word.
    pub fn slew_to(&mut self, frame: &Frame, steered: &mut Steered, negate: bool) {
        let steering = if negate {
            -steered.steering
        } else {
            steered.steering
        };
        let speed = frame.speed;
        let signed_speed = if frame.forward < 0.0 { -speed } else { speed };
        let mut degrees = f64::from(steered.old_word) * f64::from(t::WORD_DEGREES);
        if degrees > 180.0 {
            degrees = f32w(degrees - 360.0);
        }
        let slew = slew(
            degrees,
            f64::from(steering),
            f64::from(signed_speed),
            steered.blend.map_or(0.0, |blend| f64::from(blend.error)),
            f64::from(steered.local_dt),
            SlewMode {
                simple: steered.simple,
                drag: frame.drag,
                alternate: frame.alternate,
                drift: frame.drift,
            },
            f64::from(frame.vehicle_scale),
        );
        self.word = slew.stored_u16;
        steered.slew = Some(slew);
    }

    /// One frame: steer, then slew with the frame's own negation.
    pub fn frame(&mut self, frame: &Frame) -> Steered {
        let mut steered = self.steer(frame);
        self.slew_to(frame, &mut steered, frame.negate);
        steered
    }
}
