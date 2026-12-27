//! The post-race Race Stats page (item 175; research note N33,
//! `tools/research-next/n33_handover_spec.json`, `n33_vectors_spec.json`,
//! `n33_assets_spec.json`): `UI_PostRaceStats.fng` in
//! `GLOBAL/InGameRace.bun`.
//!
//! - **The counters** (`0x6016A0`, sampled by `0x607760` while a racer has
//!   no result, [`Tally::sample`]): the top speed (`S+0`), the average
//!   (`S+4`, the path the car drove, `C+0x414`, over the race's clock since
//!   the go), the shifts (`S+0x18` every gear past the last, `S+0x1C` those
//!   of the full car model over a quality of 0.5), each lap's time, and a
//!   drift's score in each lap (`P+0x13C`, [`Tally::drift_lap`]).
//! - **The snapshot** (`0x515DB0`): a record a racer, ranked; the counters
//!   copied word for word (`R+0x10C` to `R+0x13C`), a drag's projected
//!   racer's top speed drawn under its cap ([`projected_top`]), a drift's
//!   score, best and longest ([`drift_snapshot`]); the laps' positions by a
//!   stable sort on the cumulative times (`0x503360`; a drift's second pass
//!   on the points, `0x5033F0`, is never shown), each lap's leader a lap
//!   led.
//! - **The page** (`0x4E9C00`, `0x4FBBC0`): `RACER_DATA` "%2d   %s - %s"
//!   (rank, name, car), the general rows in `OPTION_NAME_n` and
//!   `OPTION_DATA_n` by the race's kind, the laps in `TIME_DATA_n` and
//!   `POSITION_DATA_n` ten to a page, the arrows; left and right walk the
//!   racers (`0x4F3DE0`, no wrap); back returns to the page before, and
//!   nothing else answers (`0x4FBE20`).
//! - **Where the rows go**: every row object's `Init` is below the canvas
//!   and the code places them. The general rows from `TITLE_MASTER`'s and
//!   `DATA_MASTER`'s top-left (`0x552780`'s list, `0x51FF80`), a title
//!   box's height apart (`0x54F820`); the laps from `TIME_MASTER`'s and
//!   `POSITION_MASTER`'s (`0x4F3CA0`, `0x4BFD40`), a lap box's height
//!   apart. The four masters are templates, never drawn: their `INIT`
//!   chains to `HIDDEN`.

use crate::feng::{feng_hash, master, money, Changes, Package};
use crate::language::Strings;
use crate::race_hud::time_text;

pub const PACKAGE: &str = "UI_PostRaceStats.fng";

/// `0x784268`: a race tick's seconds.
const TICK: f32 = 0.000_250_000_011_874_362_8;
/// `0x78426C` and `0x7904FC`: metres a second to miles and to kilometres an
/// hour; the units' keys.
const MPH: f32 = 2.236_999_988_555_908;
const KMH: f32 = 3.599_999_904_632_568_4;
const MPH_KEY: u32 = 0xE74B_86F8;
const KMH_KEY: u32 = 0xE74B_7E13;
/// `0x784550`: the band a racer's top-speed candidate must keep, and a
/// car's speed to count in its distance (`0x604830`).
const TOP_BAND: f32 = 1000.0;
/// `0x7844F4`: a projected drag racer's top speed's spread, a share of its
/// cap.
const DRAG_SPREAD: f32 = 0.050_000_001;
/// `P+0x13C`'s scores, by lap (`0x5F7BD6`, `0x15`).
pub const LAP_SCORES: usize = 21;
/// The laps a page shows.
const LAPS_A_PAGE: u32 = 10;
/// The general rows' objects.
pub const ROWS: usize = 10;
/// The arrows (`0x4A4480`).
pub const LEFT_ARROW: u32 = 0x4449_69FD;
pub const RIGHT_ARROW: u32 = 0x4449_69FE;
/// The left and right presses' messages (`0x4F3DE0`).
pub const LEFT: u32 = 0x9120_409E;
pub const RIGHT: u32 = 0xB597_1BF1;
/// The templates the code reads the rows' boxes from: the general rows'
/// (`0x797DA4`, `0x797D98`) and the laps' (`0x79836C`, `0x79835C`).
pub const MASTERS: [&str; 4] = [
    "TITLE_MASTER",
    "DATA_MASTER",
    "TIME_MASTER",
    "POSITION_MASTER",
];

/// A box on the canvas, origin at its centre: the top-left and the size
/// (`0x51D070`, an image's centre less half its size; `0x51D730`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub left: f32,
    pub top: f32,
    pub width: f32,
    pub height: f32,
}

impl Rect {
    /// The template `name`'s box, `fallback` when the package has none.
    fn of(package: &Package, name: &str, fallback: Rect) -> Rect {
        let centre = [
            fallback.left + fallback.width * 0.5,
            fallback.top + fallback.height * 0.5,
        ];
        let ([x, y], [width, height]) =
            master(package, name, (centre, [fallback.width, fallback.height]));
        Rect {
            left: x - width * 0.5,
            top: y - height * 0.5,
            width,
            height,
        }
    }
}

/// The page's boxes as its code reads them.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Layout {
    /// `TITLE_MASTER` (`+0xF4`, `+0x10C`): the general rows' names.
    pub title: Rect,
    /// `DATA_MASTER` (`+0x11C`, `+0x114`): their values.
    pub data: Rect,
    /// `TIME_MASTER` (`+0x150`, `+0x158`): the laps' times.
    pub time: Rect,
    /// `POSITION_MASTER` (`+0x160`, `+0x168`): the laps' positions.
    pub position: Rect,
}

/// `0x51FF80` and `0x4F3CA0`: the four templates' boxes. Without one, the
/// constructors' own: a row 175 by 24 at the origin (`0x55288A` to
/// `0x5528B2`), the laps' boxes zero (`0x4FBBF1` to `0x4FBC27`).
pub fn layout(package: &Package) -> Layout {
    let row = Rect {
        width: 175.0,
        height: 24.0,
        ..Rect::default()
    };
    Layout {
        title: Rect::of(package, MASTERS[0], row),
        data: Rect::of(package, MASTERS[1], row),
        time: Rect::of(package, MASTERS[2], Rect::default()),
        position: Rect::of(package, MASTERS[3], Rect::default()),
    }
}

/// `0x54F820`'s general row `slot` (from 0): where its name and its value
/// go. The name, left-justified (`OPTION_NAME_n`), at the title box's
/// top-left (`0x52D800`); the value, right-justified (`OPTION_DATA_n`),
/// its right edge on the value box's at that box's top (`0x4A4300`). Each
/// row is the title box's height below the one before (`+0x108` plus
/// `+0x128`, which stays 0), the value box's too.
pub fn general_row(layout: &Layout, slot: usize) -> ([f32; 2], [f32; 2]) {
    let down = slot as f32 * layout.title.height;
    (
        [layout.title.left, layout.title.top + down],
        [layout.data.left + layout.data.width, layout.data.top + down],
    )
}

/// `0x4BFD40`'s lap row `slot` (from 0): the time, left-justified
/// (`TIME_DATA_n`), at the time box's top-left; the position, centred
/// (`POSITION_DATA_n`), across the position box at its top (`0x52D800`).
/// Each box steps down by its own height (`+0x15C`, `+0x16C`, plus
/// `+0x128`).
pub fn lap_row(layout: &Layout, slot: usize) -> ([f32; 2], [f32; 2]) {
    let slot = slot as f32;
    (
        [
            layout.time.left,
            layout.time.top + slot * layout.time.height,
        ],
        [
            layout.position.left + layout.position.width * 0.5,
            layout.position.top + slot * layout.position.height,
        ],
    )
}

/// One general row (`0x795130` to `0x795388`'s readers).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stat {
    FinishTime,
    TimeBehind,
    TopSpeed,
    AverageSpeed,
    PerfectShifts,
    BestLap,
    LapsLed,
    Score,
    BestDrift,
    LongestDrift,
}

impl Stat {
    /// Its label's key.
    pub fn label(self) -> u32 {
        match self {
            Stat::FinishTime => 0xF9D7_F4C2,
            Stat::TimeBehind => 0xAB44_ED8B,
            Stat::TopSpeed => 0x5D30_4669,
            Stat::AverageSpeed => 0x5F38_E63E,
            Stat::PerfectShifts => 0x680A_C597,
            Stat::BestLap => 0xAF69_43CB,
            Stat::LapsLed => 0xADBF_D917,
            Stat::Score => 0xE8AE_BFAF,
            Stat::BestDrift => 0xD7D8_CA79,
            Stat::LongestDrift => 0x5C17_EC47,
        }
    }

    /// Its name in the handover's vectors.
    #[cfg(test)]
    pub fn name(self) -> &'static str {
        match self {
            Stat::FinishTime => "finish_time",
            Stat::TimeBehind => "time_behind",
            Stat::TopSpeed => "top_speed",
            Stat::AverageSpeed => "average_speed",
            Stat::PerfectShifts => "perfect_shifts",
            Stat::BestLap => "best_lap",
            Stat::LapsLed => "laps_led",
            Stat::Score => "score",
            Stat::BestDrift => "best_drift",
            Stat::LongestDrift => "longest_drift",
        }
    }
}

/// The race's kind as the page reads it: a drift (`0x89E7D9`, `0x890104`),
/// a drag (`0x89E7D8`, `0x890108`), no laps (`0x89E7B4`) and the race's
/// laps (`0x89E7BC`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Kind {
    pub drift: bool,
    pub drag: bool,
    pub no_laps: bool,
    pub laps: u32,
}

/// `0x4E9C00`: the general rows for the race's kind.
pub fn rows(kind: Kind) -> Vec<Stat> {
    use Stat::*;
    if kind.drift {
        vec![Score, BestDrift, LongestDrift, TopSpeed, AverageSpeed]
    } else if kind.drag {
        vec![
            FinishTime,
            TimeBehind,
            TopSpeed,
            AverageSpeed,
            PerfectShifts,
        ]
    } else if kind.no_laps {
        vec![FinishTime, TimeBehind, TopSpeed, AverageSpeed]
    } else {
        vec![
            FinishTime,
            TimeBehind,
            TopSpeed,
            AverageSpeed,
            BestLap,
            LapsLed,
        ]
    }
}

/// `0x4E9C00`'s lap branch: the laps page `page` shows, ten to a page;
/// none in a drag or a race with no laps.
pub fn lap_range(kind: Kind, page: u32) -> Vec<u32> {
    if kind.drag || kind.no_laps {
        return Vec::new();
    }
    let first = if kind.laps > LAPS_A_PAGE && page > 0 {
        LAPS_A_PAGE + 1
    } else {
        1
    };
    let last = if first == 1 {
        kind.laps.min(LAPS_A_PAGE)
    } else {
        kind.laps
    };
    (first..=last).collect()
}

/// `0x4F3DE0`: the racer left or right of `index` of `count`, no wrap.
pub fn navigate(count: usize, index: usize, right: bool) -> usize {
    if right {
        (index + 1).min(count.saturating_sub(1))
    } else {
        index.saturating_sub(1)
    }
}

/// `0x4A4480`: whether each arrow shows (none on the downhill drifts, tracks
/// 4174 to 4179; the right one alone with a single racer, as the native's
/// first branch leaves it) and the scripts a press runs: the side pressed
/// blinks where it can go on, hides where it cannot; the other stands.
pub fn arrows(count: usize, index: usize, track: u32, pressed_right: bool) -> ArrowState {
    if (4174..=4179).contains(&track) {
        return ArrowState::default();
    }
    let left = index > 0;
    let right = count == 1 || index + 1 < count;
    let (left_script, right_script) = if pressed_right {
        ("STATIC", if index + 1 < count { "BLINK" } else { "HIDE" })
    } else {
        (if left { "BLINK" } else { "HIDE" }, "STATIC")
    };
    ArrowState {
        left,
        right,
        scripts: Some((left_script, right_script)),
    }
}

/// The arrows' state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ArrowState {
    pub left: bool,
    pub right: bool,
    pub scripts: Option<(&'static str, &'static str)>,
}

/// `0x6016A0`'s top speed: nothing until the race runs (`C424 > 2`); a
/// human's the greater of the old and the speed; another's candidate the
/// least of the speed, `virtual74 / max(scale, 1)` and the cap, kept only
/// within 0 to 1000.
#[allow(clippy::too_many_arguments)]
pub fn top_speed(
    mode: u32,
    human: bool,
    speed: f32,
    scale: f32,
    old: f32,
    virtual74: f32,
    cap: f32,
) -> f32 {
    if mode <= 2 {
        return old;
    }
    if human {
        return old.max(speed);
    }
    let candidate = speed.abs().min(virtual74 / scale.max(1.0)).min(cap);
    if (0.0..=TOP_BAND).contains(&candidate) {
        old.max(candidate)
    } else {
        old
    }
}

/// The average (`S+4`, `0x5F75AA`): the path over the race's clock since
/// the go (`0x890118+0x14`, ticks), the old value while the clock is not
/// positive.
pub fn average_speed(ticks: i32, distance: f32, old: f32) -> f32 {
    let seconds = (ticks as f32) * TICK;
    if seconds > 0.0 {
        distance / seconds
    } else {
        old
    }
}

/// The shift counters (`S+0x18` total, `S+0x1C` perfect, `S+0x2C` the last
/// gear, 1 at the start: `0x5EDE10` at `0x5EDE2E`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shifts {
    pub total: u32,
    pub perfect: u32,
    pub last: i32,
}

impl Default for Shifts {
    fn default() -> Self {
        Shifts {
            total: 0,
            perfect: 0,
            last: 1,
        }
    }
}

impl Shifts {
    /// `0x5F7659`: a gear past the last one and not reverse counts (the
    /// car's `C+0x434`: 0 reverse, 1 neutral, 2 first, so reverse to
    /// neutral is one); with the full car model (`car+0x28` 1) and its
    /// transmission's last change over a quality of 0.5 (`T+0x68`, through
    /// `car+0x34` and `+0x4C`), a perfect one; any change is remembered.
    pub fn step(&mut self, current: i32, full: bool, quality: f32) {
        if current > self.last && current != 0 {
            self.total += 1;
            if full && quality > 0.5 {
                self.perfect += 1;
            }
        }
        self.last = current;
    }
}

/// `0x5161EE` to `0x516236`: a drag's racer finished by projection
/// (`P+0x19C`) keeps as its top speed its cap (`0x5B5930` on its car) less
/// a draw in `[0, 1)` (`0x43C1F0(1)`) of a twentieth of it.
pub fn projected_top(cap: f32, draw: f64) -> f32 {
    let cap = f64::from(cap);
    (cap - draw * cap * f64::from(DRAG_SPREAD)) as f32
}

/// A drift's fields in the record (`0x51602C` to `0x516058`): the score as
/// it stands (`R+0x21C`), the best drift in whole points (`R+0x214`,
/// truncated), the longest drift's seconds (`R+0x218`).
pub fn drift_snapshot(score: f32, best: f32, longest: f32) -> (f32, i64, f32) {
    (score, best as i64, longest)
}

/// One racer's frame as its counters read it (`0x607760` calling
/// `0x6016A0`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Sample {
    /// Its result is in (`P+0x10`): in a race nothing more is sampled
    /// (`0x607762`).
    pub finished: bool,
    /// The car's race state (`C+0x424`, the race's own `*0x890118`): 3 the
    /// countdown, 4 racing.
    pub stage: u32,
    /// The race's clock since the go, ticks (`0x890118+0x14`).
    pub clock: i32,
    /// The frame's seconds.
    pub dt: f32,
    /// Where its car stood as its update began (`C+0x510`, `0x5FBBE0`) and
    /// where it ended it (`C+0x60`).
    pub from: [f32; 3],
    pub to: [f32; 3],
    /// Its speed along its heading (`C+0x42C`) and its speed (`C+0x430`),
    /// m/s.
    pub forward: f32,
    pub speed: f32,
    /// A human's (`P+0x14`'s `+4` 1): its top speed the greater of the old
    /// and its speed.
    pub human: bool,
    /// Another's cap, `0x5B5930`'s top speed for its car.
    pub cap: f32,
    /// Its gear as the car keeps it (`C+0x434`: 0 reverse, 1 neutral, 2
    /// first).
    pub gear: i32,
    /// The full car model (`car+0x28` 1), whose changes can be perfect, and
    /// its transmission's last change's quality (`T+0x68`).
    pub full: bool,
    pub quality: f32,
}

/// What a racer's counters hold while it races: `0x6016A0`'s (`S`, made by
/// `0x5EDE10`) and its car's and participant's that they read.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tally {
    /// `S+0`, m/s.
    pub top: f32,
    /// `S+4`: the path over the race's seconds, m/s.
    pub average: f32,
    /// `C+0x410`: its speed over each frame's seconds while racing, the
    /// speeds within 0 to 1000 m/s, metres (a drag's burnout reads it,
    /// `test_panel`).
    pub distance: f32,
    /// `C+0x414`: the path its car drove while racing, metres.
    pub path: f32,
    pub shifts: Shifts,
    /// Each lap's ticks, in order.
    pub laps: Vec<i64>,
    /// `P+0x13C`: a drift's score in each lap, by the lap's number (slot 0
    /// is the original's own, never written).
    pub lap_points: [f32; LAP_SCORES],
    /// `P+0x190`: the drift's total at the last lap's end.
    pub lap_base: f32,
    /// `P+0x19C`: finished at the race's close, its time projected.
    pub projected: bool,
}

impl Tally {
    /// One frame: nothing once the racer has its result. While the race
    /// runs (state 4) the car's update adds its step to the path, `|to -
    /// from|` (`0x604879`, `0x43CE10`), and its speed over the frame to the
    /// distance (`0x604830`); then `0x5F7410` samples the top speed (past
    /// state 2, [`top_speed`]), the average ([`average_speed`] on the
    /// path, every frame, `0x5F75CE`) and the shifts ([`Shifts::step`]).
    /// Another's top speed is held under its cap; the mover's own bound
    /// (`virtual74` over `C+0x468`) is not read (ours: untraced).
    pub fn sample(&mut self, frame: &Sample) {
        if frame.finished {
            return;
        }
        if frame.stage == 4 {
            if (0.0..=TOP_BAND).contains(&frame.speed) {
                self.distance = (f64::from(frame.dt) * f64::from(frame.speed)
                    + f64::from(self.distance)) as f32;
            }
            let step: f64 = (0..3)
                .map(|k| {
                    let d = f64::from(frame.from[k]) - f64::from(frame.to[k]);
                    d * d
                })
                .sum();
            self.path = (step.sqrt() + f64::from(self.path)) as f32;
        }
        self.top = top_speed(
            frame.stage,
            frame.human,
            frame.forward,
            1.0,
            self.top,
            f32::MAX,
            frame.cap,
        );
        self.average = average_speed(frame.clock, self.path, self.average);
        self.shifts.step(frame.gear, frame.full, frame.quality);
    }

    /// `0x5F7A00`'s lap scores: the lap running's (`P+9`, the laps made,
    /// plus one, at most the race's, `0x890118+0xBE8`), or with a lap made
    /// this frame (`P+0x0D`) the lap made's, takes the greater of its score
    /// and `total` less the total at the last lap's end (`P+0x190`); a lap
    /// made starts the next from `total`. `0x606D78` takes one more at a
    /// result short of the race's laps.
    pub fn drift_lap(&mut self, total: f32, laps_done: u32, made: bool, race_laps: u32) {
        let lap = if made {
            laps_done
        } else {
            laps_done.saturating_add(1).min(race_laps)
        };
        if let Some(score) = self.lap_points.get_mut(lap as usize) {
            let points = total - self.lap_base;
            if points > *score {
                *score = points;
            }
        }
        if made {
            self.lap_base = total;
        }
    }

    /// The best lap's score (`0x4C9BE0`, the most of the scores, none under
    /// 0).
    pub fn best_lap_points(&self) -> f32 {
        self.lap_points
            .iter()
            .fold(0.0f32, |most, &points| most.max(points))
    }
}

/// A drift's lap score to read once the frame's scoring has run
/// (`0x5F7A00` after `0x56FD10`, both in `0x6016A0`, which `0x6076D0` runs
/// for every participant with no result before it gives any): the
/// participant (0 the player), its laps (`P+9`), whether this frame made
/// one (`P+0x0D`), whether a bank comes first, and the race's laps
/// (`0x89E7BC`, `race+0xBE8`). A bank is the last lap made's (`0x5F7B6F`,
/// `P+9` the race's laps) or a result's (`0x606D61`: the time-up's
/// `0x607C80`, the circuit finish's `0x608C48`, the close's `0x608CA0`).
/// A result's `made` is its frame's: `P+0x0D`, set at `0x5F7CFA` in the
/// update's `0x6016A0`, is cleared only at the next's start (`0x5F7C3B`), so
/// a result on the frame a lap is made reads that lap (`0x5F7BB8`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DriftLapDue {
    pub participant: usize,
    pub laps: u32,
    pub made: bool,
    pub bank: bool,
    pub race_laps: u32,
}

/// A drift's scorer as its lap scores read it (`drift_score::Drift`, its
/// impl beside it: this module is built without it): the bank
/// (`0x56D710`) and the total banked (`+0x2C`).
pub trait LapScorer {
    fn bank(&mut self);
    fn total(&self) -> f32;
}

/// A due once its frame is scored: the bank first when it has one, then
/// the lap's score ([`Tally::drift_lap`]). A result that is not a lap made
/// reads its lap only short of the race's laps (`0x606D78`): a last lap
/// made reads its own with the bank before it (`0x5F7A00`), and a result
/// at the race's laps has nothing left to read. A result on the frame a lap
/// is made reads the lap made again with the bank, and moves its base
/// (`0x5F7C03`); at the race's laps (the last lap's own read just before)
/// that read adds nothing.
pub fn settle(due: &DriftLapDue, score: &mut impl LapScorer, tally: &mut Tally) {
    if due.bank {
        score.bank();
    }
    if due.bank && !due.made && due.laps >= due.race_laps {
        return;
    }
    tally.drift_lap(score.total(), due.laps, due.made, due.race_laps);
}

/// The racers' dues (participant 1 on, its scorer `scorers[participant -
/// 1]`) settled in their order and taken from `dues`, the player's left;
/// `banked` hears each bank with the total before and after. The close
/// (`0x608CA0`) runs on what `0x6076D0` has settled: its time-up's and
/// finish's banks (`0x606CB0`) and its laps' reads (`0x5F7A00`) come
/// before the close reads a total or a lap's base.
pub fn settle_racers<S: LapScorer>(
    dues: &mut Vec<DriftLapDue>,
    scorers: &mut [Option<S>],
    tallies: &mut Vec<Tally>,
    mut banked: impl FnMut(&DriftLapDue, f32, f32),
) {
    for due in dues.iter().filter(|due| due.participant > 0) {
        let Some(score) = scorers
            .get_mut(due.participant - 1)
            .and_then(Option::as_mut)
        else {
            continue;
        };
        if tallies.len() <= due.participant {
            tallies.resize(due.participant + 1, Tally::default());
        }
        let before = score.total();
        settle(due, score, &mut tallies[due.participant]);
        if due.bank {
            banked(due, before, score.total());
        }
    }
    dues.retain(|due| due.participant == 0);
}

/// A speed in the player's units: the value and the units' key (units 1
/// kilometres, any other miles; `0x83AA1A`).
pub fn speed_display(mps: f32, kilometres: bool) -> (f32, u32) {
    if kilometres {
        (mps * KMH, KMH_KEY)
    } else {
        (mps * MPH, MPH_KEY)
    }
}

/// The longest drift's seconds as race ticks, `trunc(s 4000 + 0.5)`.
pub fn drift_ticks(seconds: f32) -> i64 {
    (seconds * 4000.0 + 0.5) as i64
}

/// `0x503360` (and a drift's `0x5033F0`): whether `a` stands before `b` on
/// a lap: a lap with no time last; else the lower cumulative time, a
/// drift's higher points; a tie keeps the order.
pub fn lap_before(drift: bool, a: LapEntry, b: LapEntry) -> bool {
    match (a.lap == 0, b.lap == 0) {
        (true, false) => false,
        (false, true) => true,
        _ => {
            if drift {
                a.cumulative >= b.cumulative
            } else {
                a.cumulative <= b.cumulative
            }
        }
    }
}

/// One racer's lap for the ranking: its time and the cumulative time (a
/// drift's cumulative points).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LapEntry {
    pub id: usize,
    pub lap: i64,
    pub cumulative: i64,
}

/// `0x541B40` for one lap: the racers in their order on it (a stable sort
/// by [`lap_before`]), each with its position; the first leads it.
pub fn rank_lap(drift: bool, entries: &[LapEntry]) -> Vec<(usize, u32)> {
    let mut order: Vec<LapEntry> = Vec::with_capacity(entries.len());
    for &entry in entries {
        // An insertion after every one it does not stand before: stable.
        let at = order
            .iter()
            .position(|&placed| !lap_before(drift, placed, entry))
            .unwrap_or(order.len());
        order.insert(at, entry);
    }
    order
        .iter()
        .enumerate()
        .map(|(rank, entry)| (entry.id, rank as u32 + 1))
        .collect()
}

/// One racer's record at the race's end (`0x515DB0`'s `0x224` bytes, the
/// fields the page reads).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Record {
    pub rank: u32,
    pub name: String,
    pub car: String,
    /// `+8`: its result (1 finished, 8 blown, 9 totaled, 11 time up...).
    pub result: u8,
    /// `+0xC`: its finish, race ticks.
    pub finish: i64,
    pub top: f32,
    pub average: f32,
    pub shifts: Shifts,
    pub best_lap: i64,
    pub laps: Vec<i64>,
    /// Its position at each lap's end.
    pub positions: Vec<u32>,
    pub laps_led: u32,
    pub score: f32,
    pub best_drift: i64,
    pub longest_drift: f32,
    pub local: bool,
}

impl Record {
    /// A racer's counters in its record (`0x515DB0`, `R+0x10C` to
    /// `R+0x13C` word for word): its result, its finish as `+0xC` keeps it
    /// ([`snapshot_finish`]), the best of its laps run or with none the
    /// finish as it stood (`0x515F29`, a knockout's too). The rank, the names, a drift's fields and a projected racer's
    /// top speed are the caller's.
    pub fn tallied(tally: &Tally, result: u8, finish: i64) -> Record {
        let best = tally.laps.iter().copied().filter(|&t| t > 0).min();
        Record {
            result,
            finish: snapshot_finish(result, finish),
            top: tally.top,
            average: tally.average,
            shifts: tally.shifts,
            best_lap: best.unwrap_or(finish),
            laps: tally.laps.clone(),
            ..Record::default()
        }
    }

    /// Its runlog line (ours): who, its result and finish, and the counters
    /// the page reads, speeds in m/s.
    pub fn log_line(&self) -> String {
        format!(
            "{} {} result {} finish {} top {:.2} average {:.2} shifts {}/{} longest {:.2}",
            self.rank,
            self.name,
            self.result,
            self.finish,
            self.top,
            self.average,
            self.shifts.perfect,
            self.shifts.total,
            self.longest_drift
        )
    }
}

/// `0x541B40` over every lap: each record's positions and laps led. The
/// positions are by the lap times (`0x503360`), a drift's too: the page's
/// lap rows read them (`+0xC8`, `0x4D73B0`). A drift's second pass on the
/// points (`0x5033F0`, into `+0x1E8`, counting its laps led again) is not
/// kept: no row shows either. Each lap's head leads it, whatever its time.
/// The list is built once in record order (`0x541B9B`-`0x541BF1`) and
/// sorted in place on every lap (`0x541C1B`), so racers tied on a lap (two
/// laps not run, `0x503360` keeping their order) stand as they stood on the
/// lap before.
pub fn rank_laps(records: &mut [Record], laps: u32) {
    for record in records.iter_mut() {
        record.positions.clear();
        record.laps_led = 0;
    }
    let mut order: Vec<usize> = (0..records.len()).collect();
    for lap in 0..laps.min(21) as usize {
        let entries: Vec<LapEntry> = order
            .iter()
            .map(|&id| {
                let record = &records[id];
                let time = record.laps.get(lap).copied().unwrap_or(0);
                let cumulative = if time == 0 {
                    0
                } else {
                    record.laps.iter().take(lap + 1).sum()
                };
                LapEntry {
                    id,
                    lap: time,
                    cumulative,
                }
            })
            .collect();
        let ranked = rank_lap(false, &entries);
        for (place, &(id, rank)) in ranked.iter().enumerate() {
            if let Some(record) = records.get_mut(id) {
                record.positions.push(rank);
                if place == 0 {
                    record.laps_led += 1;
                }
            }
        }
        order = ranked.into_iter().map(|(id, _)| id).collect();
    }
}

/// A drag test run's Race Stats (opened from N78's TEST RUN table,
/// `0x4E9ADC`): the drag's rows (`0x89E7D8`, its setup's no laps
/// `0x89E7B4` and `laps`, `0x89E7BC`) over one record, the player's, first
/// and alone (item 179: every test run is the player alone), its result
/// and finish as the snapshot keeps them.
pub fn drag_test_run(
    name: &str,
    car: &str,
    tally: &Tally,
    result: u8,
    finish: i64,
    laps: u32,
) -> (Kind, Vec<Record>) {
    let kind = Kind {
        drift: false,
        drag: true,
        no_laps: true,
        laps: laps.max(1),
    };
    let mut records = vec![Record {
        rank: 1,
        name: name.to_string(),
        car: car.to_string(),
        local: true,
        ..Record::tallied(tally, result, finish)
    }];
    rank_laps(&mut records, kind.laps);
    (kind, records)
}

/// The finish a record keeps (`+0xC`): `0x516104` zeroes a knocked-out
/// racer's (result 3).
pub fn snapshot_finish(result: u8, finish: i64) -> i64 {
    if result == 3 {
        0
    } else {
        finish
    }
}

/// A status row's key for a result with no time (`0x4A4380`): blown,
/// totaled, knocked out, time up, disconnected, else did not finish.
pub fn status_key(result: u8) -> Option<u32> {
    match result {
        1 => None,
        3 => Some(0x5D82_DBA2),
        8 => Some(0x01E6_6364),
        9 => Some(0xB7B7_5185),
        11 => Some(0x1CE1_29E0),
        12 => Some(0xA7DB_717F),
        _ => Some(0xD429_3449),
    }
}

/// The winner's own time behind, "--:--.--" (`0x4A43D8`).
pub const WINNER_BEHIND: u32 = 0x61C9_B7A2;

/// `%$d` (`0x78F744`): an integer with its thousands grouped.
fn grouped(value: i64) -> String {
    let digits = money(u32::try_from(value.unsigned_abs()).unwrap_or(u32::MAX));
    if value < 0 {
        format!("-{digits}")
    } else {
        digits
    }
}

/// One row's value for `record`: `winner` the first record's finish and
/// `winner_is` whether this is that record (`0x85036C`), for the time
/// behind; `laps` the race's (`0x89E7BC`), for the laps led. The speeds'
/// units are read by `0x4FFA80` (`0x4BFA75`), the default string where a
/// file lacks them; a status word is a label (`0x4A443B`, `0x50C900`),
/// `None` where a file lacks it, which leaves the package's own text.
pub fn value(
    stat: Stat,
    record: &Record,
    winner: i64,
    winner_is: bool,
    laps: u32,
    kilometres: bool,
    strings: &Strings,
) -> Option<String> {
    // `%$3.1f %s` (`0x7951F0`).
    let speed = |mps: f32| {
        let (value, key) = speed_display(mps, kilometres);
        format!("{value:.1} {}", strings.resolve(key))
    };
    Some(match stat {
        // `0x4BF9E0`: the finish as the record holds it, no status word. A
        // racer out of the race was never given one: `0x606CB0` writes it
        // at the finish and for results 4 to 7, and `0x516104` zeroes
        // result 3's, so it reads 0.00.
        Stat::FinishTime => time_text(record.finish, 0),
        // `0x4A4380`: the status word for any result but a finish.
        Stat::TimeBehind => match status_key(record.result) {
            Some(key) => return strings.get(key).map(str::to_string),
            // The winner's a label too (`0x4A43D8`).
            None if winner_is => return strings.get(WINNER_BEHIND).map(str::to_string),
            None => time_text(record.finish - winner, 2),
        },
        Stat::TopSpeed => speed(record.top),
        Stat::AverageSpeed => speed(record.average),
        // `%$d/%$d` (`0x78F770`): the perfect ones over all.
        Stat::PerfectShifts => format!(
            "{}/{}",
            grouped(i64::from(record.shifts.perfect)),
            grouped(i64::from(record.shifts.total))
        ),
        Stat::BestLap => time_text(record.best_lap, 0),
        // `%d/%d` (`0x795300`) over the race's laps, run or not.
        Stat::LapsLed => format!("{}/{laps}", record.laps_led),
        Stat::Score => grouped(record.score.trunc() as i64),
        Stat::BestDrift => grouped(record.best_drift),
        Stat::LongestDrift => time_text(drift_ticks(record.longest_drift), 0),
    })
}

/// The page's changes for racer `index` of `records` (by rank), the lap
/// page `page`, the rows placed in `package`'s boxes ([`layout`]).
#[allow(clippy::too_many_arguments)]
pub fn changes(
    package: &Package,
    records: &[Record],
    index: usize,
    kind: Kind,
    page: u32,
    track: u32,
    pressed_right: bool,
    kilometres: bool,
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    // The templates rest hidden (their `INIT` chains to `HIDDEN`), so they
    // draw nothing; the list's scrollbar handle is the constructor's to
    // hide (`0x552A42`).
    changes.object("SCROLLBAR_HANDLE").hidden = Some(true);
    let Some(record) = records.get(index) else {
        return changes;
    };
    // `%2d   %s - %s` (`0x797B6C`), printed by `0x537B80`: cut at the
    // object's buffer, the package's 27 (26 characters), so a long name
    // keeps itself and loses the car's end.
    changes.object("RACER_DATA").text = Some(crate::feng::printed(
        package
            .named("RACER_DATA")
            .first()
            .map(|&at| &package.objects[at]),
        &format!("{:2}   {} - {}", record.rank, record.name, record.car),
    ));
    let layout = layout(package);
    let winner = records.first().map_or(0, |first| first.finish);
    let stats = rows(kind);
    for n in 1..=ROWS {
        let shown = stats.get(n - 1);
        let (name_at, value_at) = general_row(&layout, n - 1);
        let name = changes.object(&format!("OPTION_NAME_{n}"));
        name.hidden = Some(shown.is_none());
        if let Some(stat) = shown {
            // A label (`0x50C900`, `0x4BF9EF` ..): the package's own text
            // where a file lacks it.
            name.text = strings.get(stat.label()).map(str::to_string);
            name.position = Some(name_at);
        }
        let data = changes.object(&format!("OPTION_DATA_{n}"));
        data.hidden = Some(shown.is_none());
        if let Some(&stat) = shown {
            if let Some(text) = value(
                stat,
                record,
                winner,
                index == 0,
                kind.laps,
                kilometres,
                strings,
            ) {
                data.text = Some(text);
            }
            data.position = Some(value_at);
        }
    }
    // The laps (`0x4D73B0`): `%d   %s` (`0x795128`, the lap and its time)
    // and `%d` (`0x7845D4`, the place on it).
    let laps = lap_range(kind, page);
    for n in 1..=LAPS_A_PAGE as usize {
        let lap = laps.get(n - 1).copied();
        let (time_at, position_at) = lap_row(&layout, n - 1);
        let time = changes.object(&format!("TIME_DATA_{n}"));
        time.hidden = Some(lap.is_none());
        if let Some(lap) = lap {
            let ticks = record.laps.get(lap as usize - 1).copied().unwrap_or(0);
            time.text = Some(format!("{lap}   {}", time_text(ticks, 0)));
            time.position = Some(time_at);
        }
        let position = changes.object(&format!("POSITION_DATA_{n}"));
        position.hidden = Some(lap.is_none());
        if let Some(lap) = lap {
            let place = record.positions.get(lap as usize - 1).copied().unwrap_or(0);
            position.text = Some(format!("{place}"));
            position.position = Some(position_at);
        }
    }
    // No lap rows in a drag or a race with no laps, nor their heads
    // (`0x4E9CE9` to `0x4E9D18`).
    for head in ["HEAD_TEXT_2", "HEAD_TEXT_3"] {
        changes.object(head).hidden = Some(kind.drag || kind.no_laps);
    }
    // The arrows last: `0x552780` hid them with the handle, `0x4A4480`
    // sets them. The PC's mouse presses them as LEFT and RIGHT
    // (`0x4FBE20`).
    crate::fe_touch::lay_out_arrows(package, &[LEFT_ARROW], &[RIGHT_ARROW]);
    let state = arrows(records.len(), index, track, pressed_right);
    for (hash, shown, script) in [
        (LEFT_ARROW, state.left, state.scripts.map(|s| s.0)),
        (RIGHT_ARROW, state.right, state.scripts.map(|s| s.1)),
    ] {
        let arrow = changes.by_hash.entry(hash).or_default();
        arrow.hidden = Some(!shown);
        if let Some(script) = script {
            arrow.script = Some((feng_hash(script), 0.0));
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::spec_json::Json;

    fn kind(i: &Json) -> Kind {
        Kind {
            drift: i.get("drift").is_some_and(|v| v.bool()),
            drag: i.at("drag").bool(),
            no_laps: i.at("no_laps").bool(),
            laps: i.get("total").map_or(3, |v| v.i64() as u32),
        }
    }

    /// A racing frame a quarter second long, `clock` ticks since the go,
    /// the car from `x` to `x + step` along X.
    fn racing(clock: i32, x: f32, step: f32) -> Sample {
        Sample {
            stage: 4,
            clock,
            dt: 0.25,
            from: [x, 0.0, 0.0],
            to: [x + step, 0.0, 0.0],
            forward: step * 4.0,
            speed: step * 4.0,
            human: true,
            gear: 3,
            full: true,
            ..Sample::default()
        }
    }

    /// The path, the average and the result (N33's `0x5F7410`, `0x604879`):
    /// the average is the path over the clock, every frame; it freezes at
    /// the result, so a totaled car keeps its own; a speed spike moves the
    /// top speed, never the path; nothing counts before the go.
    #[test]
    fn the_average_is_the_path_over_the_clock() {
        let mut tally = Tally::default();
        // The countdown: the car rolls, nothing is driven yet.
        let mut held = racing(0, 0.0, 2.0);
        held.stage = 3;
        tally.sample(&held);
        assert_eq!((tally.path, tally.distance, tally.average), (0.0, 0.0, 0.0));
        // Forty frames of 2.5 m: 100 m in 10 s.
        for k in 0..40 {
            tally.sample(&racing((k + 1) * 1000, k as f32 * 2.5, 2.5));
        }
        assert!((tally.path - 100.0).abs() < 1e-3, "{}", tally.path);
        assert!((tally.average - 10.0).abs() < 1e-4, "{}", tally.average);
        assert!((tally.distance - 100.0).abs() < 1e-3, "{}", tally.distance);
        // Totaled here (result 9): the next frames change nothing, though
        // the race's clock runs on and the wreck slides.
        let frozen = tally.clone();
        let mut after = racing(60_000, 100.0, 7.0);
        after.finished = true;
        after.gear = 5;
        tally.sample(&after);
        assert_eq!(tally, frozen);
        let record = Record {
            result: 9,
            finish: snapshot_finish(9, 0),
            average: tally.average,
            ..Record::default()
        };
        assert_eq!(record.finish, 0);
        // The old reading, the path over the finish, gave a totaled car 0.
        assert_eq!(average_speed(record.finish as i32, tally.path, 0.0), 0.0);
        assert!((record.average - 10.0).abs() < 1e-4);
        // A spike of 900 m/s over a 3 m step: the top speed takes it, the
        // path takes the step.
        let mut spike = racing(41_000, 100.0, 3.0);
        spike.forward = 900.0;
        spike.speed = 900.0;
        let mut spiked = frozen.clone();
        spiked.sample(&spike);
        assert_eq!(spiked.top, 900.0);
        assert!((spiked.path - 103.0).abs() < 1e-3, "{}", spiked.path);
        // The distance takes no speed over 1000 (`0x784550`); the path, the
        // step in all three axes.
        let mut wild = racing(42_000, 0.0, 0.0);
        wild.to = [3.0, 0.0, 4.0];
        wild.speed = 5000.0;
        let mut flying = frozen.clone();
        flying.sample(&wild);
        assert_eq!(flying.distance, frozen.distance);
        assert!((flying.path - 105.0).abs() < 1e-3, "{}", flying.path);
        // The clock not yet positive keeps the old average.
        let mut early = Tally {
            average: 3.0,
            ..Tally::default()
        };
        early.sample(&racing(0, 0.0, 1.0));
        assert_eq!(early.average, 3.0);
    }

    /// The shifts (`0x5F7659`) from the counters' start in neutral
    /// (`0x5EDE2E`): reverse, neutral, first, second, third, back to second
    /// and third again is five, the step out of reverse one of them; from
    /// neutral, four. The full car model at a quality over 0.5 makes each
    /// perfect; another model never.
    #[test]
    fn the_shifts_count_as_the_original() {
        let run = |gears: &[i32], full: bool| {
            let mut tally = Tally::default();
            assert_eq!(tally.shifts.last, 1);
            for (k, &gear) in gears.iter().enumerate() {
                let mut frame = racing(k as i32 * 1000, 0.0, 0.0);
                frame.gear = gear;
                frame.full = full;
                frame.quality = 0.9;
                tally.sample(&frame);
            }
            tally.shifts
        };
        let from_reverse = run(&[0, 1, 2, 3, 4, 3, 4], true);
        assert_eq!((from_reverse.total, from_reverse.perfect), (5, 5));
        assert_eq!(from_reverse.last, 4);
        let from_neutral = run(&[1, 2, 3, 4, 3, 4], true);
        assert_eq!((from_neutral.total, from_neutral.perfect), (4, 4));
        // A racer on the mellow mover (first is 2), its gear held a frame.
        let racer = run(&[2, 2, 3, 4, 4, 5], false);
        assert_eq!((racer.total, racer.perfect), (4, 0));
        // A quality of 0.5 is not over it.
        let mut shifts = Shifts::default();
        shifts.step(2, true, 0.5);
        assert_eq!((shifts.total, shifts.perfect), (1, 0));
    }

    /// Another racer's top speed (`0x5F7461`): held under its car's top
    /// speed, so a car falling through the world (run 0176's) keeps a sane
    /// one; reversing counts its speed's size.
    #[test]
    fn a_racers_top_speed_keeps_under_its_cap() {
        let mut tally = Tally::default();
        let mut frame = racing(1000, 0.0, 1.0);
        frame.human = false;
        frame.cap = 70.0;
        frame.forward = 55.0;
        tally.sample(&frame);
        assert_eq!(tally.top, 55.0);
        frame.forward = -480.0;
        tally.sample(&frame);
        assert_eq!(tally.top, 70.0);
        frame.forward = 1.0e9;
        tally.sample(&frame);
        assert_eq!(tally.top, 70.0);
        // A human's is its speed along its heading, reversing never.
        let mut human = Tally::default();
        let mut back = racing(1000, 0.0, 1.0);
        back.forward = -30.0;
        human.sample(&back);
        assert_eq!(human.top, 0.0);
    }

    /// A drift's lap scores (`0x5F7A00`): the lap running's score the most
    /// of the total less the last lap's end, the lap made's last; a result
    /// short of the race's laps scores its lap so far (`0x606D78`); the
    /// best lap's is the most.
    #[test]
    fn a_drifts_laps_score_their_own_points() {
        let mut tally = Tally::default();
        for total in [0.0, 40.0, 100.0] {
            tally.drift_lap(total, 0, false, 3);
        }
        tally.drift_lap(120.0, 1, true, 3);
        for total in [120.0, 130.0, 150.0] {
            tally.drift_lap(total, 1, false, 3);
        }
        tally.drift_lap(150.0, 2, true, 3);
        assert_eq!(tally.lap_points[..4], [0.0, 120.0, 30.0, 0.0]);
        assert_eq!(tally.lap_base, 150.0);
        // Time up on the third lap: its points so far.
        tally.drift_lap(190.0, 2, false, 3);
        assert_eq!(tally.lap_points[3], 40.0);
        assert_eq!(tally.best_lap_points(), 120.0);
        // Past the race's laps the last lap takes it; past 20 nothing.
        let mut long = Tally::default();
        long.drift_lap(10.0, 7, false, 3);
        assert_eq!(long.lap_points[3], 10.0);
        long.drift_lap(10.0, 30, true, 40);
        assert_eq!(long.best_lap_points(), 10.0);
        assert_eq!(long.lap_base, 10.0);
    }

    /// A scorer for [`settle`]: its banked total and the drift running,
    /// which a bank adds (`0x56D710`).
    #[derive(Clone, Copy, Debug, Default)]
    struct Scorer {
        banked: f32,
        running: f32,
        banks: u32,
    }

    impl LapScorer for Scorer {
        fn bank(&mut self) {
            self.banked += std::mem::take(&mut self.running);
            self.banks += 1;
        }
        fn total(&self) -> f32 {
            self.banked
        }
    }

    fn due(laps: u32, made: bool, bank: bool) -> DriftLapDue {
        DriftLapDue {
            participant: 0,
            laps,
            made,
            bank,
            race_laps: 3,
        }
    }

    /// A result's frame (`0x6016A0` before `0x606CB0`): the frame adds to
    /// the drift running, the result banks it, and the lap's read sees both
    /// the lap's banked points and the frame's.
    #[test]
    fn a_result_banks_after_its_frame_and_reads_its_lap() {
        let mut tally = Tally::default();
        tally.drift_lap(30.0, 1, true, 3);
        // 10 banked in lap 2, then the result's frame: a slide of 25 running.
        let mut score = Scorer {
            banked: 40.0,
            ..Scorer::default()
        };
        score.running += 25.0;
        let mut unbanked = tally.clone();
        settle(&due(1, false, false), &mut score.clone(), &mut unbanked);
        assert_eq!(unbanked.lap_points[2], 10.0);
        settle(&due(1, false, true), &mut score, &mut tally);
        assert_eq!(score.banks, 1);
        assert_eq!(score.total(), 65.0);
        assert_eq!(tally.lap_points[..3], [0.0, 30.0, 35.0]);
        assert_eq!(tally.lap_base, 30.0);
    }

    /// The time-up's result (`0x607C80`, `0x606D78`): on lap 2 of 3 its
    /// lap is read; with the race's laps made it banks and reads nothing.
    #[test]
    fn a_time_up_reads_the_lap_short_of_the_race() {
        let mut tally = Tally::default();
        tally.drift_lap(20.0, 1, true, 3);
        let mut score = Scorer {
            banked: 20.0,
            running: 15.0,
            ..Scorer::default()
        };
        settle(&due(1, false, true), &mut score, &mut tally);
        assert_eq!(tally.lap_points[2], 15.0);
        let mut done = Tally::default();
        done.drift_lap(50.0, 3, true, 3);
        let before = done.clone();
        let mut score = Scorer {
            banked: 50.0,
            running: 5.0,
            ..Scorer::default()
        };
        settle(&due(3, false, true), &mut score, &mut done);
        assert_eq!(score.banks, 1);
        assert_eq!(score.total(), 55.0);
        assert_eq!(done, before);
    }

    /// The last lap made (`0x5F7A00` with `P+9` the race's laps): the bank
    /// before the read, so the slide held over the line is the lap's; a lap
    /// made short of the last reads without one.
    #[test]
    fn a_last_lap_made_banks_before_its_read() {
        let mut tally = Tally::default();
        tally.drift_lap(50.0, 2, true, 3);
        let mut score = Scorer {
            banked: 70.0,
            running: 20.0,
            ..Scorer::default()
        };
        let mut unbanked = tally.clone();
        settle(&due(3, true, false), &mut score.clone(), &mut unbanked);
        assert_eq!(unbanked.lap_points[3], 20.0);
        settle(&due(3, true, true), &mut score, &mut tally);
        assert_eq!(tally.lap_points[3], 40.0);
        assert_eq!(tally.lap_base, 90.0);
        // Two dues on the finish frame (the lap running's, then the lap
        // made's): the greater stands, the lap's whole.
        let mut twice = Tally::default();
        twice.drift_lap(50.0, 2, true, 3);
        let mut score = Scorer {
            banked: 70.0,
            running: 20.0,
            ..Scorer::default()
        };
        settle(&due(2, false, false), &mut score, &mut twice);
        settle(&due(3, true, true), &mut score, &mut twice);
        assert_eq!(twice.lap_points[3], 40.0);
    }

    /// The time-up on the frame a lap short of the last is made
    /// (`P+0x0D` still set at `0x606D86`'s `0x5F7A00`): the bank is read
    /// into the lap made, the greater of its own and the lap's, and moves
    /// the base; the next lap is not touched.
    #[test]
    fn a_time_up_on_a_lap_made_reads_the_lap_made() {
        let mut tally = Tally::default();
        tally.drift_lap(20.0, 1, true, 3);
        let mut score = Scorer {
            banked: 35.0,
            running: 20.0,
            ..Scorer::default()
        };
        settle(&due(2, true, false), &mut score, &mut tally);
        assert_eq!(tally.lap_points[2], 15.0);
        settle(&due(2, true, true), &mut score, &mut tally);
        assert_eq!(score.total(), 55.0);
        assert_eq!(tally.lap_points[..4], [0.0, 20.0, 20.0, 0.0]);
        assert_eq!(tally.lap_base, 55.0);
    }

    /// The close's frame (`0x608CA0` after `0x6076D0`): the racers' dues
    /// pushed that frame settle first, in their order, the player's left;
    /// a lap made there moves the base before the close's bank reads the
    /// next lap, and a time-up's bank is in the total the close reads.
    #[test]
    fn the_racers_dues_settle_before_the_close() {
        let racer = |participant, laps, made, bank| DriftLapDue {
            participant,
            ..due(laps, made, bank)
        };
        let mut dues = vec![
            due(1, false, false),
            racer(1, 2, true, false),
            racer(2, 1, false, false),
            racer(2, 1, false, true),
        ];
        let mut scorers = [
            Some(Scorer {
                banked: 35.0,
                running: 6.0,
                ..Scorer::default()
            }),
            Some(Scorer {
                banked: 10.0,
                running: 4.0,
                ..Scorer::default()
            }),
        ];
        let mut tallies = vec![Tally::default(); 2];
        tallies[1].drift_lap(20.0, 1, true, 3);
        let mut banks = Vec::new();
        settle_racers(
            &mut dues,
            &mut scorers,
            &mut tallies,
            |due, before, total| {
                banks.push((due.participant, before, total));
            },
        );
        assert_eq!(dues, [due(1, false, false)]);
        assert_eq!(banks, [(2, 10.0, 14.0)]);
        assert_eq!(tallies.len(), 3);
        assert_eq!(tallies[2].lap_points[2], 14.0);
        assert_eq!(tallies[1].lap_points[2], 15.0);
        assert_eq!(tallies[1].lap_base, 35.0);
        // Racer 1 still running: the close's bank and its read short.
        let close = racer(1, 2, false, true);
        settle(&close, scorers[0].as_mut().unwrap(), &mut tallies[1]);
        assert_eq!(tallies[1].lap_points[..4], [0.0, 20.0, 15.0, 6.0]);
    }

    /// The labels are the language file's.
    #[test]
    fn the_rows_labels_are_the_originals() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = Strings::parse(&english);
        assert_eq!(strings.get(Stat::TopSpeed.label()), Some("TOP SPEED:"));
        assert_eq!(
            strings.get(Stat::LongestDrift.label()),
            Some("LONGEST DRIFT:")
        );
        assert_eq!(strings.get(0x1CE1_29E0), Some("Timeup"));
    }

    /// Three racers' records for `kind`: the winner, a second and a racer
    /// totaled on the second lap, by rank (a drift's by its points: the
    /// winner the slowest on the first lap).
    fn sample(kind: Kind) -> Vec<Record> {
        let laps = |times: &[i64]| {
            if kind.drag || kind.no_laps {
                Vec::new()
            } else {
                times.to_vec()
            }
        };
        let mut records = vec![
            Record {
                rank: 1,
                name: "Player".to_string(),
                car: "240SX".to_string(),
                result: 1,
                finish: 270_040,
                top: 61.2,
                average: 38.4,
                shifts: Shifts {
                    total: 14,
                    perfect: 9,
                    last: 4,
                },
                best_lap: 88_000,
                laps: laps(&[92_040, 88_000, 90_000]),
                score: 12_345.9,
                best_drift: 4_210,
                longest_drift: 6.25,
                local: true,
                ..Record::default()
            },
            Record {
                rank: 2,
                name: "Racer".to_string(),
                car: "RX-8".to_string(),
                result: 1,
                finish: 283_040,
                top: 58.0,
                average: 36.1,
                best_lap: 86_000,
                laps: laps(&[86_000, 98_040, 99_000]),
                score: 9_870.0,
                best_drift: 2_500,
                longest_drift: 4.0,
                ..Record::default()
            },
            Record {
                rank: 3,
                name: "Other".to_string(),
                car: "Golf".to_string(),
                result: 9,
                top: 40.0,
                laps: laps(&[84_000, 0, 0]),
                ..Record::default()
            },
        ];
        rank_laps(&mut records, kind.laps);
        records
    }

    const CIRCUIT: Kind = Kind {
        drift: false,
        drag: false,
        no_laps: false,
        laps: 3,
    };
    const SPRINT: Kind = Kind {
        drift: false,
        drag: false,
        no_laps: true,
        laps: 1,
    };
    const DRAG: Kind = Kind {
        drift: false,
        drag: true,
        no_laps: true,
        laps: 1,
    };
    const DRIFT: Kind = Kind {
        drift: true,
        drag: false,
        no_laps: false,
        laps: 3,
    };

    /// The page as `feng::quads` draws it for each kind (items 175 and
    /// 182): every shown row on the canvas, the rows a master's height
    /// apart, no template drawn, the laps' heads gone with the laps.
    #[test]
    fn the_rows_land_on_the_canvas() {
        let read = |name: &str| -> Option<Vec<u8>> {
            let raw = std::fs::read(format!("../nfsu2/{name}")).ok()?;
            Some(if raw.starts_with(b"JDLZ") {
                gizmo_nfs::compression::decompress(&raw).ok()?
            } else {
                raw
            })
        };
        let (Some(race), Some(globala), Some(english)) = (
            read("GLOBAL/InGameRace.bun"),
            read("GLOBAL/GLOBALA.BUN"),
            read("LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let package = crate::feng::packages(&race)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(PACKAGE))
            .map(|(_, body)| Package::parse(&body))
            .expect("the package");
        let strings = Strings::parse(&english);
        let mut fonts = crate::feng::fonts(&globala);
        for (hash, font) in crate::feng::fonts(&english) {
            fonts.entry(hash).or_insert(font);
        }
        let only = |name: &str| {
            let found = package.named(name);
            assert_eq!(found.len(), 1, "{name}");
            found[0]
        };
        // The justifications the placing reads (`0x52D800`, `0x4A4300`).
        for (name, justification) in [
            ("OPTION_NAME_1", 0),
            ("OPTION_DATA_1", 2),
            ("TIME_DATA_1", 0),
            ("POSITION_DATA_1", 1),
        ] {
            assert_eq!(
                package.objects[only(name)].justification,
                justification,
                "{name}"
            );
        }
        // The masters' boxes, `n33_assets_spec.json`'s `init_fields`.
        let boxes = layout(&package);
        let rect = |left, top, width, height| Rect {
            left,
            top,
            width,
            height,
        };
        assert_eq!(boxes.title, rect(-46.0, -113.0, 188.0, 36.0));
        assert_eq!(boxes.data, rect(183.0, -113.0, 92.0, 32.0));
        assert_eq!(boxes.time, rect(-283.0, -89.0, 82.0, 26.0));
        assert_eq!(boxes.position, rect(-142.0, -89.0, 82.0, 26.0));
        for (label, kind) in [
            ("circuit", CIRCUIT),
            ("sprint", SPRINT),
            ("drag", DRAG),
            ("drift", DRIFT),
        ] {
            let records = sample(kind);
            for index in 0..records.len() {
                let changes = changes(
                    &package,
                    &records,
                    index,
                    kind,
                    0,
                    0,
                    index > 0,
                    false,
                    &strings,
                );
                let quads = crate::feng::quads(&package, &changes, &fonts, &strings);
                let drawn = |object: usize| quads.iter().filter(move |q| q.object == object);
                let shown = |name: &str| changes.by_hash[&feng_hash(name)].hidden == Some(false);
                let at = |name: &str| changes.by_hash[&feng_hash(name)].position.expect(name);
                let general = rows(kind).len();
                let lap_rows = lap_range(kind, 0).len();
                assert_eq!(lap_rows, if kind.no_laps { 0 } else { 3 }, "{label}");
                for (prefix, count, pitch) in [
                    ("OPTION_NAME_", general, boxes.title.height),
                    ("OPTION_DATA_", general, boxes.title.height),
                    ("TIME_DATA_", lap_rows, boxes.time.height),
                    ("POSITION_DATA_", lap_rows, boxes.position.height),
                ] {
                    for n in 1..=ROWS {
                        let name = format!("{prefix}{n}");
                        assert_eq!(shown(&name), n <= count, "{label} {name}");
                        if n > count {
                            assert_eq!(drawn(only(&name)).count(), 0, "{label} {name}");
                            continue;
                        }
                        let glyphs: Vec<_> = drawn(only(&name)).collect();
                        assert!(!glyphs.is_empty(), "{label} {name}");
                        for corner in glyphs.iter().flat_map(|q| q.corners) {
                            assert!(
                                (0.0..=640.0).contains(&corner[0])
                                    && (0.0..=480.0).contains(&corner[1]),
                                "{label} {name} at {corner:?}"
                            );
                        }
                        if n > 1 {
                            let step = at(&name)[1] - at(&format!("{prefix}{}", n - 1))[1];
                            assert_eq!(step, pitch, "{label} {name}");
                        }
                    }
                }
                for name in MASTERS.into_iter().chain(["SCROLLBAR_HANDLE"]) {
                    assert_eq!(drawn(only(name)).count(), 0, "{label} {name}");
                }
                for head in ["HEAD_TEXT_2", "HEAD_TEXT_3"] {
                    assert_eq!(
                        drawn(only(head)).count() > 0,
                        lap_rows > 0,
                        "{label} {head}"
                    );
                }
                let racer = drawn(only("RACER_DATA")).count();
                assert!(racer > 10, "{label}: {racer} glyphs of the racer's line");
            }
        }
        // The profile's name (`profile_name`, `0x5F41B0`'s 15 characters):
        // "Player", 15 characters and "No Profile" in the racer's line, a
        // race's record and a drag test run's, the line cut at the package's
        // buffer of 27 (`0x537B30`), the name whole, on the canvas.
        let racer_data = &package.objects[only("RACER_DATA")];
        assert_eq!(racer_data.buffer, 27);
        assert_eq!(racer_data.text.trim_end(), "01: Little Timmy - 240 SX");
        for (name, want) in [
            ("Player", " 1   Player - Mustang GT"),
            ("ABCDEFGHIJKLMNO", " 1   ABCDEFGHIJKLMNO - Mus"),
            ("No Profile", " 1   No Profile - Mustang "),
        ] {
            let name = crate::profile_name::race(name);
            let mut records = sample(CIRCUIT);
            records[0].name = name.to_string();
            records[0].car = "Mustang GT".to_string();
            let (kind, drag) = drag_test_run(name, "Mustang GT", &Tally::default(), 1, 52_340, 1);
            for (label, kind, records) in [("circuit", CIRCUIT, records), ("drag", kind, drag)] {
                let changes = changes(&package, &records, 0, kind, 0, 0, false, false, &strings);
                let text = changes.by_hash[&feng_hash("RACER_DATA")].text.clone();
                assert_eq!(text.as_deref(), Some(want), "{label}");
                assert!(want.contains(name));
                let quads = crate::feng::quads(&package, &changes, &fonts, &strings);
                let glyphs: Vec<_> = quads
                    .iter()
                    .filter(|q| q.object == only("RACER_DATA"))
                    .collect();
                assert!(glyphs.len() > 10, "{label} {name}");
                for corner in glyphs.iter().flat_map(|q| q.corners) {
                    assert!(
                        (0.0..=640.0).contains(&corner[0]) && (0.0..=480.0).contains(&corner[1]),
                        "{label} {name} at {corner:?}"
                    );
                }
            }
        }
    }

    /// Run 0196's Street X (D-Day's) on the race's one clock from the go:
    /// Mark over the line first, 46.03 s after the go though his own clock
    /// (from the restart, the countdown's 2.97 s in it) read 49.0; the
    /// player 4 s behind him at 50.34 s, 1.27 s to the line and 49.07 s
    /// from it. The player's time behind is +4.31, where the two clocks
    /// made it 0.07 s; the laps sum to the finish, lap 1 from the go.
    #[test]
    fn run_0196s_field_reads_its_time_behind() {
        use crate::race_board::{hundredths, race_ticks};
        use crate::test_track::{Event, Line, Mode, Race, Setup, Track};
        let strings = Strings::default();
        let mark = hundredths(race_ticks(49.0 - 2.97));
        assert_eq!(mark, 184_120);
        let track = Track {
            grid: vec![([0.0, -3.0, 0.0], std::f32::consts::FRAC_PI_2)],
            start: Line {
                point: [0.0, 0.0],
                forward: [0.0, 1.0],
                along: [1.0, 0.0],
                height: 0.0,
            },
            finish: None,
        };
        let setup = Setup {
            laps: 3,
            mode: Mode::StreetX,
            ..crate::test_track::setup(3)
        };
        let mut race = Race::new();
        race.go();
        let mut laps = Vec::new();
        let mut finish = None;
        for seconds in [1.27, 17.998_375, 15.884_834, 15.186_455] {
            race.tick(seconds);
            match race.moved(&setup, &track, [0.0, -1.0], [0.0, 1.0]) {
                Some(Event::Lap { ticks, .. }) => laps.push(i64::from(ticks)),
                Some(Event::Finished { ticks, .. }) => {
                    laps.push(i64::from(race.last_lap.unwrap()));
                    finish = Some(i64::from(ticks));
                }
                _ => {}
            }
        }
        assert_eq!(laps, [77_080, 63_520, 60_760]);
        assert_eq!(finish, Some(201_360));
        assert_eq!(laps.iter().sum::<i64>(), 201_360);
        let player = Record {
            rank: 2,
            result: 1,
            finish: 201_360,
            laps,
            ..Record::default()
        };
        let behind = value(
            Stat::TimeBehind,
            &player,
            i64::from(mark),
            false,
            3,
            false,
            &strings,
        );
        assert_eq!(behind.as_deref(), Some("+4.31"));
        // The two clocks the port kept until 2026-10-20: 0.07 s, its last
        // digit dropped for the sign under a second (`0x577240`).
        let before = Record {
            finish: 196_280,
            ..player.clone()
        };
        assert_eq!(
            value(
                Stat::TimeBehind,
                &before,
                196_000,
                false,
                3,
                false,
                &strings
            )
            .as_deref(),
            Some("+0.0")
        );
    }

    /// The rows' formats: the times, the time behind, the speeds, the
    /// grouped score and the laps led over the race's laps; a totaled
    /// racer's finish its zero (`0x4BF9E0`).
    #[test]
    fn the_values_print_as_the_original() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = Strings::parse(&english);
        let finish = |ticks: i64| Record {
            result: 1,
            finish: ticks,
            ..Record::default()
        };
        let at = |stat: Stat, record: &Record, kilometres: bool| {
            value(stat, record, 270_040, false, 3, kilometres, &strings).unwrap()
        };
        assert_eq!(at(Stat::FinishTime, &finish(0), false), "0.00");
        assert_eq!(at(Stat::FinishTime, &finish(10_000), false), " 2.50");
        assert_eq!(at(Stat::FinishTime, &finish(270_040), false), " 1:07.51");
        assert_eq!(at(Stat::TimeBehind, &finish(283_040), false), "+3.25");
        let fast = Record {
            top: 50.0,
            ..Record::default()
        };
        assert_eq!(at(Stat::TopSpeed, &fast, false), "111.8 mph");
        assert_eq!(at(Stat::TopSpeed, &fast, true), "180.0 km/h");
        let drifted = Record {
            score: 12_345.9,
            best_drift: 4_210,
            ..Record::default()
        };
        assert_eq!(at(Stat::Score, &drifted, false), "12,345");
        assert_eq!(at(Stat::BestDrift, &drifted, false), "4,210");
        let led = Record {
            laps_led: 1,
            laps: vec![90_000, 91_000],
            ..Record::default()
        };
        assert_eq!(at(Stat::LapsLed, &led, false), "1/3");
        let totaled = Record {
            result: 9,
            ..Record::default()
        };
        assert_eq!(at(Stat::FinishTime, &totaled, false), "0.00");
        // A knocked-out racer's finish is zeroed in the record (`0x516104`).
        assert_eq!(snapshot_finish(3, 270_040), 0);
        assert_eq!(snapshot_finish(1, 270_040), 270_040);
        assert_eq!(snapshot_finish(9, 0), 0);
        let winner = value(
            Stat::TimeBehind,
            &finish(270_040),
            270_040,
            true,
            3,
            false,
            &strings,
        );
        assert_eq!(winner.as_deref(), Some("--:--.--"));
        // The racer's line, three spaces after the rank (`0x797B6C`), and a
        // lap's, three after its number (`0x795128`).
        let records = sample(CIRCUIT);
        let line = changes(
            &Package::default(),
            &records,
            1,
            CIRCUIT,
            0,
            0,
            true,
            false,
            &strings,
        );
        let text = |name: &str| line.by_hash[&feng_hash(name)].text.clone();
        assert_eq!(text("RACER_DATA").as_deref(), Some(" 2   Racer - RX-8"));
        assert_eq!(text("TIME_DATA_2").as_deref(), Some("2   24.51"));
        assert_eq!(text("POSITION_DATA_2").as_deref(), Some("2"));
    }

    /// A drag test run's one record (N78's TEST RUN, item 179): the drag's
    /// five rows, the player first and alone with its counters word for
    /// word and the winner's time behind, no lap rows, the arrows a single
    /// racer's; a totaled run's status word in the time behind.
    #[test]
    fn a_drag_test_run_is_the_player_alone() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = Strings::parse(&english);
        let tally = Tally {
            top: 50.0,
            average: 31.25,
            shifts: Shifts {
                total: 4,
                perfect: 3,
                last: 6,
            },
            ..Tally::default()
        };
        let (kind, records) = drag_test_run("Player", "RX-8", &tally, 1, 52_340, 1);
        assert_eq!(kind, DRAG);
        assert_eq!(
            rows(kind),
            vec![
                Stat::FinishTime,
                Stat::TimeBehind,
                Stat::TopSpeed,
                Stat::AverageSpeed,
                Stat::PerfectShifts
            ]
        );
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(
            (record.rank, record.local, record.result, record.finish),
            (1, true, 1, 52_340)
        );
        assert_eq!(
            (record.top, record.average, record.shifts),
            (50.0, 31.25, tally.shifts)
        );
        assert_eq!(record.best_lap, 52_340, "no laps: the finish");
        let page = changes(
            &Package::default(),
            &records,
            0,
            kind,
            0,
            4709,
            false,
            false,
            &strings,
        );
        let text = |name: &str| page.by_hash[&feng_hash(name)].text.clone();
        let hidden = |name: &str| page.by_hash[&feng_hash(name)].hidden;
        assert_eq!(text("RACER_DATA").as_deref(), Some(" 1   Player - RX-8"));
        let average = format!("{:.1} mph", speed_display(31.25, false).0);
        for (n, want) in [
            (1, time_text(52_340, 0)),
            (2, "--:--.--".to_string()),
            (3, "111.8 mph".to_string()),
            (4, average),
            (5, "3/4".to_string()),
        ] {
            assert_eq!(hidden(&format!("OPTION_DATA_{n}")), Some(false));
            assert_eq!(text(&format!("OPTION_DATA_{n}")), Some(want), "row {n}");
        }
        assert_eq!(hidden("OPTION_NAME_6"), Some(true));
        assert_eq!(hidden("TIME_DATA_1"), Some(true));
        assert_eq!(hidden("HEAD_TEXT_2"), Some(true));
        let arrow = |hash: u32| &page.by_hash[&hash];
        assert_eq!(arrow(LEFT_ARROW).hidden, Some(true));
        assert_eq!(arrow(RIGHT_ARROW).hidden, Some(false));
        assert_eq!(arrow(LEFT_ARROW).script, Some((feng_hash("HIDE"), 0.0)));
        assert_eq!(arrow(RIGHT_ARROW).script, Some((feng_hash("STATIC"), 0.0)));
        // Totaled on the strip: no finish, the status word.
        let (_, totaled) = drag_test_run("Player", "RX-8", &tally, 9, 0, 1);
        assert_eq!(totaled[0].result, 9);
        assert_eq!(
            value(Stat::TimeBehind, &totaled[0], 0, true, 1, false, &strings).as_deref(),
            strings.get(0xB7B7_5185)
        );
        assert_eq!(
            value(Stat::FinishTime, &totaled[0], 0, true, 1, false, &strings).as_deref(),
            Some("0.00")
        );
    }

    /// A Lap KO's records (`race_knockout`): four over three laps, the
    /// fourth out with no lap made, the third with one, the second with
    /// two. A knocked-out racer keeps no finish (`0x516104`): its finish
    /// time reads 0.00 and its time behind Knocked Out (`0x4A4380`); its
    /// best lap is the best it ran, with none its finish as the knockout
    /// projected it (`0x515F29`'s `P+0x198`, which the zeroing leaves); a
    /// lap it did not run reads 0.00 and stands after every racer who ran
    /// it (`0x503360`).
    #[test]
    fn a_knocked_out_racers_page() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = Strings::parse(&english);
        let tally = |laps: &[i64]| Tally {
            top: 40.0,
            laps: laps.to_vec(),
            ..Tally::default()
        };
        let racer = |rank: u32, name: &str, laps: &[i64], result: u8, finish: i64| Record {
            rank,
            name: name.to_string(),
            car: "Golf".to_string(),
            local: rank == 1,
            ..Record::tallied(&tally(laps), result, finish)
        };
        let mut records = vec![
            racer(1, "Player", &[80_000, 79_000, 78_000], 1, 237_000),
            racer(2, "B", &[81_000, 82_000], 3, 240_120),
            racer(3, "C", &[84_000], 3, 250_000),
            racer(4, "D", &[], 3, 260_000),
        ];
        rank_laps(&mut records, CIRCUIT.laps);
        assert_eq!(
            records.iter().map(|r| r.finish).collect::<Vec<_>>(),
            [237_000, 0, 0, 0]
        );
        assert_eq!(
            records.iter().map(|r| r.best_lap).collect::<Vec<_>>(),
            [78_000, 81_000, 84_000, 260_000]
        );
        assert_eq!(
            records
                .iter()
                .map(|r| r.positions.clone())
                .collect::<Vec<_>>(),
            [vec![1, 1, 1], vec![2, 2, 2], vec![3, 3, 3], vec![4, 4, 4]]
        );
        assert_eq!(records[0].laps_led, 3);
        let page = |index: usize| {
            let changes = changes(
                &Package::default(),
                &records,
                index,
                CIRCUIT,
                0,
                0,
                true,
                false,
                &strings,
            );
            move |name: &str| changes.by_hash[&feng_hash(name)].text.clone().unwrap()
        };
        let second = page(1);
        assert_eq!(second("OPTION_DATA_1"), "0.00");
        assert_eq!(second("OPTION_DATA_2"), "Knocked Out");
        assert_eq!(second("OPTION_DATA_5"), "20.25");
        assert_eq!(second("TIME_DATA_3"), "3   0.00");
        assert_eq!(second("POSITION_DATA_3"), "2");
        let last = page(3);
        assert_eq!(last("RACER_DATA"), " 4   D - Golf");
        assert_eq!(last("OPTION_DATA_1"), "0.00");
        assert_eq!(last("OPTION_DATA_2"), "Knocked Out");
        assert_eq!(last("OPTION_DATA_5"), " 1:05.00");
        assert_eq!(last("OPTION_DATA_6"), "0/3");
        for lap in 1..=3 {
            assert_eq!(last(&format!("TIME_DATA_{lap}")), format!("{lap}   0.00"));
            assert_eq!(last(&format!("POSITION_DATA_{lap}")), "4");
        }
        // The winner's own time behind is the unset time's.
        assert_eq!(page(0)("OPTION_DATA_2"), "--:--.--");
    }

    /// A drift's laps rank by their times, the fastest first, as every
    /// race's (`0x503360`); each lap's head leads it, a lap no one ran
    /// too (`0x541B40`).
    #[test]
    fn a_drifts_laps_rank_by_time() {
        let records = sample(DRIFT);
        // The points' winner is the slowest on lap 1, the second on lap 2.
        assert_eq!(records[0].positions, vec![3, 1, 1]);
        assert_eq!(records[1].positions, vec![2, 2, 2]);
        // A lap of no time stands last.
        assert_eq!(records[2].positions, vec![1, 3, 3]);
        assert_eq!(
            records.iter().map(|r| r.laps_led).collect::<Vec<_>>(),
            vec![2, 0, 1]
        );
        let mut unrun = vec![
            Record {
                laps: vec![100_000],
                ..Record::default()
            },
            Record {
                laps: vec![90_000],
                ..Record::default()
            },
        ];
        // Lap 2 run by neither: a tie, kept in lap 1's order (the list
        // sorted in place, `0x541C1B`), so lap 1's head leads it too.
        rank_laps(&mut unrun, 2);
        assert_eq!(unrun[0].positions, vec![2, 2]);
        assert_eq!(unrun[1].positions, vec![1, 1]);
        assert_eq!(unrun[0].laps_led, 0);
        assert_eq!(unrun[1].laps_led, 2, "the unrun lap's head");
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// the page for each kind and racer draws differently only where the
    /// rest moves or hides as the PC's (the four templates hidden by their
    /// `Init`'s chain, no change of theirs) and the code does not show.
    #[test]
    fn the_page_draws_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let (Some((fonts, strings)), Some(package)) = (
            fonts_and_strings(),
            package("GLOBAL/InGameRace.bun", PACKAGE),
        ) else {
            return;
        };
        let mut failures = Vec::new();
        for kind in [CIRCUIT, SPRINT, DRAG, DRIFT] {
            let records = sample(kind);
            for index in 0..records.len() {
                let changes = changes(
                    &package,
                    &records,
                    index,
                    kind,
                    0,
                    0,
                    index > 0,
                    false,
                    &strings,
                );
                for name in MASTERS {
                    assert!(!changes.by_hash.contains_key(&feng_hash(name)), "{name}");
                }
                failures.extend(unexplained(&package, &changes, &fonts, &strings, &[]));
            }
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// The page's arrows under a finger, LEFT and RIGHT as the PC's mouse
    /// presses them (`0x4FBE20`): the first racer's page has no left one.
    #[test]
    fn the_arrows_take_their_taps() {
        use crate::fe_touch::{capture, key_at, take_frame, tap, Step};
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::pad_bindings::{CTRL_LEFT, CTRL_RIGHT};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let package = package("GLOBAL/InGameRace.bun", PACKAGE).expect(PACKAGE);
        let records = sample(SPRINT);
        assert!(records.len() > 2);
        let drawn = |index: usize| {
            let _ = take_frame();
            let changes = changes(
                &package, &records, index, SPRINT, 0, 0, false, false, &strings,
            );
            capture(
                &package,
                &crate::feng::quads(&package, &changes, &fonts, &strings),
            );
            take_frame()
        };
        let first = drawn(0);
        assert_eq!(key_at(&first, CTRL_LEFT), None, "{first:?}");
        let middle = drawn(1);
        for (rows, bits) in [
            (&first, CTRL_RIGHT),
            (&middle, CTRL_LEFT),
            (&middle, CTRL_RIGHT),
        ] {
            let at = key_at(rows, bits).expect("the arrow drawn");
            let (_, steps) = tap(rows, at).expect("a tap on it");
            assert_eq!(steps, vec![Step::Key(bits)]);
        }
    }
}
