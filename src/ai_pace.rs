//! An opponent's pace (item 160, S5 of
//! `tools/research-opponents/OPPONENTS.md`): catch-up and difficulty, as the
//! race run reads them (`tools/research-races/RACES.md` R4).
//!
//! - The AI tuning, GLOBALB.BUN's chunk `0x34B00` (loaded to `0x81CB60` by
//!   `0x408200`): twelve gap curves, the placement lines, the reference
//!   scales, the progress fade, ten skill rows (speed scales, the catch-up
//!   factors, the connection thresholds, the jitter, nitrous), the human
//!   pair's curve, the cadence and the gap's cutoff.
//! - The gap-based pace (`0x4084A0`): a racer's speed scale against the
//!   human it races, by the gap along the route, its skill, the race's
//!   length and traffic, and its place.
//! - The race's speed request (`0x4172D0`): the reference human chosen, the
//!   catch-up factor and the progress fade into the controller's `+0x770`
//!   and the car's `+0x468`.
//! - The road speed's dispatch (`0x41C5E0`): the route's lane speed at the
//!   car (`0x40AB10`, `0x411DD0`), scaled by skill, outrun stage or a
//!   player's setting, times the catch-up, into the driver's controls.
//!
//! The arithmetic follows the research's transliteration
//! (`r4_catchup_vectors.py`, `r4_goal_speed_vectors.py`,
//! `r4_speed_settings_vectors.py`): wide intermediates, `f32` stores where
//! the instructions store.

use crate::ai_collection::{random, Thresholds};
use crate::ai_planner_tables as t;
use crate::ai_steering::f32w;

fn c(value: f32) -> f64 {
    f64::from(value)
}

/// The tuning's chunk in GLOBALB.BUN.
pub const TUNING_CHUNK: u32 = 0x0003_4B00;

/// A skill row (`+0x538 + 0x68 * skill`, 26 floats).
#[derive(Clone, Debug, PartialEq)]
pub struct SkillRow {
    pub floats: [f32; 26],
    /// `+0x24` (`0x55C`): the connection thresholds' row is `+0x524`'s, the
    /// row before's tail; kept apart in `AiTuning::thresholds`.
    pub drag_minimum_gear: u8,
    /// `+0x589`: the nitrous reserve flag, the byte beside `+0x588`
    /// (`ai_nitrous`, `0x416F70`).
    pub reserve: u8,
}

impl SkillRow {
    /// A drag racer's shift ranges, PhysMov's constructor's copy into the
    /// transmission (`0x5B6204..0x5B625A`): `T+0xCC`/`+0xD0` from the row's
    /// `+0x558`/`+0x55C` (floats 8 and 9), `T+0xD4`/`+0xD8` from
    /// `+0x550`/`+0x554` (6 and 7), `T+0xDC`/`+0xE0` from `+0x560`/`+0x564`
    /// (10 and 11): the ranges `0x594710` draws the gearbox's offsets in
    /// (`car_driveline::DriveTrain::ranges`).
    pub fn drag_shift_ranges(&self) -> [[f32; 2]; 3] {
        let f = &self.floats;
        [[f[8], f[9]], [f[6], f[7]], [f[10], f[11]]]
    }

    /// The ordinary road speed's scale (`+0x538`).
    pub fn speed_scale(&self) -> f32 {
        self.floats[0]
    }

    /// The catch-up factor (`+0x53C`).
    pub fn factor(&self) -> f32 {
        self.floats[1]
    }

    /// Street X's speed scale (`+0x540`).
    pub fn street_scale(&self) -> f32 {
        self.floats[2]
    }

    /// Street X's catch-up factor (`+0x544`).
    pub fn street_factor(&self) -> f32 {
        self.floats[3]
    }

    /// The warm-up, seconds (`+0x580`).
    pub fn warmup(&self) -> f32 {
        self.floats[18]
    }

    /// The jitter's half range (`+0x584`).
    pub fn jitter(&self) -> f32 {
        self.floats[19]
    }
}

/// The AI tuning, decoded (`0x34B00`): game content, read from the data.
#[derive(Clone, Debug, PartialEq)]
pub struct AiTuning {
    /// Twelve XY curves of eleven points (`+0x58` apart).
    pub curves: Vec<Vec<[f32; 2]>>,
    /// `+0x420` .. `+0x423`.
    pub street_flags: [u8; 4],
    pub placement_skill0: [f32; 16],
    pub placement_skill9: [f32; 16],
    pub reference_scale_ge1: [[f32; 2]; 6],
    pub reference_scale_lt1: [[f32; 2]; 6],
    pub progress_curve: Vec<[f32; 2]>,
    pub rows: Vec<SkillRow>,
    pub thresholds: Vec<Thresholds>,
    pub human_gap_curve: Vec<[f32; 2]>,
    pub cadence: f32,
    pub gap_cutoff: f32,
    /// `+0x530 + 0x68 * skill`: the chance a racer's controller permits an
    /// action against a target (`K.virtual9C`, `0x408280`).
    pub permit: Vec<f32>,
    /// `+0x934 + 8 * selector`: each descriptor behaviour's Block priority
    /// and its flag (`+0x938`) that adds both cars' half lengths to the gap
    /// (`0x414130`), by the descriptor's byte `+0x902`.
    pub behaviors: [(i32, u8); 3],
    /// `+0xAD4`: the seconds between an ordinary racer's coordinate jitter
    /// draws (`0x41C6E0`).
    pub jitter_cadence: f32,
}

fn floats_at(p: &[u8], at: usize, n: usize) -> Vec<f32> {
    (0..n)
        .map(|k| f32::from_le_bytes(p[at + 4 * k..at + 4 * k + 4].try_into().unwrap()))
        .collect()
}

fn points_at(p: &[u8], at: usize, n: usize) -> Vec<[f32; 2]> {
    floats_at(p, at, 2 * n)
        .chunks_exact(2)
        .map(|q| [q[0], q[1]])
        .collect()
}

/// The chunk's payload in a bundle, walking into containers (high bit set).
pub fn find_chunk(data: &[u8], id: u32) -> Option<&[u8]> {
    let mut at = 0;
    while at + 8 <= data.len() {
        let cid = u32::from_le_bytes(data[at..at + 4].try_into().unwrap());
        let size = u32::from_le_bytes(data[at + 4..at + 8].try_into().unwrap()) as usize;
        if size > data.len() - at - 8 {
            return None;
        }
        let body = &data[at + 8..at + 8 + size];
        if cid == id {
            return Some(body);
        }
        if cid & 0x8000_0000 != 0 {
            if let Some(found) = find_chunk(body, id) {
                return Some(found);
            }
        }
        at += 8 + size;
    }
    None
}

impl AiTuning {
    /// GLOBALB.BUN's tuning.
    pub fn from_globalb(data: &[u8]) -> Option<AiTuning> {
        AiTuning::decode(find_chunk(data, TUNING_CHUNK)?)
    }

    pub fn decode(p: &[u8]) -> Option<AiTuning> {
        if p.len() < 0xAE0 {
            return None;
        }
        let pairs = |at: usize| -> [[f32; 2]; 6] {
            let v = floats_at(p, at, 12);
            std::array::from_fn(|k| [v[2 * k], v[2 * k + 1]])
        };
        Some(AiTuning {
            curves: (0..12).map(|i| points_at(p, i * 0x58, 11)).collect(),
            street_flags: [p[0x420], p[0x421], p[0x422], p[0x423]],
            placement_skill0: floats_at(p, 0x424, 16).try_into().unwrap(),
            placement_skill9: floats_at(p, 0x464, 16).try_into().unwrap(),
            reference_scale_ge1: pairs(0x49C),
            reference_scale_lt1: pairs(0x4CC),
            progress_curve: points_at(p, 0x504, 4),
            rows: (0..10)
                .map(|i| SkillRow {
                    floats: floats_at(p, 0x538 + 0x68 * i, 26).try_into().unwrap(),
                    drag_minimum_gear: p[0x588 + 0x68 * i] + 1,
                    reserve: p[0x589 + 0x68 * i],
                })
                .collect(),
            thresholds: (0..10)
                .map(|i| {
                    let v = floats_at(p, 0x524 + 0x68 * i, 3);
                    Thresholds {
                        a: v[0],
                        b: v[1],
                        c: v[2],
                    }
                })
                .collect(),
            human_gap_curve: points_at(p, 0xA6C, 4),
            cadence: floats_at(p, 0xAD8, 1)[0],
            gap_cutoff: floats_at(p, 0xADC, 1)[0],
            permit: (0..10)
                .map(|i| floats_at(p, 0x530 + 0x68 * i, 1)[0])
                .collect(),
            behaviors: std::array::from_fn(|i| {
                let at = 0x934 + 8 * i;
                (
                    i32::from_le_bytes(p[at..at + 4].try_into().unwrap()),
                    p[at + 4],
                )
            }),
            jitter_cadence: floats_at(p, 0xAD4, 1)[0],
        })
    }
}

/// An XY curve at `x` (`0x576790`): flat past its ends, linear between, a
/// degenerate span's midpoint.
pub fn xy(points: &[[f32; 2]], x: f64) -> f64 {
    let x = f32w(x);
    if points.len() <= 1 || x <= c(points[0][0]) {
        return c(points[0][1]);
    }
    if x >= c(points[points.len() - 1][0]) {
        return c(points[points.len() - 1][1]);
    }
    for pair in points.windows(2) {
        let ([a, b], [cc, d]) = (pair[0].map(c), pair[1].map(c));
        if a <= x && x <= cc {
            let fraction = if (cc - a).abs() > c(t::XY_EPSILON) {
                (x - a) / (cc - a)
            } else {
                0.5
            };
            return b + (d - b) * fraction;
        }
    }
    c(points[0][1])
}

/// A value by skill between its skill-0 and skill-9 ends (`0x576C60`).
pub fn line(y0: f64, y9: f64, skill: i32) -> f32 {
    let slope = f32w((y9 - y0) / 9.0);
    (slope * f64::from(skill.max(0)) + y0) as f32
}

/// What the gap-based pace reads (`0x4084A0`).
#[derive(Clone, Debug, PartialEq)]
pub struct PaceInput {
    /// The gap to the reference human along the route.
    pub gap: f32,
    pub skill: i32,
    pub sprint: bool,
    pub laps: i32,
    /// The race's traffic setting (2 and 3 the heavier).
    pub traffic: i32,
    pub street: bool,
    pub outrun: bool,
    pub self_rank: i32,
    pub human_rank: i32,
    pub self_speed: f32,
    pub human_speed: f32,
    pub enabled: bool,
}

impl Default for PaceInput {
    fn default() -> PaceInput {
        PaceInput {
            gap: 0.0,
            skill: 0,
            sprint: false,
            laps: 3,
            traffic: 1,
            street: false,
            outrun: false,
            self_rank: 2,
            human_rank: 1,
            self_speed: 30.0,
            human_speed: 30.0,
            enabled: true,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pace {
    pub pace: f32,
    pub placement: f32,
    pub curves: Option<[usize; 2]>,
    pub correction: f64,
}

/// The gap-based pace and placement (`0x4084A0`): the gap's curves by the
/// race's length and traffic (Street X's own), between skill 0 and 9; an
/// outrun's trailing racer's times 1.5; corrected by the speeds' difference
/// over the gap; the placement line by the places' difference.
pub fn gap_pace(tuning: &AiTuning, input: &PaceInput) -> Pace {
    if !input.enabled || input.gap > tuning.gap_cutoff {
        return Pace {
            pace: 0.0,
            placement: 0.0,
            curves: None,
            correction: 0.0,
        };
    }
    let level = if input.sprint || input.laps < t::SHORT_RACE_LAPS {
        0
    } else {
        1
    };
    let index = 2 * level + usize::from(matches!(input.traffic, 2 | 3));
    let (low, high) = if input.street {
        (8, 9)
    } else {
        (index, index + 4)
    };
    let gap = c(input.gap);
    let a = f32w(xy(&tuning.curves[low], gap));
    let b = f32w(xy(&tuning.curves[high], gap));
    let mut pace = c(line(a, b, input.skill));
    if input.outrun && input.self_rank != 1 {
        pace = f32w(pace * c(t::OUTRUN_PACE));
    }
    let correction = ((c(input.self_speed) - c(input.human_speed)) * c(t::SPEED_CORRECTION)
        / (c(t::SPEED_CORRECTION_GAP) * gap * gap + 1.0))
        .clamp(-c(t::SPEED_CORRECTION_MAX), c(t::SPEED_CORRECTION_MAX));
    let pace = (pace + correction) as f32;
    let mut placement = 0.0;
    if !input.street || tuning.street_flags[0] != 0 {
        let delta = input.human_rank - input.self_rank;
        let i = delta + if delta < 0 { 8 } else { 7 };
        if let Some(i) = usize::try_from(i).ok().filter(|i| *i < 16) {
            placement = line(
                c(tuning.placement_skill0[i]),
                c(tuning.placement_skill9[i]),
                input.skill,
            );
        }
    }
    Pace {
        pace,
        placement,
        curves: Some([low, high]),
        correction,
    }
}

/// The reference human of two (`0x417473`): the better placed one, or the
/// worse when the racer runs behind the field's split.
pub fn select_reference(human_ranks: &[i32], self_rank: i32, ai_count: i32) -> usize {
    if human_ranks.len() == 1 {
        return 0;
    }
    let better = if human_ranks[0] <= human_ranks[1] {
        0
    } else {
        1
    };
    let worse = 1 - better;
    let mut split = ai_count / 2;
    if human_ranks[better] <= split {
        split += 1;
    }
    if human_ranks[worse] <= split {
        split += 1;
    }
    if self_rank > split {
        worse
    } else {
        better
    }
}

/// The reference human's speed against its road's (`0x602650`, each
/// human's update; `0x5EB200` reads it): once a second while the race runs
/// (`0x8900D8` 4 or 5), its car's speed (`+0x430`) over its node's lane-0
/// byte (`+0x2C`, as the load builds it, `route_speeds`) into a window of
/// ten (`0x5F1670`'s `+0xA0`, `0x576970`: the running sum over the samples
/// taken, at most ten); a byte of 0 counts 1 when the car moves (0.01 m/s,
/// `0x78425C`) and 0 when not, no node 1. Ours: 1 before the first sample.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HumanRatio {
    samples: Vec<f32>,
    next: usize,
    sum: f32,
    last: Option<f64>,
}

/// The window's size (`0x5F1670`).
pub const RATIO_SAMPLES: usize = 10;

impl HumanRatio {
    /// The sample at `seconds` of the race, once a second.
    pub fn sample(&mut self, seconds: f64, speed: f32, node_speed: Option<u8>) {
        // A restart's clock back from the go: a new race's window.
        if self.last.is_some_and(|last| seconds < last) {
            *self = HumanRatio::default();
        }
        if self.last.is_some_and(|last| seconds - last < 1.0) {
            return;
        }
        self.last = Some(seconds);
        let value = match node_speed {
            None => 1.0,
            Some(0) => {
                if speed >= 0.01 {
                    1.0
                } else {
                    0.0
                }
            }
            Some(byte) => speed / f32::from(byte),
        };
        if self.samples.len() < RATIO_SAMPLES {
            self.samples.push(0.0);
        }
        let slot = self.next % RATIO_SAMPLES;
        let old = std::mem::replace(&mut self.samples[slot], value);
        self.sum = self.sum + value - old;
        self.next = (slot + 1) % RATIO_SAMPLES;
    }

    /// The mean (`+0x0C`).
    pub fn value(&self) -> f32 {
        if self.samples.is_empty() {
            1.0
        } else {
            self.sum / self.samples.len() as f32
        }
    }
}

/// What the race's speed request's last stage reads (`0x4174C5`).
#[derive(Clone, Debug, PartialEq)]
pub struct FinishInput {
    pub pace: f32,
    pub skill: i32,
    /// The reference human's place byte (`+0xA`), 0 to 5.
    pub reference_rank: usize,
    /// The reference's value (`0x5EB200`, an `f32` in the original).
    pub reference_scale: f64,
    /// The racer's progress (`+0x14`), laps.
    pub progress: f32,
    pub laps: i32,
    pub street: bool,
    /// The race's catch-up option (`0x89E7F8`).
    pub enabled: bool,
    /// The action's `+0x1FE`.
    pub action: bool,
    pub reference: bool,
}

impl Default for FinishInput {
    fn default() -> FinishInput {
        FinishInput {
            pace: 1.0,
            skill: 0,
            reference_rank: 1,
            reference_scale: 1.0,
            progress: 0.5,
            laps: 3,
            street: false,
            enabled: true,
            action: true,
            reference: true,
        }
    }
}

/// The catch-up factor and the progress fade (`0x4174C5` .. `0x417527`):
/// the controller's `+0x770` and the car's `+0x468`, at least 1.
pub fn finish(tuning: &AiTuning, input: &FinishInput) -> (f32, f32) {
    let mut pace = c(input.pace);
    let street_ok = |flag: usize| !input.street || tuning.street_flags[flag] != 0;
    if input.enabled && input.action && input.reference && street_ok(2) {
        let row = &tuning.rows[input.skill.max(0) as usize];
        let factor = c(if input.street {
            row.street_factor()
        } else {
            row.factor()
        });
        let pairs = if input.reference_scale >= 1.0 {
            &tuning.reference_scale_ge1
        } else {
            &tuning.reference_scale_lt1
        };
        let [e0, e1] = pairs[input.reference_rank].map(c);
        let q = e0 + (e1 - e0) * f64::from(input.skill.clamp(0, 9)) / 9.0;
        let scaled = f32w(1.0 + (input.reference_scale - 1.0) * q);
        // `0x401050` is a max: the first when greater, else the second; the
        // product at `0x41766F` takes the frame's `+0x18`, the gap pace
        // `0x417527` stored, not the factor (R4 had the factor until
        // 2026-11-14, `tools/research-ai-behaviour/REPORT.md` fix 3).
        let ceiling = if scaled > factor { scaled } else { factor };
        pace *= ceiling;
    }
    if input.action && input.reference && street_ok(3) {
        let residual = f32w(pace - 1.0);
        let laps = f64::from(input.laps.max(1));
        pace = xy(&tuning.progress_curve, f32w(c(input.progress) / laps)) * residual + 1.0;
    }
    let pace = pace as f32;
    (pace, pace.max(1.0))
}

/// A lane's speed on an element (`0x401CA0`'s stored copies).
fn lane_speed(speeds: &[f32; 5], lane: i32) -> f64 {
    match lane {
        0 => c(speeds[0]),
        2..=5 => c(speeds[lane as usize - 1]),
        _ => 0.0,
    }
}

/// What the route speed reads of an element: its coordinate, its along,
/// its node and its speeds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpeedElement {
    pub coord: f32,
    pub along: f32,
    pub node: (i32, i32),
    pub speeds: [f32; 5],
}

/// An element the route speed can read, read in place (ours, item 62: the
/// racer's collection asked with no list of [`SpeedElement`]s built).
pub trait SpeedRow {
    fn speed_element(&self) -> SpeedElement;
}

impl SpeedRow for SpeedElement {
    fn speed_element(&self) -> SpeedElement {
        *self
    }
}

/// `0x40AB10`: the element nearest a coordinate, bit 1 only those at or past
/// it plus the tolerance, bit 2 only those at or before it less it.
pub fn locate_coordinate<E: SpeedRow>(
    elements: &[E],
    coordinate: f64,
    flags: u8,
    start: usize,
    tolerance: f64,
) -> i32 {
    let mut best = -1;
    let mut distance = 99999.0f64;
    for (i, e) in elements.iter().enumerate().skip(start) {
        let at = c(e.speed_element().coord);
        if flags & 1 != 0 && coordinate + tolerance > at {
            continue;
        }
        if flags & 2 != 0 && coordinate - tolerance < at {
            continue;
        }
        let d = (at - coordinate).abs();
        if best == -1 || d < distance {
            best = i as i32;
            distance = f32w(d);
        }
    }
    best
}

/// The route's lane speed at a coordinate (`0x411DD0`): between the element
/// at or before it and the next of another node; before the first, the
/// last's (as native).
pub fn route_speed<E: SpeedRow>(elements: &[E], coordinate: f64, lane: i32) -> f64 {
    let i = locate_coordinate(elements, coordinate, 2, 0, 0.0);
    if i == -1 {
        return elements
            .last()
            .map_or(0.0, |last| lane_speed(&last.speed_element().speeds, lane));
    }
    let e = elements[i as usize].speed_element();
    let Some(other) = elements[i as usize + 1..]
        .iter()
        .map(SpeedRow::speed_element)
        .find(|n| n.node != e.node)
    else {
        return lane_speed(&e.speeds, lane);
    };
    let at = c(e.coord) - c(e.along);
    let lo = lane_speed(&e.speeds, lane);
    let hi = lane_speed(&other.speeds, lane);
    lo + (hi - lo) * (coordinate - at) / (c(other.coord) - at)
}

/// Which way the road speed is chosen (`0x41C5E0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpeedBranch {
    Empty,
    Debug74,
    Debug88,
    Explicit,
    Timer,
    Drag,
    Player,
    Street,
    Outrun,
    Unscaled,
    Ordinary,
}

/// What the road speed's dispatch reads.
#[derive(Clone, Debug, PartialEq)]
pub struct SpeedInput {
    pub road_present: bool,
    pub debug74: bool,
    /// `0x88`'s debug: the node's speed byte by the lane, mapped by
    /// direction; lane -1 reads the byte before (`+0x2B`), so eleven from
    /// there.
    pub debug88: Option<[u8; 11]>,
    pub reverse: bool,
    /// The action's explicit speed byte, when its pointer is set.
    pub explicit: Option<u8>,
    pub timer: i64,
    pub drag: bool,
    pub participant: bool,
    pub raw_skill: i32,
    pub player: Option<f32>,
    pub street: bool,
    pub outrun: bool,
    pub stage: i32,
    pub career_gate: bool,
    pub participant_byte_a: u8,
    pub unscaled: bool,
    pub coordinate: f32,
    pub jitter: f32,
    pub lane: i32,
    /// The route's speed at the coordinate, `route_speed`'s.
    pub route: f64,
    pub catchup: f32,
    pub automatic: bool,
    pub action_speed: f32,
    pub action_second: f32,
    pub action_third: f32,
    pub action_fourth: u8,
    pub goal_cap: f32,
}

impl Default for SpeedInput {
    fn default() -> SpeedInput {
        SpeedInput {
            road_present: true,
            debug74: false,
            debug88: None,
            reverse: false,
            explicit: None,
            timer: 0,
            drag: false,
            participant: true,
            raw_skill: 0,
            player: None,
            street: false,
            outrun: false,
            stage: 0,
            career_gate: false,
            participant_byte_a: 0,
            unscaled: false,
            coordinate: 0.0,
            jitter: 0.0,
            lane: 0,
            route: 0.0,
            catchup: 1.0,
            automatic: true,
            action_speed: 20.0,
            action_second: 0.2,
            action_third: 1.0,
            action_fourth: 1,
            goal_cap: 1e9,
        }
    }
}

/// The driver's speed controls (`0x4054A0`): the target speed, the brake
/// lock, the third and the enable.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Controls {
    pub branch: SpeedBranch,
    pub coordinate: f32,
    pub scale: f32,
    pub cap: f32,
    pub target: f32,
    pub second: f32,
    pub third: f32,
    pub fourth: u8,
}

/// The road speed's dispatch (`0x41C5E0`). The route's speed is looked up at
/// the returned coordinate (an ordinary racer's moved by its jitter); the
/// caller hands it in `route`.
pub fn dispatch(tuning: &AiTuning, input: &SpeedInput) -> Controls {
    let cap = c(t::FAR);
    let mut coordinate = f32w(c(input.coordinate));
    let mut scale = 1.0f64;
    let (mut target, second, mut third, fourth) = (0.0f64, 0.0f64, 0.0f64, 1u8);
    let branch;
    if !input.road_present {
        branch = SpeedBranch::Empty;
    } else if input.debug74 {
        branch = SpeedBranch::Debug74;
        target = 15.0;
        third = c(t::DEBUG_THIRD);
    } else if let Some(bytes) = input.debug88 {
        branch = SpeedBranch::Debug88;
        let index = if input.lane == -1 {
            -1
        } else if !input.reverse {
            input.lane
        } else if input.lane == 0 {
            1
        } else if (2..6).contains(&input.lane) {
            input.lane + 4
        } else {
            input.lane
        };
        target = f64::from(bytes[(index + 1).clamp(0, 10) as usize]);
    } else {
        let speed;
        let mut route_branch = None;
        if let Some(explicit) = input.explicit {
            branch = SpeedBranch::Explicit;
            speed = f64::from(explicit);
        } else if input.timer != 0 && input.timer != 0x7FFF_FFFF {
            branch = SpeedBranch::Timer;
            speed = c(t::FAR);
        } else if input.drag && input.participant {
            branch = SpeedBranch::Drag;
            speed = c(t::FAR);
        } else {
            let row = |index: usize| {
                let skill = input.raw_skill.max(0) as usize;
                c(tuning.rows[skill.min(tuning.rows.len() - 1)].floats[index])
            };
            if let Some(player) = input.player {
                route_branch = Some(SpeedBranch::Player);
                scale = f32w(c(player));
            } else if input.street {
                route_branch = Some(SpeedBranch::Street);
                scale = row(2);
            } else if input.outrun {
                route_branch = Some(SpeedBranch::Outrun);
                let selected = if input.career_gate {
                    input.stage.clamp(0, 6) as usize
                } else {
                    0
                };
                scale = c(if input.participant_byte_a == 1 {
                    t::OUTRUN_SCALE_LEAD[selected]
                } else {
                    t::OUTRUN_SCALE[selected]
                });
            } else if input.unscaled {
                route_branch = Some(SpeedBranch::Unscaled);
            } else {
                route_branch = Some(SpeedBranch::Ordinary);
                scale = row(0);
                coordinate = f32w(coordinate + f32w(c(input.jitter)));
            }
            branch = route_branch.unwrap();
            let value = f32w(input.route);
            speed = if value.abs() <= c(t::EPSILON) {
                30.0
            } else {
                value
            };
        }
        let _ = route_branch;
        let mut out = controls(speed, scale, c(input.catchup), input);
        out.branch = branch;
        out.coordinate = coordinate as f32;
        return out;
    }
    let target = target.min(c(input.goal_cap)).min(cap);
    Controls {
        branch,
        coordinate: coordinate as f32,
        scale: scale as f32,
        cap: cap as f32,
        target: target as f32,
        second: second as f32,
        third: third as f32,
        fourth,
    }
}

/// The controls from a speed (`0x41C5E0`'s tail): the cap, the speed times
/// the scale and the catch-up; an automatic racer's target the cap, else
/// the action's; at most the goal's cap and the cap.
pub fn controls(speed: f64, scale: f64, catchup: f64, input: &SpeedInput) -> Controls {
    let cap = f32w(speed * scale * catchup);
    let (target, second) = if input.automatic {
        (cap, 0.0)
    } else {
        (c(input.action_speed), c(input.action_second))
    };
    let target = target.min(c(input.goal_cap)).min(cap);
    Controls {
        branch: SpeedBranch::Ordinary,
        coordinate: input.coordinate,
        scale: scale as f32,
        cap: cap as f32,
        target: target as f32,
        second: second as f32,
        third: input.action_third,
        fourth: input.action_fourth,
    }
}

/// An ordinary racer's coordinate jitter, redrawn past the cutoff
/// (`0x41C500`): within the skill's half range either way. Returns the
/// jitter and the draw's state, unchanged when not redrawn.
pub fn jitter_update(
    tuning: &AiTuning,
    skill: i32,
    age_seconds: f64,
    cutoff: f64,
    old: f32,
    seed: u32,
) -> (f32, u32, bool) {
    if !((0..10).contains(&skill) && age_seconds > cutoff) {
        return (old, seed, false);
    }
    let j = c(tuning.rows[skill as usize].jitter());
    let (state, draw) = random(seed, f32w(j * 2.0) as f32);
    ((draw - j) as f32, state, true)
}

/// The race's catch-up option's address (`0x83AAB4` + the mode's).
pub fn option_address(mode: i32) -> u32 {
    (0x83_AAB4 + if mode == 12 { 0x119 } else { 0x15 + 20 * mode }) as u32
}

/// The writers that set the catch-up flag `0x89E7F8` at a race's setup.
const ZERO_WRITERS: [u32; 9] = [
    0x4F_EF80, 0x4F_EFF0, 0x4F_F070, 0x4F_F0E0, 0x4F_F160, 0x52_6720, 0x52_6830, 0x53_F580,
    0x53_F690,
];
const COPY_WRITERS: [u32; 4] = [0x53_F150, 0x53_F370, 0x53_F830, 0x53_FA40];

/// What a race's setup writer leaves in the catch-up flag: 0, the mode's
/// stored option, 1 (`0x5ED5F0`'s defaults) or nothing (`0x5322E0`).
pub fn setup_catchup(writer: u32, stored: u8, previous: u8) -> Option<u8> {
    if ZERO_WRITERS.contains(&writer) {
        Some(0)
    } else if COPY_WRITERS.contains(&writer) {
        Some(stored)
    } else if writer == 0x5E_D5F0 {
        Some(1)
    } else if writer == 0x53_22E0 {
        Some(previous)
    } else {
        None
    }
}

/// The setup writer for a session's kind (`0x53FD30`).
pub fn setup_writer(session_kind: i32) -> u32 {
    match session_kind {
        0 | 1 => 0x53_F150,
        2 => 0x53_F690,
        3 => 0x53_F830,
        4 => 0x53_FA40,
        5 | 10 => 0x53_F370,
        8 => 0x52_6830,
        _ => 0x5E_D5F0,
    }
}

/// The catch-up flag a race's packet or setup leaves (`0x601D20`,
/// `0x53FD30`): a session's direct copy of the received byte, else the
/// setup writer's for its kind.
pub fn catchup_from_packet(received: u8, session_gate: bool, session_kind: i32) -> u8 {
    let stored = u8::from(received != 0);
    if session_gate {
        return stored;
    }
    setup_catchup(setup_writer(session_kind), stored, 99).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tuning() -> Option<AiTuning> {
        let path = "nfsu2/GLOBAL/GLOBALB.BUN";
        let data = std::fs::read(format!("../{path}")).ok()?;
        Some(AiTuning::from_globalb(&data).expect("the tuning chunk"))
    }

    /// The route's lane speed, the coordinate locator, the controls' caps
    /// and their join with the catch-up (`r4_goal_speed_vectors`).
    /// The reference human's window (`0x602650`, `0x576970`): a sample a
    /// second, its speed over its node's byte, the mean of the ten last; a
    /// byte of 0 counts 1 moving and 0 standing, no node 1.
    #[test]
    fn the_human_ratio_is_a_mean_of_ten_seconds() {
        let mut ratio = HumanRatio::default();
        assert_eq!(ratio.value(), 1.0);
        ratio.sample(0.0, 30.0, Some(20));
        ratio.sample(0.5, 90.0, Some(20));
        assert_eq!(ratio.value(), 1.5);
        ratio.sample(1.0, 10.0, Some(20));
        assert_eq!(ratio.value(), 1.0);
        for second in 2..12 {
            ratio.sample(f64::from(second), 0.0, Some(0));
        }
        assert_eq!(ratio.value(), 0.0);
        ratio.sample(12.0, 5.0, Some(0));
        ratio.sample(13.0, 0.0, None);
        assert!((ratio.value() - 0.2).abs() < 1e-6, "{}", ratio.value());
        ratio.sample(0.0, 40.0, Some(20));
        assert_eq!(ratio.value(), 2.0, "a restart starts anew");
    }

    /// A drag racer's shift ranges by skill, rows 0, 1, 5 and 9 of
    /// GLOBALB's tuning (`0x5B6204..0x5B625A`); `T+0xD4..D8` is 0 to 0.01
    /// in every row (the plan's table rounds it to 0, 0).
    #[test]
    fn the_drag_shift_ranges_are_the_rows() {
        let Some(tuning) = tuning() else {
            return;
        };
        for (skill, low, high) in [
            (0, -900.0, 300.0),
            (1, -800.0, 260.0),
            (5, -290.0, 85.0),
            (9, -110.0, 15.0),
        ] {
            assert_eq!(
                tuning.rows[skill].drag_shift_ranges(),
                [[low, high], [0.0, 0.01], [low, high]],
                "skill {skill}"
            );
        }
    }
}
