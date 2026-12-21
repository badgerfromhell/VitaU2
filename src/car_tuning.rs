//! Performance tuning: the dyno's settings as the original builds them into
//! the car (item 80, 2026-09-28, `tools/research-dyno/DYNO.md`).
//!
//! A setup is 41 bytes: 23 scalar settings, then the ECU's and the turbo's
//! torque curves of nine points each, all 100 at rest. Each byte is a slider
//! `s = clamp((byte - 100) x 0.01, -1, 1)` (`0x59AEE0`), and a setting's lane
//! becomes `c + (hi - lo) s`, held to its window `[lo, hi]`, where `c` is the
//! lane as the upgrades left it (`0x5B4780`). A setting is there only while a
//! part naming it in `GLOBALB`'s `0x34A1A` table is fitted, its window set by
//! the highest-ranked such part; a stock car has none, and is not tuned.
//!
//! The original applies the setup to its own form of the upgraded record,
//! whose gearbox block is copied in and whose torque curve has the turbo's
//! added (`0x5AC4F0`); the runtime's readers do both themselves
//! (`car_upgrades::upgrade_record`). [`tune_record`] builds that form, tunes
//! it and writes each tuned lane back where the runtime's readers look.
//!
//! Free roam builds the car with profile 0, Circuit (`0x5404A0` ->
//! `0x516AC0`); races pick theirs by type. Everything here is a port of
//! `tuner.py`, which rebuilds six of the seven tuned profiles in the
//! PC save byte for byte. Intermediate sums are kept in `f64` and
//! rounded where the original stores a float, as the x87 code does. The
//! unique parts' bonuses come off before and go back after
//! (`0x599D90`, `0x5B4BCF`; `car_upgrades::upgraded_bundle`).

use crate::car_upgrades::{Fitted, PART_COUNT, RECORD_BYTES};

/// A setup's bytes.
pub const SETUP_BYTES: usize = 41;
/// Settings 0 to 22 are scalars; 23 and 24 the two curves.
pub const SETTING_COUNT: usize = 25;
pub const SCALAR_COUNT: usize = 23;
pub const ECU_CURVE: usize = 23;
pub const TURBO_CURVE: usize = 24;
pub const CURVE_POINTS: usize = 9;
/// The five profiles a car keeps (`0x549760`'s titles).
pub const PROFILE_COUNT: usize = 5;
pub const PROFILE_NAMES: [&str; PROFILE_COUNT] = ["Circuit", "Drag", "Drift", "Street X", "URL"];

/// The profile a race builds the player's car with, the canon table that
/// `test_track::career` (which builds the race's car) is pinned against:
/// each race kind's setup
/// calls `0x525ED0(players, profile)`, which builds the car of the pool's
/// slot with that profile (its vtable `+0xC`). A Quick Race dispatches on
/// `0x83AAB4` (`0x53FC20`, table `0x53FCF8`), a career race on `0x850088`
/// (`0x53FD30`, the same setups): circuits, sprints, kind 7 and Free Run
/// (9) Circuit (`0x53F150`, `0x53F580`); a drag Drag (`0x53F690`); a drift
/// Drift (`0x53F830`), kind 11 too (`0x526720`); Street X (5 and 10)
/// Street X (`0x53F370`); U.R.L. (4) URL (`0x53FA40`). Any other kind, and
/// free roam (`0x5404A0` -> `0x528600(ride, 0)`), Circuit.
#[cfg(test)]
pub fn race_profile(kind: u32) -> usize {
    match kind {
        2 => 1,
        3 | 11 => 2,
        5 | 10 => 3,
        4 => 4,
        _ => 0,
    }
}

/// Each setting's label (`0x50FE90`, English.bin).
pub const SETTING_NAMES: [&str; SETTING_COUNT] = [
    "Front Springs",
    "Front Shocks",
    "Front Sway Bar",
    "Front Lowering",
    "Rear Springs",
    "Rear Shocks",
    "Rear Sway Bar",
    "Rear Lowering",
    "Steering Ratio",
    "Final Drive Ratio",
    "1st Gear",
    "2nd Gear",
    "3rd Gear",
    "4th Gear",
    "5th Gear",
    "6th Gear",
    "Rate of Depletion",
    "Nitrous Torque",
    "Brake Bias",
    "Front Tire Grip",
    "Rear Tire Grip",
    "Front Downforce",
    "Rear Downforce",
    "ECU Torque Curve",
    "Turbo Torque Curve",
];

const CAREER_CONTAINER: u32 = 0x8003_4A10;
const TUNING_CHUNK: u32 = 0x0003_4A1A;
const TUNING_RECORD_BYTES: usize = 24;
/// A display end of -99.99 means "the lane in units" (`0x5B09A0`).
const NO_DISPLAY_END: f32 = -99.99;

/// The executable's constants, `SPEED2.EXE`'s `.rdata`, by address.
mod constant {
    /// 0x7842A8, mph to m/s.
    pub const MPH_TO_MS: f32 = f32::from_bits(0x3EE4_E0C2);
    /// 0x7A1D38, rpm to rad/s at the redline.
    pub const REDLINE_TO_RAD: f32 = f32::from_bits(0x3DD6_7744);
    /// 0x7A1AD4 and 0x7A1AD0: the speeds a gear's window puts the redline at.
    pub const GEAR_TOP_SPEED: f32 = f32::from_bits(0x42DF_837E);
    pub const GEAR_LOW_SPEED: f32 = f32::from_bits(0x3F8F_0C79);
    /// 0x7A2380, the bottle's longest.
    pub const NOS_MAX: f32 = f32::from_bits(0x4130_0000);
    /// 0x7A1ACC, the least two gears stay apart.
    pub const GEAR_GAP: f32 = f32::from_bits(0x3D4C_CCCD);
    /// 0x7A0354.
    pub const EPSILON: f32 = f32::from_bits(0x33D6_BF95);
    /// 0x79BEF8, kW per N m rpm.
    pub const KW_PER_NM_RPM: f32 = f32::from_bits(0x38DB_98D9);
    /// 0x7A2384, rpm to rad/s.
    pub const RPM_TO_RAD: f32 = f32::from_bits(0x3DD6_7344);
    /// 0x785B80, the peak power's step.
    pub const POWER_STEP_RPM: f32 = f32::from_bits(0x4248_0000);
    /// 0x788164 and 0x79DA34.
    pub const EIGHTH: f32 = f32::from_bits(0x3E00_0000);
    pub const NINTH: f32 = f32::from_bits(0x3DE3_8E39);
    /// 0x7A1E6C, 0x7904FC, 0x78426C, 0x79BEFC, 0x7A1E54: display units.
    pub const M_TO_IN: f32 = f32::from_bits(0x421D_7AE1);
    pub const MS_TO_KMH: f32 = f32::from_bits(0x4066_6666);
    pub const MS_TO_MPH: f32 = f32::from_bits(0x400F_2B02);
    pub const NM_TO_FTLB: f32 = f32::from_bits(0x3F3C_D0DF);
    pub const KMH_TO_MS: f32 = f32::from_bits(0x3E8E_38E4);
    /// 0x78435C, the torque sum's tolerance.
    pub const SUM_TOLERANCE: f32 = f32::from_bits(0x3A83_126F);
    /// 0x7FC674: a curve edit's share for each neighbour it visits; the
    /// ninth is the integer 3 that follows the table, read as a float.
    pub const SPREAD: [f32; 9] = [
        0.25,
        0.25,
        -0.25,
        -0.25,
        -0.25,
        -0.25,
        -0.25,
        -0.25,
        f32::from_bits(3),
    ];
}

fn get(record: &[u8], at: usize) -> f32 {
    record
        .get(at..at + 4)
        .map_or(0.0, |b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn put(record: &mut [u8], at: usize, value: f32) {
    if let Some(b) = record.get_mut(at..at + 4) {
        b.copy_from_slice(&value.to_le_bytes());
    }
}

fn get_i32(record: &[u8], at: usize) -> i32 {
    record
        .get(at..at + 4)
        .map_or(0, |b| i32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

fn put_i32(record: &mut [u8], at: usize, value: i32) {
    if let Some(b) = record.get_mut(at..at + 4) {
        b.copy_from_slice(&value.to_le_bytes());
    }
}

fn round(value: f64) -> f32 {
    value as f32
}

/// `min(max(value, low), high)`, as the original holds a value to a window:
/// the top wins if the two ends ever cross, where `clamp` would panic.
fn hold(value: f32, low: f32, high: f32) -> f32 {
    value.max(low).min(high)
}

fn hold64(value: f64, low: f64, high: f64) -> f64 {
    value.max(low).min(high)
}

/// The record lane a setting writes (`0x59B200`); `k` picks the second of a
/// pair, a curve's point.
pub fn lane(setting: usize, k: usize) -> usize {
    match setting {
        0 => 0x284,
        1 => 0x288 + 4 * k,
        2 => 0x290,
        3 => 0x128 + 0x30 * k,
        4 => 0x2A4,
        5 => 0x2A8 + 4 * k,
        6 => 0x2B0,
        7 => 0x188 + 0x30 * k,
        8 => 0x380,
        9 => 0x2C8 + 4 * k,
        10..=15 => 0x2C0 + 4 * setting,
        16 => 0x3B0,
        17 => 0x3BC,
        18 => 0x38C,
        19 => {
            if k == 0 {
                0x1EC
            } else {
                0x1F0
            }
        }
        20 => {
            if k == 0 {
                0x20C
            } else {
                0x210
            }
        }
        21 => 0x374,
        22 => 0x378,
        23 => 0x310 + 4 * k,
        _ => 0x334 + 4 * k,
    }
}

fn is_gear(setting: usize) -> bool {
    (10..=15).contains(&setting)
}

fn is_curve(setting: usize) -> bool {
    setting == ECU_CURVE || setting == TURBO_CURVE
}

/// One `0x34A1A` record: a part makes a setting available, at a rank, with
/// its window's mode and ends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Availability {
    pub part: usize,
    pub rank: u8,
    pub setting: u8,
    pub mode: u8,
    pub a: f32,
    pub b: f32,
    /// The display range's ends, or -99.99 for the lane in its units.
    pub display: [f32; 2],
}

/// The 62 records of `GLOBALB`'s first `0x80034A10` container, `0x34A1A`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Table {
    pub records: Vec<Availability>,
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    let b = bytes.get(at..at + 4)?;
    Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
}

impl Table {
    /// The table out of an uncompressed `GLOBALB.BUN`.
    pub fn parse(globalb: &[u8]) -> Option<Self> {
        let mut at = 0usize;
        while at + 8 <= globalb.len() {
            let id = u32_at(globalb, at)?;
            let size = u32_at(globalb, at + 4)? as usize;
            let end = at.checked_add(8)?.checked_add(size)?;
            if end > globalb.len() {
                return None;
            }
            if id == CAREER_CONTAINER {
                let mut inner = at + 8;
                while inner + 8 <= end {
                    let child = u32_at(globalb, inner)?;
                    let child_size = u32_at(globalb, inner + 4)? as usize;
                    if child == TUNING_CHUNK {
                        let payload = inner + 8;
                        let records = (0..child_size / TUNING_RECORD_BYTES)
                            .filter_map(|index| {
                                let r = payload + index * TUNING_RECORD_BYTES;
                                let bytes = globalb.get(r..r + TUNING_RECORD_BYTES)?;
                                let float = |o: usize| {
                                    f32::from_le_bytes([
                                        bytes[o],
                                        bytes[o + 1],
                                        bytes[o + 2],
                                        bytes[o + 3],
                                    ])
                                };
                                Some(Availability {
                                    part: u32_at(bytes, 0)? as usize,
                                    rank: bytes[4],
                                    setting: bytes[5],
                                    mode: bytes[6],
                                    a: float(8),
                                    b: float(12),
                                    display: [float(16), float(20)],
                                })
                            })
                            .collect();
                        return Some(Table { records });
                    }
                    inner = inner.checked_add(8)?.checked_add(child_size)?;
                }
                return None;
            }
            at = end;
        }
        None
    }

    /// The highest-ranked record for `setting` among the fitted parts
    /// (`0x59AE40`).
    pub fn best(&self, parts: &[bool; PART_COUNT], setting: usize) -> Option<&Availability> {
        let mut best: Option<&Availability> = None;
        for record in &self.records {
            if usize::from(record.setting) == setting
                && parts.get(record.part).copied().unwrap_or(false)
                && best.is_none_or(|b| record.rank > b.rank)
            {
                best = Some(record);
            }
        }
        best
    }
}

/// A profile's 41 bytes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Setup(pub [u8; SETUP_BYTES]);

impl Default for Setup {
    fn default() -> Self {
        Self([100; SETUP_BYTES])
    }
}

impl Setup {
    fn index(setting: usize, point: usize) -> usize {
        match setting {
            ECU_CURVE => 0x17 + point,
            TURBO_CURVE => 0x20 + point,
            _ => setting,
        }
    }

    pub fn byte(&self, setting: usize, point: usize) -> u8 {
        self.0[Self::index(setting, point)]
    }

    /// The slider, -1 to 1 (`0x59AEE0`).
    pub fn slider(&self, setting: usize, point: usize) -> f32 {
        let byte = f64::from(self.byte(setting, point));
        let x = round((byte - 100.0) * f64::from(0.01f32));
        x.clamp(-1.0, 1.0)
    }

    /// Stores a fraction of the window as a byte (`0x59AF80` after
    /// `0x5B3EE0`): `x x 100 + 100.5`, truncated, held to 0..200.
    fn set_fraction(&mut self, setting: usize, point: usize, fraction: f32) {
        let value = (f64::from(fraction) * 100.0 + 100.5) as i64;
        let value = if value < 1 { 0 } else { value.min(200) };
        self.0[Self::index(setting, point)] = value as u8;
    }

    /// A setting back to 100 (`0x59AFE0`); a curve's nine points together.
    pub fn reset(&mut self, setting: usize) {
        if is_curve(setting) {
            for point in 0..CURVE_POINTS {
                self.0[Self::index(setting, point)] = 100;
            }
        } else {
            self.0[setting] = 100;
        }
    }

    pub fn is_neutral(&self) -> bool {
        self.0.iter().all(|&byte| byte == 100)
    }
}

/// `0x5764D0`: a nine-point curve between `low` and its end, linear between
/// points with the ends held; the index truncates.
fn curve_at(points: &[f32; CURVE_POINTS], low: f32, inverse_step: f32, x: f32) -> f64 {
    let f = (f64::from(x) - f64::from(low)) * f64::from(inverse_step);
    let index = f as i64;
    if f < 0.0 || index < 0 {
        return f64::from(points[0]);
    }
    let index = index as usize;
    if index >= CURVE_POINTS - 1 {
        return f64::from(points[CURVE_POINTS - 1]);
    }
    let t = f - index as f64;
    (1.0 - t) * f64::from(points[index]) + t * f64::from(points[index + 1])
}

/// The tuner (the performance object's `+0x374`): a setup applied to the
/// original's form of one car's upgraded record.
pub struct Tuner {
    table: Table,
    parts: [bool; PART_COUNT],
    stock: Vec<u8>,
    /// The upgraded record before any tuning: what a rebuild starts from.
    untuned: Vec<u8>,
    /// The original's form of the upgraded record, tuned in place.
    pub record: Vec<u8>,
    pub setup: Setup,
    current: [f32; SCALAR_COUNT],
    curve_current: [[f32; CURVE_POINTS]; 2],
    /// Metric display units (the options' `0x83AA1A`).
    pub metric: bool,
}

impl Tuner {
    /// `record` is the original's form ([`original_form`]); `stock` the
    /// car's untouched record.
    pub fn new(
        table: &Table,
        parts: [bool; PART_COUNT],
        stock: &[u8],
        record: Vec<u8>,
        setup: Setup,
    ) -> Self {
        Self {
            table: table.clone(),
            parts,
            stock: stock.to_vec(),
            untuned: record.clone(),
            record,
            setup,
            current: [0.0; SCALAR_COUNT],
            curve_current: [[0.0; CURVE_POINTS]; 2],
            metric: true,
        }
    }

    fn u(&self, at: usize) -> f32 {
        get(&self.record, at)
    }

    fn s(&self, at: usize) -> f32 {
        get(&self.stock, at)
    }

    /// The fitted record that makes `setting` available, if any.
    pub fn rec(&self, setting: usize) -> Option<Availability> {
        self.table.best(&self.parts, setting).copied()
    }

    /// The gearbox's forward gears (`+0x2D8`).
    pub fn gears(&self) -> i32 {
        get_i32(&self.record, 0x2D8)
    }

    /// Whether `setting` is offered (`0x59B080`): a part for it fitted and,
    /// for a gear, the box has it.
    pub fn available(&self, setting: usize) -> bool {
        self.rec(setting).is_some() && (!is_gear(setting) || (setting as i32 - 10) < self.gears())
    }

    /// How many settings are offered (`0x59B0E0`).
    pub fn count(&self) -> usize {
        (0..SETTING_COUNT).filter(|&s| self.available(s)).count()
    }

    /// A setting's value as the record holds it now (`0x5A7DA0`).
    pub fn current(&self, setting: usize, k: usize) -> f32 {
        match setting {
            1 | 5 | 19 | 20 => round(
                (f64::from(self.u(lane(setting, 0))) + f64::from(self.u(lane(setting, 1)))) * 0.5,
            ),
            3 | 7 => {
                let at = lane(setting, 0);
                round(-(f64::from(self.u(at)) - f64::from(self.s(at))))
            }
            ECU_CURVE => {
                round(f64::from(self.u(lane(ECU_CURVE, k))) - f64::from(self.u(0x334 + 4 * k)))
            }
            _ => self.u(lane(setting, k)),
        }
    }

    /// The untuned value the rebuild started from.
    fn own(&self, setting: usize, k: usize) -> f32 {
        if is_curve(setting) {
            self.curve_current[setting - ECU_CURVE][k]
        } else {
            self.current[setting]
        }
    }

    /// The window's centre, front and rear paired (`0x5A79F0`): springs,
    /// sway bars and downforce take the larger, lowering the smaller.
    fn paired(&self, setting: usize, k: usize) -> f32 {
        let pair: &[usize] = match setting {
            0 | 4 => &[0, 4],
            2 | 6 => &[2, 6],
            3 | 7 => &[3, 7],
            21 | 22 => &[21, 22],
            _ => &[],
        };
        let values = if pair.is_empty() {
            vec![self.own(setting, k)]
        } else {
            pair.iter().map(|&s| self.own(s, k)).collect()
        };
        if matches!(setting, 3 | 7 | 9) {
            values.into_iter().fold(f32::INFINITY, f32::min)
        } else {
            values.into_iter().fold(f32::NEG_INFINITY, f32::max)
        }
    }

    /// The fitted record's mode moves a range (`0x59B160`).
    fn adjust(&self, setting: usize, low: f32, high: f32) -> (f32, f32) {
        let Some(r) = self.rec(setting) else {
            return (low, high);
        };
        let (lo, hi, a, b) = (
            f64::from(low),
            f64::from(high),
            f64::from(r.a),
            f64::from(r.b),
        );
        match r.mode {
            2 | 3 => {
                let span = hi - lo;
                (round(span * a + lo), round(span * b + hi))
            }
            0 | 1 => (round(lo + a), round(hi + b)),
            4 => (low.min(r.a), high.max(r.b)),
            _ => (low, high),
        }
    }

    /// The driven wheels' radius and the redline in rad/s (`0x59B5C0`).
    fn wheel_and_redline(&self) -> (f64, f64) {
        let redline = f64::from(round(
            f64::from(self.u(0x304)) * f64::from(constant::REDLINE_TO_RAD),
        ));
        let bias = f64::from(self.u(0x2D0));
        let (front, rear) = (f64::from(self.u(0x160)), f64::from(self.u(0x190)));
        let radius = if bias < 0.2 {
            front
        } else if bias <= 0.8 {
            rear * bias + (1.0 - bias) * front
        } else {
            rear
        };
        (radius, redline)
    }

    /// The ratio that puts the redline at `speed` m/s (`0x59B5C0(v, 0)`).
    pub fn ratio_at(&self, speed: f32) -> f32 {
        self.ratio_at_speed(f64::from(speed))
    }

    fn ratio_at_speed(&self, speed: f64) -> f32 {
        if speed == 0.0 {
            return 0.0;
        }
        let (radius, redline) = self.wheel_and_redline();
        round((radius / speed) * (redline / f64::from(self.u(0x2C8))))
    }

    /// The speed at the redline in `ratio`, m/s (`0x59B5C0(ratio, 1)`).
    pub fn speed_at(&self, ratio: f32) -> f32 {
        if ratio == 0.0 {
            return 0.0;
        }
        let (radius, redline) = self.wheel_and_redline();
        round((redline / (f64::from(self.u(0x2C8)) * f64::from(ratio))) * radius)
    }

    /// A setting's absolute range on the stock record, the mode applied
    /// (`0x5ACA50`, `0x59B160`); a pair's mean, or its lane `k`.
    fn absolute(&self, setting: usize, k: usize, mean: bool) -> (f32, f32) {
        let r = |at: usize| self.s(at);
        let minmax = |values: &[f32]| {
            let low = values.iter().copied().fold(f32::INFINITY, f32::min);
            let high = values.iter().copied().fold(f32::NEG_INFINITY, f32::max);
            (low, high)
        };
        let pair = |own: usize,
                    lanes: [(usize, usize); 2],
                    other: usize,
                    other_lanes: [(usize, usize); 2]| {
            // Per lane: its stock value to its upgraded value, each moved by
            // its own setting's mode; the mean of the two or lane `k`.
            let mut low = [0.0f32; 4];
            let mut high = [0.0f32; 4];
            for j in 0..2 {
                let (l, h) = self.adjust(own, r(lanes[j].0), r(lanes[j].1));
                low[j] = l;
                high[j] = h;
                let (l, h) = self.adjust(other, r(other_lanes[j].0), r(other_lanes[j].1));
                low[j + 2] = l;
                high[j + 2] = h;
            }
            (low, high)
        };
        match setting {
            0 | 4 => {
                let (lo, hi) = minmax(&[r(0x284), r(0x2A4), r(0x6D4), r(0x6F4)]);
                self.adjust(setting, lo, hi)
            }
            2 | 6 => {
                let (lo, hi) = minmax(&[r(0x290), r(0x2B0), r(0x6E0), r(0x700)]);
                self.adjust(setting, lo, hi)
            }
            3 | 7 => {
                let (lo, hi) = minmax(&[-r(0x714), -r(0x718), 0.0]);
                self.adjust(setting, lo, hi)
            }
            8 => {
                let (lo, hi) = minmax(&[r(0x380), r(0x6CC)]);
                self.adjust(setting, lo, hi)
            }
            9 => {
                let (lo, hi) = minmax(&[r(0x2C8), r(0x4E8)]);
                self.adjust(setting, lo, hi)
            }
            10..=15 => (
                self.ratio_at(constant::GEAR_TOP_SPEED),
                self.ratio_at(constant::GEAR_LOW_SPEED),
            ),
            16 => (1.0, constant::NOS_MAX),
            17 => self.adjust(17, round(0.1), round(0.9)),
            18 => self.adjust(18, 0.0, 1.0),
            1 | 5 => {
                let (low, high) = pair(
                    1,
                    [(0x288, 0x6D8), (0x28C, 0x6DC)],
                    5,
                    [(0x2A8, 0x6F8), (0x2AC, 0x6FC)],
                );
                let base = if setting == 1 { 0 } else { 2 };
                if mean {
                    (
                        round((f64::from(low[base + 1]) + f64::from(low[base])) * 0.5),
                        round((f64::from(high[base + 1]) + f64::from(high[base])) * 0.5),
                    )
                } else {
                    (low[base + k], high[base + k])
                }
            }
            19 | 20 => {
                let (low, high) = pair(
                    19,
                    [(0x1EC, 0x65C), (0x1F0, 0x660)],
                    20,
                    [(0x20C, 0x67C), (0x210, 0x680)],
                );
                let base = if setting == 19 { 0 } else { 2 };
                if mean {
                    (
                        round((f64::from(low[base + 1]) + f64::from(low[base])) * 0.5),
                        round((f64::from(high[base + 1]) + f64::from(high[base])) * 0.5),
                    )
                } else {
                    (low[base + k], high[base + k])
                }
            }
            21 | 22 => {
                let (lo, hi) = minmax(&[
                    r(0x374),
                    round(f64::from(r(0x6B0)) + f64::from(r(0x6A0)) + f64::from(r(0x374))),
                    r(0x378),
                    round(f64::from(r(0x6B4)) + f64::from(r(0x6A4)) + f64::from(r(0x378))),
                ]);
                self.adjust(setting, lo, hi)
            }
            _ => {
                let mut values = Vec::with_capacity(18);
                for i in 0..CURVE_POINTS {
                    if setting == ECU_CURVE {
                        let a = r(0x310 + 4 * i);
                        values.push(a);
                        values.push(round(
                            f64::from(r(0x5F0 + 4 * i))
                                + f64::from(r(0x530 + 4 * i))
                                + f64::from(a),
                        ));
                    } else {
                        values.push(r(0x334 + 4 * i));
                        values.push(r(0x620 + 4 * i));
                    }
                }
                let (lo, hi) = minmax(&values);
                let (lo, hi) = self.adjust(setting, lo, hi);
                (lo.max(0.0), hi.max(0.0))
            }
        }
    }

    /// A curve's peak power over idle to limiter in 50 rpm steps, kW
    /// (`0x5AC980`).
    fn peak_power(&self, points: &[f32; CURVE_POINTS]) -> f32 {
        let (idle, limiter) = (self.u(0x300), self.u(0x308));
        let inverse_step = round(8.0 / (f64::from(limiter) - f64::from(idle)));
        let mut best = 0.0f32;
        let mut rpm = idle;
        while rpm < limiter {
            let torque = curve_at(points, idle, inverse_step, rpm);
            let power =
                f64::from(torque) * 1000.0 * f64::from(rpm) * f64::from(constant::KW_PER_NM_RPM);
            if f64::from(best) < power {
                best = round(power);
            }
            rpm = round(f64::from(rpm) + f64::from(constant::POWER_STEP_RPM));
        }
        best
    }

    /// A curve point's top held under the curve's own peak power
    /// (`0x5ACE80`).
    fn power_cap(&self, setting: usize, low: f32, high: f32, k: usize) -> (f32, f32) {
        let points = self.curve_current[setting - ECU_CURVE];
        let most = points.iter().copied().fold(0.0f32, f32::max);
        let mut high = high.min(most);
        let (idle, limiter) = (f64::from(self.u(0x300)), f64::from(self.u(0x308)));
        let peak = f64::from(self.peak_power(&points));
        let rpm = f64::from(round(
            (limiter - idle) * k as f64 * f64::from(constant::EIGHTH) + idle,
        ));
        let power = f64::from(high) * 1000.0 * rpm * f64::from(constant::KW_PER_NM_RPM);
        if peak < power {
            high =
                round((peak - power) / (rpm * f64::from(constant::RPM_TO_RAD)) + f64::from(high))
                    .max(0.0);
        }
        (low.max(0.0), high.max(0.0))
    }

    /// The slider's window in lane units before `0x5B2980` parts two equal
    /// ends: the absolute range, a curve point's held under its power, then
    /// the fitted record's mode about the paired centre.
    fn raw_window(&self, setting: usize, k: usize) -> Option<(f32, f32)> {
        let r = self.rec(setting)?;
        let (mut low, mut high) = self.absolute(setting, k, true);
        let centre = f64::from(self.paired(setting, k));
        if is_curve(setting) {
            (low, high) = self.power_cap(setting, low, high, k);
        }
        let span = f64::from(high) - f64::from(low);
        let (a, b) = (f64::from(r.a), f64::from(r.b));
        // Lowering and the final drive open downward (`0x59B6C0`).
        let low_side = matches!(setting, 3 | 7 | 9);
        Some(match r.mode {
            2 if low_side => (round(centre - span * b).max(low), high),
            2 => (low, round(span * b + centre).min(high)),
            3 => (
                round(span * a + centre).max(low),
                round(span * b + centre).min(high),
            ),
            0 if low_side => (low.max(round(centre - b)), high),
            0 => (low, high.min(round(centre + b))),
            1 => (low.max(round(centre + a)), high.min(round(centre + b))),
            4 => (r.a, r.b),
            _ => (low, high),
        })
    }

    /// The slider's window in lane units (`0x5B2980`); `None` when the
    /// setting is not available.
    pub fn window(&self, setting: usize, k: usize) -> Option<(f32, f32)> {
        let (low, mut high) = self.raw_window(setting, k)?;
        if low == high {
            high = round(f64::from(high) + f64::from(0.01f32));
        }
        Some((low, high))
    }

    /// The window in display units, low end first (`0x5B2980` with its
    /// display flag).
    pub fn display_window(&self, setting: usize, k: usize) -> Option<(f32, f32)> {
        let (low, high) = self.raw_window(setting, k)?;
        let (mut first, mut second) = (
            self.to_display(setting, low),
            self.to_display(setting, high),
        );
        if second < first {
            std::mem::swap(&mut first, &mut second);
        }
        if first == second {
            second = round(f64::from(second) + f64::from(0.01f32));
        }
        Some((first, second))
    }

    /// What one lane unit shows as (`0x5B09A0`): lowering in cm or inches,
    /// a gear as the speed at its redline in km/h or mph, a curve in N m or
    /// ft-lb.
    fn unit_scale(&self, setting: usize) -> f32 {
        match setting {
            3 | 7 => {
                if self.metric {
                    100.0
                } else {
                    constant::M_TO_IN
                }
            }
            10..=15 => {
                if self.metric {
                    constant::MS_TO_KMH
                } else {
                    constant::MS_TO_MPH
                }
            }
            ECU_CURVE | TURBO_CURVE => {
                if self.metric {
                    1000.0
                } else {
                    round(1000.0 * f64::from(constant::NM_TO_FTLB))
                }
            }
            _ => 1.0,
        }
    }

    /// The absolute range in display units (`0x5B09A0(s, 0, 1)`), the bar's
    /// ends.
    pub fn display_range(&self, setting: usize) -> (f32, f32) {
        let (low, high) = self.absolute(setting, 0, true);
        let Some(r) = self.rec(setting) else {
            return (low, high);
        };
        let mut ends = [0.0f32; 2];
        for (end, (value, own)) in ends
            .iter_mut()
            .zip([(low, r.display[0]), (high, r.display[1])])
        {
            *end = if (own - NO_DISPLAY_END).abs() > 1.0e-3 {
                own
            } else {
                let x = if is_gear(setting) {
                    self.speed_at(value)
                } else {
                    value
                };
                round(f64::from(x) * f64::from(self.unit_scale(setting)))
            };
        }
        let (mut first, mut second) = (ends[0].min(ends[1]), ends[0].max(ends[1]));
        if first == second {
            second = round(f64::from(second) + f64::from(0.01f32));
        }
        first = first.min(second);
        (first, second)
    }

    /// A lane value in display units (`0x5B2800(s, x, 1)`).
    pub fn to_display(&self, setting: usize, x: f32) -> f32 {
        let (low, mut high) = self.absolute(setting, 0, true);
        if self.rec(setting).is_some() && low == high {
            high = round(f64::from(high) + f64::from(0.01f32));
        }
        let (display_low, display_high) = self.display_range(setting);
        let (dl, dh) = (f64::from(display_low), f64::from(display_high));
        if is_gear(setting) {
            let v = f64::from(self.speed_at(x));
            let (mut a, mut b) = (
                f64::from(self.speed_at(low)),
                f64::from(self.speed_at(high)),
            );
            if b < a {
                std::mem::swap(&mut a, &mut b);
            }
            return round((dh - dl) * ((hold64(v, a, b) - a) / (b - a)) + dl);
        }
        let (lo, hi) = (f64::from(low), f64::from(high));
        round((dh - dl) * ((hold64(f64::from(x), lo, hi) - lo) / (hi - lo)) + dl)
    }

    /// A display value as a lane value (`0x5B2800(s, x, 0)`).
    pub fn to_internal(&self, setting: usize, x: f32) -> f32 {
        let (low, mut high) = self.absolute(setting, 0, true);
        if self.rec(setting).is_some() && low == high {
            high = round(f64::from(high) + f64::from(0.01f32));
        }
        if is_gear(setting) {
            let scale = if self.metric {
                constant::KMH_TO_MS
            } else {
                constant::MPH_TO_MS
            };
            return self.ratio_at_speed(f64::from(x) * f64::from(scale));
        }
        let (display_low, display_high) = self.display_range(setting);
        let (dl, dh) = (f64::from(display_low), f64::from(display_high));
        let (lo, hi) = (f64::from(low), f64::from(high));
        round((hi - lo) * ((hold64(f64::from(x), dl, dh) - dl) / (dh - dl)) + lo)
    }

    /// Holds `value` to the window and stores its byte back (`0x5B3EE0`).
    fn clamp_rebyte(&mut self, value: f32, setting: usize, k: usize) -> f32 {
        let centre = self.own(setting, k);
        let Some((low, high)) = self.window(setting, k) else {
            return value;
        };
        let held = hold(value, low, high);
        let fraction =
            round((f64::from(held) - f64::from(centre)) / (f64::from(high) - f64::from(low)));
        self.setup.set_fraction(setting, k, fraction);
        held
    }

    /// Writes a setting's lane (`0x5B3FA0`).
    fn write_lane(&mut self, value: f32, setting: usize, k: usize) {
        match setting {
            1 | 5 | 19 | 20 => {
                let (mean_low, mean_high) = self.absolute(setting, 0, true);
                let span = f64::from(mean_high) - f64::from(mean_low);
                let x = hold(value, mean_low, mean_high);
                for j in 0..2 {
                    let (low, high) = self.absolute(setting, j, false);
                    let at = lane(setting, j);
                    let lane_value = round(
                        (f64::from(x) - f64::from(mean_low)) / span
                            * (f64::from(high) - f64::from(low))
                            + f64::from(low),
                    );
                    put(&mut self.record, at, lane_value);
                }
            }
            3 | 7 => {
                for j in 0..2 {
                    let at = lane(setting, j);
                    let v = round(f64::from(self.s(at)) - f64::from(value));
                    put(&mut self.record, at, v);
                }
            }
            9 => {
                put(&mut self.record, 0x2C8, value);
                put(&mut self.record, 0x2CC, value);
            }
            10..=15 => self.gear_write(value, setting),
            16 | 17 => self.nitrous_write(value, setting),
            ECU_CURVE | TURBO_CURVE => self.curve_write(value, setting, k, true),
            _ => put(&mut self.record, lane(setting, k), value),
        }
    }

    /// A value written as the UI or the rebuild writes it (`0x5B4670`): held
    /// and bytes stored, the lane written, and the settings it moves with it
    /// held and re-byted. `display` takes `value` in display units.
    pub fn apply(&mut self, value: f32, setting: usize, k: usize, display: bool) -> f32 {
        let value = if display {
            self.to_internal(setting, value)
        } else {
            value
        };
        let held = self.clamp_rebyte(value, setting, k);
        self.write_lane(held, setting, k);
        if is_curve(setting) {
            for point in 0..CURVE_POINTS {
                let now = self.current(setting, point);
                self.clamp_rebyte(now, setting, point);
            }
        } else if is_gear(setting) {
            for gear in 10..=15 {
                if self.available(gear) {
                    let now = self.current(gear, 0);
                    self.clamp_rebyte(now, gear, 0);
                }
            }
        } else if setting == 16 || setting == 17 {
            let other = if setting == 16 { 17 } else { 16 };
            let now = self.current(other, 0);
            self.clamp_rebyte(now, other, 0);
        }
        held
    }

    /// A gear written with its neighbours pushed 0.05 away (`0x5B3060`),
    /// the gears past the box's count zeroed.
    fn gear_write(&mut self, value: f32, setting: usize) {
        let mut ratios = [0.0f32; 16];
        for gear in 10..=15 {
            ratios[gear] = self.u(lane(gear, 0));
        }
        self.gear_push(value, setting, &mut ratios);
        let count = self.gears();
        for gear in 10..=15 {
            if gear as i32 - 10 >= count {
                ratios[gear] = 0.0;
            }
        }
        for gear in 10..=15 {
            put(&mut self.record, lane(gear, 0), ratios[gear]);
        }
    }

    /// `0x5B2ED0`: returns how far the push overran the windows.
    fn gear_push(&self, value: f32, setting: usize, ratios: &mut [f32; 16]) -> f32 {
        let (low, high) = self
            .window(setting, 0)
            .unwrap_or((ratios[setting], ratios[setting]));
        let held = hold(value, low, high);
        let difference = f64::from(value) - f64::from(ratios[setting]);
        if difference == 0.0 {
            return 0.0;
        }
        let direction: i32 = if difference > 0.0 && setting > 10 {
            -1
        } else if difference < 0.0 && setting < 15 {
            1
        } else {
            0
        };
        let mut overrun = round(f64::from(value) - f64::from(held));
        if direction != 0 {
            let next = (setting as i32 + direction) as usize;
            let old = ratios[next];
            let gap = f64::from(constant::GEAR_GAP);
            let mut new = old;
            if direction == 1 && old > round(f64::from(held) - gap) {
                new = round(f64::from(held) - gap);
            } else if direction == -1 && old < round(f64::from(held) + gap) {
                new = round(f64::from(held) + gap);
            }
            if new != old {
                overrun = round(f64::from(overrun) + f64::from(self.gear_push(new, next, ratios)));
            }
        }
        ratios[setting] = round(f64::from(value) - f64::from(overrun));
        overrun
    }

    /// The nitrous pair (`0x5B3100`): the other moves by the same fraction of
    /// its window the other way.
    fn nitrous_write(&mut self, value: f32, setting: usize) {
        let other = if setting == 16 { 17 } else { 16 };
        let (Some((low, high)), Some((other_low, other_high))) =
            (self.window(setting, 0), self.window(other, 0))
        else {
            return;
        };
        let t = (f64::from(value) - f64::from(self.current[setting]))
            / (f64::from(high) - f64::from(low));
        put(&mut self.record, lane(setting, 0), value);
        let v = round(
            f64::from(self.current[other]) - (f64::from(other_high) - f64::from(other_low)) * t,
        );
        put(&mut self.record, lane(other, 0), v);
    }

    /// A curve point written (`0x5B2C00`); a UI edit spreads what it moves
    /// over the neighbours so the curve's sum holds.
    fn curve_write(&mut self, value: f32, setting: usize, k: usize, spread: bool) {
        let mut points = [0.0f32; CURVE_POINTS];
        for (i, point) in points.iter_mut().enumerate() {
            *point = self.current(setting, i);
        }
        let difference = round(f64::from(value) - f64::from(points[k]));
        let Some((low, high)) = self.window(setting, k) else {
            return;
        };
        points[k] = hold(value, low, high);
        if difference == 0.0 {
            return;
        }
        if difference.abs() > constant::EPSILON && spread {
            let mut remaining = difference;
            let mut offset: i32 = 0;
            let mut visited = 0usize;
            while visited < 20 {
                let delta = if visited < 9 {
                    let share = round(f64::from(difference) * f64::from(constant::SPREAD[visited]));
                    if remaining > 0.0 {
                        share.min(remaining)
                    } else {
                        share.max(remaining)
                    }
                } else {
                    -remaining
                };
                offset = -offset;
                if offset >= 0 {
                    offset += 1;
                    if offset >= 9 {
                        offset = 1;
                    }
                }
                let n = k as i32 + offset;
                if (0..CURVE_POINTS as i32).contains(&n) {
                    let n = n as usize;
                    let (n_low, n_high) = self.window(setting, n).unwrap_or((low, high));
                    let new = hold(
                        round(f64::from(delta) + f64::from(points[n])),
                        n_low,
                        n_high,
                    );
                    remaining =
                        round(f64::from(remaining) + (f64::from(new) - f64::from(points[n])));
                    points[n] = new;
                    visited += 1;
                }
                if remaining.abs() <= constant::EPSILON {
                    break;
                }
            }
        }
        for (i, &point) in points.iter().enumerate() {
            if setting == ECU_CURVE {
                let v = round(f64::from(point) + f64::from(self.u(0x334 + 4 * i)));
                put(&mut self.record, 0x310 + 4 * i, v);
            } else {
                let ecu =
                    round(f64::from(self.u(0x310 + 4 * i)) - f64::from(self.u(0x334 + 4 * i)));
                put(
                    &mut self.record,
                    0x310 + 4 * i,
                    round(f64::from(ecu) + f64::from(point)),
                );
                put(&mut self.record, 0x334 + 4 * i, point);
            }
        }
    }

    /// The rebuild (`0x5B4780`): every available setting from its byte, in
    /// order, the gears again, then the curves, and the torque curve's sum
    /// kept. Nothing when no setting is available.
    pub fn build(&mut self) {
        if self.count() == 0 {
            return;
        }
        self.current = [0.0; SCALAR_COUNT];
        self.curve_current = [[0.0; CURVE_POINTS]; 2];
        for s in 0..SCALAR_COUNT {
            if self.available(s) {
                self.current[s] = self.current(s, 0);
            }
        }
        for s in 0..SCALAR_COUNT {
            if !self.available(s) {
                continue;
            }
            let Some((low, high)) = self.window(s, 0) else {
                continue;
            };
            let v = round(
                (f64::from(high) - f64::from(low)) * f64::from(self.setup.slider(s, 0))
                    + f64::from(self.current[s]),
            );
            if is_gear(s) {
                self.write_lane(v, s, 0);
            } else {
                self.apply(v, s, 0, false);
            }
        }
        for s in 10..=15 {
            if !self.available(s) {
                continue;
            }
            let Some((low, high)) = self.window(s, 0) else {
                continue;
            };
            let v = round(
                (f64::from(high) - f64::from(low)) * f64::from(self.setup.slider(s, 0))
                    + f64::from(self.current[s]),
            );
            self.apply(v, s, 0, false);
        }
        let sum = |record: &[u8]| {
            round(
                (0..CURVE_POINTS)
                    .map(|i| f64::from(get(record, 0x310 + 4 * i)))
                    .sum(),
            )
        };
        let before = sum(&self.record);
        for s in [ECU_CURVE, TURBO_CURVE] {
            if !self.available(s) {
                continue;
            }
            for i in 0..CURVE_POINTS {
                self.curve_current[s - ECU_CURVE][i] = self.current(s, i);
            }
            for i in 0..CURVE_POINTS {
                let Some((low, high)) = self.window(s, i) else {
                    continue;
                };
                let v = round(
                    (f64::from(high) - f64::from(low)) * f64::from(self.setup.slider(s, i))
                        + f64::from(self.curve_current[s - ECU_CURVE][i]),
                );
                self.curve_write(v, s, i, false);
            }
        }
        let after = sum(&self.record);
        if (f64::from(before) - f64::from(after)).abs() > f64::from(constant::SUM_TOLERANCE) {
            let d = round((f64::from(before) - f64::from(after)) * f64::from(constant::NINTH));
            for i in 0..CURVE_POINTS {
                let at = 0x310 + 4 * i;
                let v = round(f64::from(get(&self.record, at)) + f64::from(d));
                put(&mut self.record, at, v);
            }
        }
    }

    /// The setting's value as the record now holds it, in the display's
    /// units.
    pub fn display_value(&self, setting: usize, k: usize) -> f32 {
        self.to_display(setting, self.current(setting, k))
    }

    /// The value the setting's byte stands for (`0x5B3E40`): the rebuild's
    /// untuned value plus the window times the slider, in lane units or,
    /// with `display`, the screen's.
    pub fn byte_value(&self, setting: usize, k: usize, display: bool) -> f32 {
        let Some((low, high)) = self.window(setting, k) else {
            return 0.0;
        };
        let value = round(
            (f64::from(high) - f64::from(low)) * f64::from(self.setup.slider(setting, k))
                + f64::from(self.own(setting, k)),
        );
        if display {
            self.to_display(setting, value)
        } else {
            value
        }
    }

    /// One press of LEFT or RIGHT on a slider, in display units: a thirtieth
    /// of the display window (`0x522560`, `0x786460`).
    pub fn step(&self, setting: usize) -> f32 {
        self.display_window(setting, 0).map_or(0.0, |(low, high)| {
            round((f64::from(high) - f64::from(low)) * f64::from(f32::from_bits(0x3D08_8889)))
        })
    }

    /// The whole rebuild again from the untuned record (`0x5F6C20(1)`), as
    /// leaving the tuning pages or resetting a gear does.
    pub fn rebuild(&mut self) {
        self.record = self.untuned.clone();
        self.build();
    }

    /// Where a curve's point sits (`0x5ACE80`, `0x5764D0`): idle to limiter
    /// in eighths, rpm.
    pub fn curve_rpm(&self, point: usize) -> f32 {
        let (idle, limiter) = (f64::from(self.u(0x300)), f64::from(self.u(0x308)));
        round((limiter - idle) * point as f64 * f64::from(constant::EIGHTH) + idle)
    }

    /// A setting back to rest (`0x59B150`); the nitrous torque takes the
    /// duration with it, the pair being one control.
    pub fn reset(&mut self, setting: usize) {
        self.setup.reset(setting);
        if setting == 17 {
            self.setup.reset(16);
        }
        if setting == 16 {
            self.setup.reset(17);
        }
    }

    /// A car's tuner out of `GLOBALB`, built with `setup`: its stock record,
    /// upgraded by `fitted` in the original's form.
    pub fn for_car(globalb: &[u8], car: &str, fitted: &Fitted, setup: Setup) -> Option<Self> {
        let table = Table::parse(globalb)?;
        let at = crate::car_suspension::find_record(globalb, car)?;
        let stock = globalb.get(at..at + RECORD_BYTES)?;
        let mut runtime = stock.to_vec();
        crate::car_upgrades::upgrade_record(&mut runtime, fitted);
        let record = original_form(&runtime, fitted.gearbox_tier());
        let mut tuner = Tuner::new(&table, fitted.parts, stock, record, setup);
        tuner.build();
        Some(tuner)
    }
}

/// The gearbox block the runtime's readers take for a tier: the stock block
/// at `+0x2C0`, an upgrade's at `+0x420 + 0x40 x tier`.
fn gearbox_block(tier: usize) -> usize {
    if (1..=3).contains(&tier) {
        0x420 + 0x40 * tier
    } else {
        0x2C0
    }
}

/// The original's form of an upgraded record out of the runtime's: the
/// tier's gearbox copied into `+0x2C0` with its forward gears counted
/// (`0x5A6BD0`), and the turbo curve added into the torque curve
/// (`0x5A6E30`).
pub fn original_form(runtime: &[u8], gearbox_tier: usize) -> Vec<u8> {
    let mut record = runtime.to_vec();
    if (1..=3).contains(&gearbox_tier) {
        let block = gearbox_block(gearbox_tier);
        for (to, from) in [
            (0x2C8, 8),
            (0x2CC, 0xC),
            (0x2D0, 0x10),
            (0x2C0, 0),
            (0x2C4, 4),
        ] {
            let v = get(runtime, block + from);
            put(&mut record, to, v);
        }
        for k in 0..8 {
            let v = get(runtime, block + 0x20 + 4 * k);
            put(&mut record, 0x2E0 + 4 * k, v);
        }
        let mut count = 0;
        for k in 2..8 {
            if get(runtime, block + 0x20 + 4 * k) == 0.0 {
                break;
            }
            count += 1;
        }
        put_i32(&mut record, 0x2D8, count);
    }
    for k in 0..CURVE_POINTS {
        let v = get(&record, 0x334 + 4 * k) + get(&record, 0x310 + 4 * k);
        put(&mut record, 0x310 + 4 * k, v);
    }
    record
}

/// Tunes the runtime's form of an upgraded record in place with `setup`,
/// as the original's rebuild does whenever a setting is available: through
/// [`original_form`], then each tuned lane written back where the runtime's
/// readers take it (the gearbox into its tier's block, the torque curve less
/// the turbo's). Returns how many settings were available.
pub fn tune_record(
    runtime: &mut [u8],
    stock: &[u8],
    fitted: &Fitted,
    table: &Table,
    setup: Setup,
) -> usize {
    if runtime.len() < RECORD_BYTES || stock.len() < RECORD_BYTES {
        return 0;
    }
    let tier = fitted.gearbox_tier();
    let mut tuner = Tuner::new(
        table,
        fitted.parts,
        stock,
        original_form(runtime, tier),
        setup,
    );
    let count = tuner.count();
    if count == 0 {
        return 0;
    }
    tuner.build();
    let tuned = &tuner.record;
    for at in [
        0x284, 0x288, 0x28C, 0x290, 0x2A4, 0x2A8, 0x2AC, 0x2B0, 0x128, 0x158, 0x188, 0x1B8, 0x380,
        0x3B0, 0x3BC, 0x38C, 0x1EC, 0x1F0, 0x20C, 0x210, 0x374, 0x378,
    ] {
        put(runtime, at, get(tuned, at));
    }
    let block = gearbox_block(tier);
    put(runtime, block + 8, get(tuned, 0x2C8));
    put(runtime, block + 0xC, get(tuned, 0x2CC));
    for slot in 2..8 {
        put(
            runtime,
            block + 0x20 + 4 * slot,
            get(tuned, 0x2E0 + 4 * slot),
        );
    }
    if tuner.available(ECU_CURVE) || tuner.available(TURBO_CURVE) {
        for k in 0..CURVE_POINTS {
            let turbo = get(tuned, 0x334 + 4 * k);
            put(runtime, 0x310 + 4 * k, get(tuned, 0x310 + 4 * k) - turbo);
            put(runtime, 0x334 + 4 * k, turbo);
        }
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_upgrades::{Levels, Shop};

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    fn stock_record(globalb: &[u8], car: &str) -> Vec<u8> {
        let at = crate::car_suspension::find_record(globalb, car).expect("record");
        globalb[at..at + RECORD_BYTES].to_vec()
    }

    /// `tuner.py`'s presets: every category at `levels`, the body kit's
    /// four slots at `aero`.
    fn fitted(shop: &Shop, levels: [u8; 9], aero: [u8; 4]) -> Fitted {
        let mut parts = shop.fit(&Levels(levels)).parts;
        shop.fit_aero(&mut parts, aero, false);
        shop.fit_parts(parts)
    }

    fn tuner(table: &Table, stock: &[u8], fitted: &Fitted, setup: Setup) -> Tuner {
        let mut runtime = stock.to_vec();
        crate::car_upgrades::upgrade_record(&mut runtime, fitted);
        let record = original_form(&runtime, fitted.gearbox_tier());
        let mut tuner = Tuner::new(table, fitted.parts, stock, record, setup);
        tuner.build();
        tuner
    }

    fn near(value: f32, want: f32, tolerance: f32) -> bool {
        (value - want).abs() <= tolerance
    }

    /// The table is 62 records, and a stock car has no setting.
    #[test]
    fn the_table_and_a_stock_car() {
        let Some(globalb) = globalb() else {
            return;
        };
        let table = Table::parse(&globalb).expect("0x34A1A");
        assert_eq!(table.records.len(), 62);
        let shop = Shop::parse(&globalb).unwrap();
        let stock = stock_record(&globalb, "240SX");
        let t = tuner(
            &table,
            &stock,
            &fitted(&shop, [0; 9], [0; 4]),
            Setup::default(),
        );
        assert_eq!(t.count(), 0);
    }

    /// `vectors_tuning.txt`'s 240SX with everything at Extreme: the parts
    /// the report lists, 25 settings, six gears, and each window.
    #[test]
    fn an_extreme_240sx_offers_every_setting_in_its_windows() {
        let Some(globalb) = globalb() else {
            return;
        };
        let table = Table::parse(&globalb).unwrap();
        let shop = Shop::parse(&globalb).unwrap();
        let stock = stock_record(&globalb, "240SX");
        let fitted = fitted(&shop, [3; 9], [3; 4]);
        let fitted_ids: Vec<usize> = (0..PART_COUNT).filter(|&p| fitted.parts[p]).collect();
        let want: Vec<usize> = [
            0, 1, 2, 3, 4, 5, 6, 7, 10, 11, 14, 16, 19, 20, 21, 22, 23, 24, 25, 28, 30, 35, 36, 37,
            39, 42, 43, 44, 45, 47, 48, 49, 50, 51, 52, 55, 58, 61, 64, 67,
        ]
        .to_vec();
        assert_eq!(fitted_ids, want);
        let t = tuner(&table, &stock, &fitted, Setup::default());
        assert_eq!(t.count(), 25);
        assert_eq!(t.gears(), 6);
        let window = |s: usize, k: usize| t.window(s, k).unwrap();
        let close = |got: (f32, f32), want: (f32, f32)| {
            near(got.0, want.0, 2e-5) && near(got.1, want.1, 2e-5)
        };
        assert!(close(window(0, 0), (12.0, 84.0)), "{:?}", window(0, 0));
        assert!(close(window(1, 0), (4.88, 7.205)), "{:?}", window(1, 0));
        assert!(
            close(window(3, 0), (-0.04125, 0.00375)),
            "{:?}",
            window(3, 0)
        );
        assert!(close(window(8, 0), (1.0, 1.2)), "{:?}", window(8, 0));
        assert!(close(window(9, 0), (3.7, 4.483)), "{:?}", window(9, 0));
        assert!(close(window(10, 0), (2.521, 4.321)), "{:?}", window(10, 0));
        assert!(close(window(15, 0), (0.77, 0.87)), "{:?}", window(15, 0));
        assert!(close(window(16, 0), (1.0, 11.0)), "{:?}", window(16, 0));
        assert!(close(window(18, 0), (0.25, 0.75)), "{:?}", window(18, 0));
        assert!(close(window(19, 0), (1.55, 1.765)), "{:?}", window(19, 0));
        assert!(
            close(window(21, 0), (0.1369, 0.2044)),
            "{:?}",
            window(21, 0)
        );
        assert!(
            close(window(ECU_CURVE, 0), (0.13, 0.26)),
            "{:?}",
            window(ECU_CURVE, 0)
        );
        assert!(
            close(window(ECU_CURVE, 5), (0.244, 0.324)),
            "{:?}",
            window(ECU_CURVE, 5)
        );
        let display = t.display_window(10, 0).unwrap();
        assert!(
            near(display.0, 59.6126, 2e-3) && near(display.1, 102.1762, 2e-3),
            "{display:?}"
        );
        let display = t.display_window(3, 0).unwrap();
        assert!(
            near(display.0, -4.125, 1e-3) && near(display.1, 0.375, 1e-3),
            "{display:?}"
        );
        // At rest the lanes are the upgrades'.
        assert!(near(get(&t.record, 0x284), 75.0, 1e-5));
        assert!(near(get(&t.record, 0x2E8), 3.321, 1e-5));
    }

    /// The UI's edits to a window's ends, as `vectors_tuning.txt` has them:
    /// the lanes and the bytes they leave.
    #[test]
    fn edits_move_their_lanes_and_neighbours_as_the_original() {
        let Some(globalb) = globalb() else {
            return;
        };
        let table = Table::parse(&globalb).unwrap();
        let shop = Shop::parse(&globalb).unwrap();
        let stock = stock_record(&globalb, "240SX");
        let fitted = fitted(&shop, [3; 9], [3; 4]);
        let edit = |s: usize, k: usize, high: bool| {
            let mut t = tuner(&table, &stock, &fitted, Setup::default());
            let (low, high_end) = t.display_window(s, k).unwrap();
            t.apply(if high { high_end } else { low }, s, k, true);
            t
        };
        // Front springs to the bottom: 12, byte 13.
        let t = edit(0, 0, false);
        assert!(near(get(&t.record, 0x284), 12.0, 1e-4));
        assert_eq!(t.setup.byte(0, 0), 13);
        // Second gear to its high end (the lowest ratio) pushes third down.
        let t = edit(11, 0, true);
        assert!(
            near(get(&t.record, 0x2EC), 1.302, 1e-4),
            "{}",
            get(&t.record, 0x2EC)
        );
        assert!(
            near(get(&t.record, 0x2F0), 1.252, 1e-4),
            "{}",
            get(&t.record, 0x2F0)
        );
        assert_eq!((t.setup.byte(11, 0), t.setup.byte(12, 0)), (57, 94));
        // The bottle to its shortest: the torque to its most, bytes 50/150.
        let t = edit(16, 0, false);
        assert!(near(get(&t.record, 0x3B0), 1.0, 1e-5));
        assert!(near(get(&t.record, 0x3BC), 0.9, 1e-5));
        assert_eq!((t.setup.byte(16, 0), t.setup.byte(17, 0)), (50, 150));
        // The ECU's first point to its bottom spreads the change, sum kept.
        let rest = tuner(&table, &stock, &fitted, Setup::default());
        let t = edit(ECU_CURVE, 0, false);
        let sum = |record: &[u8]| (0..9).map(|i| get(record, 0x310 + 4 * i)).sum::<f32>();
        assert!(near(sum(&t.record), sum(&rest.record), 1e-4));
        assert!(near(get(&t.record, 0x310), 0.13, 1e-5));
        assert!(
            near(get(&t.record, 0x318), 0.30949, 1e-4),
            "{}",
            get(&t.record, 0x318)
        );
        let bytes: Vec<u8> = (0..9).map(|i| t.setup.byte(ECU_CURVE, i)).collect();
        assert_eq!(bytes, [38, 85, 130, 115, 119, 100, 100, 111, 111]);
    }

    /// A PC save: the MIATA's and SKYLINE's tuned profiles rebuild
    /// to their own bytes, all but SKYLINE Street X's rear downforce, 113
    /// past today's window, which comes back 108 (DYNO.md 2.9).
    #[test]
    fn the_saved_profiles_are_fixed_points() {
        let (Some(globalb), Some(save)) = (globalb(), pc_profile()) else {
            return;
        };
        let table = Table::parse(&globalb).unwrap();
        let shop = Shop::parse(&globalb).unwrap();
        let data = &save[0x24..];
        let mut checked = 0;
        for (i, car) in [(0usize, "MIATA"), (1, "SKYLINE")] {
            let base = 0x5844 + i * 0x7F2;
            let saved = &data[base..base + 0x7F2];
            let flags = &saved[0x14 + 193 * 4..0x14 + 193 * 4 + PART_COUNT];
            let mut parts = [false; PART_COUNT];
            for (p, &flag) in flags.iter().enumerate() {
                parts[p] = flag != 0;
            }
            let fitted = shop.fit_parts(parts);
            let stock = stock_record(&globalb, car);
            for profile in 0..PROFILE_COUNT {
                let at = 0x35C + SETUP_BYTES * profile;
                let mut bytes = [0u8; SETUP_BYTES];
                bytes.copy_from_slice(&saved[at..at + SETUP_BYTES]);
                if bytes == [100; SETUP_BYTES] {
                    continue;
                }
                let t = tuner(&table, &stock, &fitted, Setup(bytes));
                let mut want = bytes;
                if car == "SKYLINE" && profile == 3 {
                    want[22] = 108;
                }
                assert_eq!(t.setup.0, want, "{car} {}", PROFILE_NAMES[profile]);
                assert_eq!(u16::from(t.setup.0[16]) + u16::from(t.setup.0[17]), 200);
                checked += 1;
            }
        }
        assert_eq!(checked, 7);
    }

    /// The PC profile in the save backup: the one `20CM` file that
    /// is not a magazine cover.
    fn pc_profile() -> Option<Vec<u8>> {
        let root = std::path::Path::new("../NFS Underground 2-savebackup");
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(root)
            .ok()?
            .flatten()
            .flat_map(|dir| {
                std::fs::read_dir(dir.path())
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|entry| entry.path())
            })
            .collect();
        files.sort();
        files.into_iter().find_map(|path| {
            let bytes = std::fs::read(&path).ok()?;
            (bytes.len() < 100_000 && bytes.starts_with(b"20CM")).then_some(bytes)
        })
    }

    /// Tuning reaches the runtime's form: a Pro gearbox's first gear lands
    /// in its own block, the lowering in the wheels, the curve less the
    /// turbo; a neutral setup leaves the gearbox as it was.
    #[test]
    fn a_tuned_record_is_read_where_the_runtime_reads_it() {
        let Some(globalb) = globalb() else {
            return;
        };
        let table = Table::parse(&globalb).unwrap();
        let shop = Shop::parse(&globalb).unwrap();
        let stock = stock_record(&globalb, "240SX");
        let fitted = fitted(&shop, [3; 9], [3; 4]);
        let tier = fitted.gearbox_tier();
        assert_eq!(tier, 3);
        let block = gearbox_block(tier);
        let mut upgraded = stock.clone();
        crate::car_upgrades::upgrade_record(&mut upgraded, &fitted);
        let mut neutral = upgraded.clone();
        assert_eq!(
            tune_record(&mut neutral, &stock, &fitted, &table, Setup::default()),
            25
        );
        assert_eq!(get(&neutral, block + 0x28), get(&upgraded, block + 0x28));
        let mut setup = Setup::default();
        setup.0[10] = 150; // first gear half way to its top
        setup.0[3] = 186; // front lowering to its top
        let mut tuned = upgraded.clone();
        tune_record(&mut tuned, &stock, &fitted, &table, setup);
        let first = get(&tuned, block + 0x28);
        assert!(near(first, 3.321 + 0.9, 2e-3), "{first}");
        assert!(
            near(get(&tuned, 0x128), 0.07625, 1e-4),
            "{}",
            get(&tuned, 0x128)
        );
        // The runtime's torque curve holds no turbo: the upgraded curve's
        // points, less nothing, when the curves are untouched.
        for k in 0..CURVE_POINTS {
            assert!(near(
                get(&tuned, 0x310 + 4 * k),
                get(&neutral, 0x310 + 4 * k),
                1e-5
            ));
        }
    }
}

#[cfg(test)]
mod fitted_parts_tests {
    use super::*;
    use crate::car_upgrades::{Levels, Shop};
    use crate::tuning_menu::Category;

    /// Run 0361's Miata, the career's car at stage 2: performance
    /// `[1 1 0 1 0 1 1 1 1]` (`game_loaded`, the levels by
    /// `car_upgrades::Category`) and the RIPPER spoiler, the rest of its
    /// kit stock. The original's rule: a setting is offered while a part
    /// naming it in `0x34A1A` is fitted (`0x59AE40`: the part's id at a
    /// record's `+0`, its fitted flag at the config's `+0x50 + id`, the
    /// highest rank winning), a gear only while the box has it
    /// (`0x59B080`: `setting - 8 < gears + 2`), and a Tune Settings
    /// category is open while any of its settings is (`0x5225C0`, its
    /// seven cases 0-8, 9-15, 21-22, 18-20, 23, 24, 16-17). The runlog
    /// counted 14 (`tuning_profile`); the Author found nothing tunable
    /// because the pages had no tuner, not because of this rule.
    #[test]
    fn the_career_miata_offers_its_fitted_parts_settings() {
        let (Some(globalb), Some(geometry)) = (
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok(),
            std::fs::read("../nfsu2/CARS/MIATA/GEOMETRY.BIN").ok(),
        ) else {
            return;
        };
        let table = Table::parse(&globalb).unwrap();
        let shop = Shop::parse(&globalb).unwrap();
        let db = crate::car_parts_db::PartsDatabase::parse(&globalb).unwrap();
        let solids = crate::car_markers::solid_headers(&geometry)
            .iter()
            .map(|header| header.hash)
            .collect();
        let catalogue = crate::car_body::Catalogue::build(
            &db,
            crate::car_parts_db::OwnerTable::parse(&globalb).as_ref(),
            "MIATA",
            &solids,
        );
        let spoilers = catalogue.options(crate::car_body::BodySlot::Spoiler);
        let ripper = spoilers
            .iter()
            .find(|option| option.label == "RIPPER")
            .unwrap_or_else(|| {
                panic!(
                    "{:?}",
                    spoilers.iter().map(|o| &o.label).collect::<Vec<_>>()
                )
            });
        let mut parts = shop.fit(&Levels([1, 1, 0, 1, 0, 1, 1, 1, 1])).parts;
        shop.fit_aero(&mut parts, [0, 0, 0, ripper.level], false);
        let fitted = shop.fit_parts(parts);
        let tuner = Tuner::for_car(&globalb, "MIATA", &fitted, Setup::default()).unwrap();
        // Which fitted part offers each setting.
        let offered: Vec<(usize, usize)> = (0..SETTING_COUNT)
            .filter(|&s| tuner.available(s))
            .map(|s| (s, tuner.rec(s).unwrap().part))
            .collect();
        for &(setting, part) in &offered {
            eprintln!("{} by part {part}", SETTING_NAMES[setting]);
        }
        eprintln!(
            "spoiler level {} gears {} fitted {:?}",
            ripper.level,
            tuner.gears(),
            (0..PART_COUNT)
                .filter(|&p| fitted.parts[p])
                .collect::<Vec<_>>()
        );
        assert_eq!(tuner.count(), 14);
        let open: Vec<Category> = Category::ALL
            .into_iter()
            .filter(|category| !category.locked(&tuner))
            .collect();
        // The suspension package's two parts, the street transmission's
        // final drive, the brakes' bias, the tyres' grip, the RIPPER's
        // rear aero and the ECU; no turbo nor nitrous is fitted, and the
        // street box offers no gear nor the steering.
        assert_eq!(
            offered,
            [
                (0, 29),
                (1, 29),
                (2, 30),
                (3, 29),
                (4, 29),
                (5, 29),
                (6, 30),
                (7, 29),
                (9, 8),
                (18, 40),
                (19, 53),
                (20, 53),
                (22, 65),
                (ECU_CURVE, 48),
            ]
        );
        assert_eq!(
            open,
            [
                Category::Suspension,
                Category::Drivetrain,
                Category::Aerodynamics,
                Category::TiresBrakes,
                Category::Ecu,
            ]
        );
        // Every offered setting moves the car from one end of its window
        // or the other: the tyres' grip already stands at its window's top
        // (1.628 of 1.55 to 1.628), so only lowering it moves it.
        for &(setting, _) in &offered {
            let byte = if is_curve(setting) {
                SCALAR_COUNT + CURVE_POINTS * (setting - ECU_CURVE)
            } else {
                setting
            };
            let moved = [0u8, 200].map(|end| {
                let mut setup = Setup::default();
                setup.0[byte] = end;
                Tuner::for_car(&globalb, "MIATA", &fitted, setup)
                    .unwrap()
                    .record
                    != tuner.record
            });
            assert!(
                moved.contains(&true),
                "{} window {:?}",
                SETTING_NAMES[setting],
                tuner.window(setting, 0)
            );
        }
    }
}

#[cfg(test)]
mod race_profile_tests {
    use super::race_profile;

    /// The profile each race kind builds the car with: `0x53FC20`'s
    /// table (`0x53FCF8`, kinds 0 to 11) and `0x53FD30`'s (`0x850088`)
    /// call each kind's setup, whose `0x525ED0` call is pushed the profile.
    #[test]
    fn a_race_builds_the_car_with_its_kinds_profile() {
        use crate::quick_race::kind;
        assert_eq!(race_profile(kind::CIRCUIT), 0);
        assert_eq!(race_profile(kind::SPRINT), 0);
        assert_eq!(race_profile(kind::FREE_RUN), 0);
        assert_eq!(race_profile(kind::DRAG), 1);
        assert_eq!(race_profile(kind::DRIFT), 2);
        assert_eq!(race_profile(kind::STREET_X), 3);
        assert_eq!(race_profile(kind::URL), 4);
    }
}
