//! A race's countdown and the race HUD's position, lap and time boxes
//! (`tools/research-races/RACES.md` R3, read by the research and
//! checked here against `SPEED2.EXE`; item 80).
//!
//! **The countdown** is the race's stage 3 (`0x5FC900`): 3, 2 and 1 an
//! interval each, the interval the race's `+0x0C` (`0x5FC730` writes 0.9 s;
//! an intro would set it from its own length, and this install ships none,
//! `GLOBAL/PRERACEANIM.LZC` and `speech/nisaudio.*` being absent). At its
//! end the race enters stage 4 and GO! stays up one interval more
//! (`0x5EEA40`, `0x6076D0`). Each number grows from its size to three times
//! it and fades by a quarter turn's cosine over its interval (`0x4AB5B0`).
//! Until stage 4 the player's car is held: the brake full and the gearbox
//! asked for neutral every frame (`0x41E37E`, `0x5EB8F0`), the throttle free;
//! at stage 4 it is asked for first (`0x407310`). The digits' object is
//! unnamed, `0x2DA220AA`, in every race HUD package (`0x4F7340`). No sound is
//! read for it: the intro's stream is the likeliest source, and it is not in
//! the install.
//!
//! **The boxes** are `HUD_SingleRace`'s, which free roam's HUD package is
//! too: the position (`0x4EBB10`: `%d`, the ordinal `0x4FFAA0`, `/%d` of the
//! racers), the lap (`0x4AA1B0`: `%2d` of the laps done and one, `/%2d` of
//! the laps) and the lap's time (`0x577240` with flags 4, `--:--.--` before
//! the clock runs). A finished lap's time stays in the box for 3 s
//! (`0x787ADC`) and shows at the centre under LAP TIME, or BEST LAP TIME on
//! a best that is not the first lap, for 2 s (`0x7844C0`). With no
//! leaderboard the time box sits under the laps (`0x4CA41A`: `BestTimeCounter`
//! takes `LeaderOff`). Which of the HUD's features a test run turns on is not
//! read (the HUD's mask): the position, lap and countdown are every race's
//! (I).

use crate::feng::{feng_hash, Changes};
use crate::language::Strings;

/// The race clock's ticks a second (`0x784264`; `0x784268` is its inverse).
pub const TICKS_PER_SECOND: f32 = 4000.0;

/// The countdown's interval, seconds: `0x7A5688`, 0.9 as an f32, which
/// `0x5FC730` puts in the race's `+0x0C`.
pub const INTERVAL: f32 = 0.899_999_976;

/// The countdown's text object (`0x4F7340`), in `HUD_SingleRace`,
/// `HUD_Drag`, `HUD_Drift` and `HUD_Short_Track` alike.
pub const COUNTDOWN_TEXT: u32 = 0x2DA2_20AA;
/// `GO!` (`0x4AB606`).
pub const GO_KEY: u32 = 0x0000_0535;
/// `--:--.--`, the lap's time before its clock runs (`0x4AA5D3`).
pub const UNSET_TIME_KEY: u32 = 0x61C9_B7A2;
/// `LAP TIME` and `BEST LAP TIME` (`0x4AA562`, `0x4AA554`).
pub const LAP_TIME_KEY: u32 = 0xFC1B_498A;
pub const BEST_LAP_TIME_KEY: u32 = 0xA824_7197;
/// The lap box's group, unnamed in the package: `LapText`, its backing,
/// `LapNumber` and `NumberLaps`.
pub const LAP_GROUP: u32 = 0x70F9_0BD4;
/// "Completed" (`UI_CAREER_CRIB_COMPLETED`), a race with no laps' `LapText`
/// (`0x4AA26B`, `0x4AA2B5`).
pub const COMPLETED_KEY: u32 = 0xB1EE_4CA9;
/// `BestTimeCounter`'s two places (`0x4CA090`, `0x795C30`, `0x795BD8`).
pub const LEADER_ON: &str = "LeaderOn";
pub const LEADER_OFF: &str = "LeaderOff";
/// `LeaderBoardGroup`'s place with Lap Info off (`0x795C3C`): 25 up, into
/// the lap box's room; `LapInfoOn` is the package's own.
pub const LAP_INFO_OFF: &str = "LapInfoOff";
/// `Leader_bottom` (`0x795C68`), a rounded foot under the board and the
/// time box, which only `HUD_Drift` holds, is never drawn: the HUD's build
/// (`0x4F8BF0`) hides every object of its package (`0x52CFC0`, but a
/// drag's), each feature shows its own list again (`0x4C6690`) and no list
/// holds this one. `0x4CA090` shows it by Lap Info outside a drift, where
/// no package has it, and in a drift only runs its scripts.
#[cfg(test)]
const LEADER_BOTTOM: u32 = 0xB91E_1000;

/// The events `0x4AA1B0` gives the "Completed" box whatever their laps
/// (`0x89E7A0` from `0x104E` to `0x1053`): tracks 4174 to 4179, the six
/// downhill drifts ("SH Drift Easy #1" to "SH Drift Hard #2", GLOBALB's
/// track records, drift type 1 at `+0x80`). Their records are sprints
/// (`+0x85`) as well, so the box is the same either way; the range writes
/// `NumberLaps` and hides `LapNumber` whatever the region selector.
pub const COMPLETED_EVENTS: std::ops::RangeInclusive<u32> = 0x104E..=0x1053;

/// Whether the lap box shows the "Completed" share rather than the laps
/// (`0x4AA1B0`): a race with no laps (`0x89E7B4`), or one of
/// [`COMPLETED_EVENTS`].
pub fn shows_completed(track: u32, sprint: bool) -> bool {
    sprint || COMPLETED_EVENTS.contains(&track)
}

/// A race with no laps' share of the route done as the lap box prints it
/// (`0x4AA28B`..`0x4AA2FA`): `max(0, progress)` (`0x401050`) times 100
/// (`0x784258`), truncated (`0x75BED4`), through `"%3d%%"` (`0x790A04`).
pub fn completed_text(progress: f32) -> String {
    let share = if progress < 0.0 { 0.0 } else { progress };
    let percent = (f64::from(share) * f64::from(100.0f32)).trunc() as i64;
    format!("{percent:3}%")
}

/// The live stats panel (`0x4F89D0`, feature `0x800`), unnamed in
/// `HUD_SingleRace` and `HUD_Short_Track`: the mode's name over Best Lap,
/// Current G's, Maximum G's and Time (`r3_hud_*.tsv`, research note N3).
pub const STATS_GROUP: u32 = 0xD292_009B;
/// The panel's heading, whose label its build sets by the mode
/// (`0x4DB57E`), and the two a lap's panel takes: "Circuit" and
/// "Street X". The package's own words, "Circuit Stats", never show.
pub const STATS_HEADING: u32 = 0x7121_F270;
pub const CIRCUIT_KEY: u32 = 0x93FD_EE74;
pub const STREET_X_KEY: u32 = 0x30DA_61E1;
/// The panel's pieces no list of the feature holds outside a drag
/// (`0x4F8B01` binds the first in a drag alone), so the build's hiding
/// stands and they are never drawn: the band under the last row, the
/// second backing under Time in `HUD_Short_Track` and the foot in
/// `HUD_Drift`.
pub const STATS_UNLISTED: [u32; 3] = [0xB275_1131, 0x0F2D_1DB5, 0x79E2_98BB];
/// Its rows' values: Best Lap, Current G's, Max G's, and Time's.
pub const STATS_BEST_LAP: u32 = 0xF382_8848;
pub const STATS_CURRENT_G: u32 = 0xF382_8849;
pub const STATS_MAX_G: u32 = 0xF382_884A;
pub const STATS_TIME: u32 = 0xE1FA_0DA7;
/// The G rows' labels, and the strings their callbacks put there
/// (`0x4C98B0`, `0x4C98F0`): "Current G's:" and "Max G's:".
pub const STATS_CURRENT_G_LABEL: u32 = 0xC8D5_0792;
pub const STATS_MAX_G_LABEL: u32 = 0xC8D5_0793;
/// The time rows' labels and theirs: "Best Lap:" and "Time:".
const STATS_BEST_LAP_LABEL: u32 = 0xC8D5_0791;
const STATS_TIME_LABEL: u32 = 0x4635_CA2C;
const BEST_LAP_KEY: u32 = 0x7A04_C109;
const TIME_KEY: u32 = 0x32A2_CD8E;
pub const CURRENT_G_KEY: u32 = 0x59BF_B401;
pub const MAX_G_KEY: u32 = 0x2DAB_24E4;

/// `0x7F70D8`: the ordinal suffixes by a position's last digit, `th st nd rd
/// th ...`; `0x4FFAA0` takes the last for 10 itself.
const ORDINALS: [u32; 10] = [
    0x7447_C0E3,
    0xBC4C_E12F,
    0x63EB_6A03,
    0xBD49_8562,
    0x4657_3B3F,
    0xBC4C_AE38,
    0xBD38_3957,
    0xE2AB_0284,
    0x438D_A7C0,
    0xBCDD_9448,
];

/// A race's start as `0x5EEA40` and `0x5EEB00` read it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Countdown {
    /// Seconds since it began, the race entering stage 3.
    at: f32,
    /// `at` when racing began, stage 4.
    racing: Option<f32>,
    /// A count's length, `race + 0xC`: 0.9 s, or the intro scene's
    /// (`nis_scene::Timing::race_c`).
    interval: f32,
}

impl Default for Countdown {
    fn default() -> Self {
        Self::new()
    }
}

impl Countdown {
    pub fn new() -> Self {
        Self::with_interval(INTERVAL)
    }

    /// A count of `interval` seconds each, as an intro scene sets it
    /// (`0x437910`: the countdown frame less the start, over three).
    pub fn with_interval(interval: f32) -> Self {
        Self {
            at: 0.0,
            racing: None,
            interval: if interval > 0.0 { interval } else { INTERVAL },
        }
    }

    /// On by `dt` seconds. True on the step racing begins: `0x6076D0` enters
    /// stage 4 on the update the display first reads 4.
    pub fn step(&mut self, dt: f32) -> bool {
        self.at += dt.max(0.0);
        if self.racing.is_none() && self.at >= 3.0 * self.interval {
            self.racing = Some(self.at);
            return true;
        }
        false
    }

    /// Whether the car is held, the race still short of stage 4
    /// (`0x410430`).
    pub fn holds(&self) -> bool {
        self.racing.is_none()
    }

    /// The seconds since it began (ours, for the replay's go line).
    pub fn elapsed(&self) -> f32 {
        self.at
    }

    /// The count's whole length, to the go.
    pub fn length(&self) -> f32 {
        3.0 * self.interval
    }

    /// `0x5EF2E0`: in the count, the seconds it has left; racing, the
    /// seconds since the go, negated.
    pub fn remaining(&self) -> f32 {
        match self.racing {
            None => 3.0 * self.interval - self.at,
            Some(go) => go - self.at,
        }
    }

    /// `0x5EEA40`: 3, 2 and 1 through the count, 4 (GO!) from its end
    /// through one interval of racing, then 0; the count's bounds strict
    /// (`<`), racing's end strict the other way (`>`).
    pub fn display(&self) -> u8 {
        match self.racing {
            None => match self.at {
                t if t < self.interval => 3,
                t if t < 2.0 * self.interval => 2,
                t if t < 3.0 * self.interval => 1,
                _ => 4,
            },
            Some(start) if self.at - start > self.interval => 0,
            Some(_) => 4,
        }
    }

    /// `0x5EEB00`: how far through the interval shown, 0 to 1.
    pub fn phase(&self) -> f32 {
        match self.racing {
            None if self.at < 3.0 * self.interval => (self.at % self.interval) / self.interval,
            None => 0.0,
            Some(start) => ((self.at - start) / self.interval).min(1.0),
        }
    }
}

/// The count's look at phase `p` (`0x4AB628..0x4AB6F1`): its scale, `1 + 2p`
/// both ways, and its alpha, 255 times the cosine of a quarter turn at `p`,
/// the angle in the original's 16-bit steps (`trunc(trunc(p x 5898240) /
/// 360)`, `0x790A70`, then `0x43C370`'s quarter turn on); its colour's RGB is
/// the object's own.
pub fn digit_look(p: f32) -> (f32, u8) {
    let step = ((p.clamp(0.0, 1.0) * 5_898_240.0) as i32) / 360;
    let radians = step as f32 * std::f32::consts::TAU / 65_536.0;
    let alpha = (255.0 * radians.cos()).max(0.0) as u8;
    (1.0 + 2.0 * p, alpha)
}

/// A time as the race HUD prints it (`0x577240`) in the language shown:
/// [`time_text_in`].
pub fn time_text(ticks: i64, flags: u32) -> String {
    time_text_in(ticks, flags, crate::language::current())
}

/// The templates `0x576D30` fills, by the language's id (`0x4FF970`, the
/// table's `0x7F70D0`): (dashes, zeros) for hours, minutes, seconds and
/// hundredths alone, and the hours' digit places. Spanish to Danish write
/// a decimal comma; German and Italian hours `hh:mm:ss`, Dutch `hh.mm:ss`,
/// Swedish and Danish `hh.mm.ss` and every other `hhh:mm:ss`; Spanish and
/// Dutch minutes `mm:ss,hh`, Swedish and Danish `mm.ss,hh` (the strings at
/// `0x7A0620..0x7A06F0` and `0x7909EC`).
pub struct TimeTemplates {
    pub hours: (&'static str, &'static str),
    pub hour_places: [usize; 3],
    pub minutes: (&'static str, &'static str),
    pub seconds: (&'static str, &'static str),
    pub hundredths: (&'static str, &'static str),
}

pub fn time_templates(language: crate::language::Language) -> TimeTemplates {
    let id = language.id();
    let comma = (4..=7).contains(&id);
    let (hours, hour_places) = match id {
        2 | 3 => (("--:--:--", "00:00:00"), [1, 4, 7]),
        5 => (("--.--:--", "00.00:00"), [1, 4, 7]),
        6 | 7 => (("--.--.--", "00.00.00"), [1, 4, 7]),
        _ => (("--h:--:--", "00h:00:00"), [1, 5, 8]),
    };
    TimeTemplates {
        hours,
        hour_places,
        minutes: match id {
            4 | 5 => ("--:--,--", "00:00,00"),
            6 | 7 => ("--.--,--", "00.00,00"),
            _ => ("--:--.--", "00:00.00"),
        },
        seconds: if comma {
            ("--,--", "00,00")
        } else {
            ("--.--", "00.00")
        },
        hundredths: if comma {
            ("0,--", "0,00")
        } else {
            ("0.--", "0.00")
        },
    }
}

/// A time as `0x577240` prints it in `language`: whole seconds of 4000
/// ticks split into hours, minutes and seconds, and hundredths of the
/// rest; `h:mm:ss` with hours, `m:ss.hh` with minutes, `s.hh` with seconds,
/// else `0.hh` (English's: [`time_templates`]), the leading field's tens a
/// space when 0. Flags 1 and 2 put a sign before it (1 minus), dropping the
/// last character unless flag 8 or the leading field is short; flag 4
/// picks the zero-filled templates, which the digits cover anyway. Zero and
/// `0x7FFFFFFF` print as zero.
pub fn time_text_in(ticks: i64, flags: u32, language: crate::language::Language) -> String {
    let templates = time_templates(language);
    let pick = |(dashes, zeros): (&'static str, &'static str), zero: bool| {
        if zero {
            zeros
        } else {
            dashes
        }
    };
    let (mut ticks, mut flags) = (ticks, flags);
    if ticks == 0 || ticks == 0x7FFF_FFFF {
        ticks = 0;
    }
    if ticks < 0 {
        flags |= 1;
        ticks = -ticks;
    }
    let whole = ticks / 4000;
    let (h, rest) = (whole / 3600, whole % 3600);
    let (m, s) = (rest / 60, rest % 60);
    let cs = (ticks % 4000) * 1000 / 4000 / 10;
    let zero = flags & 4 != 0;
    let (template, positions, values, lead): (&str, &[usize], Vec<i64>, Option<i64>) = if h != 0 {
        (
            pick(templates.hours, zero),
            &templates.hour_places,
            vec![h, m, s],
            Some(h),
        )
    } else if m != 0 {
        (
            pick(templates.minutes, zero),
            &[1, 4, 7],
            vec![m, s, cs],
            Some(m),
        )
    } else if s != 0 {
        (pick(templates.seconds, zero), &[1, 4], vec![s, cs], Some(s))
    } else {
        (pick(templates.hundredths, zero), &[3], vec![cs], None)
    };
    let mut text: Vec<char> = template.chars().collect();
    for (index, (&at, &value)) in positions.iter().zip(&values).enumerate() {
        let mut value = value;
        for digit in 0..2 {
            text[at - digit] = if index == 0 && lead.is_some() && value < 10 && value % 10 == 0 {
                ' '
            } else {
                char::from(b'0' + (value % 10) as u8)
            };
            value /= 10;
        }
    }
    let mut out: String = text.into_iter().collect();
    if flags & 3 != 0 {
        if lead.is_none_or(|lead| lead >= 10) {
            let kept = if flags & 8 != 0 {
                out.clone()
            } else {
                out[..out.len() - 1].to_string()
            };
            out = format!(" {kept}");
        }
        let sign = if flags & 1 != 0 { '-' } else { '+' };
        out = format!("{sign}{}", &out[1..]);
    }
    out
}

/// Seconds as the race clock's ticks, truncated.
pub fn ticks(seconds: f32) -> i64 {
    (f64::from(seconds) * f64::from(TICKS_PER_SECOND)) as i64
}

/// `0x4FFAA0`: a position's suffix key.
pub fn ordinal_key(position: u32) -> u32 {
    if position == 10 {
        ORDINALS[9]
    } else {
        ORDINALS[(position % 10) as usize]
    }
}

/// The lap box's own memory (`0x4AA1B0`'s `+0x54` to `+0x65`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LapBoard {
    /// When the last lap finished (`+0x54`, `+0x5C`).
    finished_at: Option<f32>,
    /// Its time (`+0x58`).
    held: f32,
    /// A best (`+0x64`).
    best: bool,
    /// A lap has finished before (`+0x65`).
    seen: bool,
}

impl LapBoard {
    /// A lap finished at `now` in `seconds`, `best` the best lap with it:
    /// a best when it is no slower and a lap has finished before. True on a
    /// best, which also pays the style's node 23 (`0x4AA497`).
    pub fn lap(&mut self, now: f32, seconds: f32, best: f32) -> bool {
        self.best = self.seen && ticks(seconds) <= ticks(best);
        self.seen = true;
        self.finished_at = Some(now);
        self.held = seconds;
        self.best
    }

    /// The box's time: the running lap's, or for 3 s after a lap (strictly
    /// more ends it) the lap's own; `None` before the clock runs.
    pub fn shown(&self, now: f32, running: Option<f32>) -> Option<f32> {
        let running = running?;
        match self.finished_at {
            Some(at) if now - at <= 3.0 => Some(self.held),
            _ => Some(running),
        }
    }

    /// The notice at the centre for 2 s after a lap (strictly less): a best
    /// or not, and the lap's time.
    pub fn notice(&self, now: f32) -> Option<(bool, f32)> {
        let at = self.finished_at?;
        (now - at < 2.0).then_some((self.best, self.held))
    }
}

/// What the race HUD shows this frame.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct View {
    /// The countdown, while it reads anything.
    pub countdown: Option<Countdown>,
    /// The lap shown and the laps; `None` in a race with no laps.
    pub laps: Option<(u8, u8)>,
    /// A race with no laps (`0x89E7B4`, a sprint): the racer's progress
    /// along the route (the participant's `+0x14`, 1 at the finish), which
    /// the lap box shows as "Completed" and its percent ([`completed_text`]);
    /// `None` leaves the box off.
    pub completed: Option<f32>,
    /// The leaderboard drawn (feature `0x800000`): the time box takes
    /// `LeaderOn`, its place under the board, else `LeaderOff`, under the
    /// laps (`0x4CA090`).
    pub leaderboard: bool,
    /// The time box's seconds; `None` before the clock runs.
    pub lap_time: Option<f32>,
    /// The notice at the centre: a best or not, and the time.
    pub notice: Option<(bool, f32)>,
    /// The place and the racers.
    pub position: (u32, u32),
    /// A test run's live stats panel, which the circuit's and Street X's
    /// packages carry where the place and the laps sit (item 154).
    pub stats: Option<Stats>,
    /// A drift test run's panel (N78, `test_panel`): the best lap's points,
    /// the best drift and the longest drift's seconds.
    pub drift: Option<(f32, f32, f32)>,
}

/// The live stats panel's rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stats {
    /// The best lap's seconds, if one is done.
    pub best_lap: Option<f32>,
    /// The G meter's Current and Max (`g_meter`).
    pub current_g: f32,
    pub maximum_g: f32,
    /// The heading's key: [`CIRCUIT_KEY`] or [`STREET_X_KEY`].
    pub heading: u32,
}

/// The boxes at the screen's right: the position, the laps and the time,
/// or a test run's live stats panel in their place.
pub fn right(view: &View, strings: &Strings) -> Changes {
    if let Some((lap, best, longest)) = view.drift {
        return crate::test_panel::drift_panel(&[lap], best, longest, strings);
    }
    if let Some(stats) = view.stats {
        return stats_panel(&stats, view.lap_time, strings);
    }
    let mut changes = Changes::default();
    let mut only: std::collections::HashSet<u32> = [
        feng_hash("POSITION"),
        feng_hash("POSITIONBACKING"),
        feng_hash("BESTTIMECOUNTER"),
    ]
    .into_iter()
    .collect();
    let (place, racers) = view.position;
    changes.object("RACEPOSITIONNUMBER").text = Some(format!("{place}"));
    changes.object("RACEPOSITIONNTH").text = strings.get(ordinal_key(place)).map(str::to_string);
    changes.object("NUMBERRACERS").text = Some(format!("/{racers}"));
    if let Some((lap, laps)) = view.laps {
        only.insert(LAP_GROUP);
        // `HUD_Drift` and `HUD_Short_Track` hold the box's objects at the
        // package's top rather than in a group.
        for name in ["LAPNUMBER", "NUMBERLAPS", "LAPTEXT", "LAPCOUNTERBACKING_1"] {
            only.insert(feng_hash(name));
        }
        changes.object("LAPNUMBER").text = Some(format!("{lap:2}"));
        changes.object("NUMBERLAPS").text = Some(format!("/{laps:2}"));
    } else if let Some(progress) = view.completed {
        // A race with no laps (`0x4AA1B0`, `0x89E7B4` set): `LapText`
        // reads "Completed" and `NumberLaps` the percent, `LapNumber`
        // hidden (the region selector `0x570A30` not 2, as the port's,
        // `career_dday::REGION_SELECTOR`).
        only.insert(LAP_GROUP);
        for name in ["NUMBERLAPS", "LAPTEXT", "LAPCOUNTERBACKING_1"] {
            only.insert(feng_hash(name));
        }
        changes.object("LAPNUMBER").hidden = Some(true);
        changes.object("NUMBERLAPS").text = Some(completed_text(progress));
        // A label (`0x4AA2B5`, `0x50C900`): the package's own text where
        // a file lacks it.
        if let Some(text) = strings.get(COMPLETED_KEY) {
            changes.object("LAPTEXT").text = Some(text.to_string());
        }
    }
    changes.object("CURRENTLAPTIME").text = Some(match view.lap_time {
        Some(seconds) => time_text(ticks(seconds), 4),
        None => strings
            .get(UNSET_TIME_KEY)
            .unwrap_or("--:--.--")
            .to_string(),
    });
    // `0x4CA090`: `BestTimeCounter` by the leaderboard's feature; with it
    // the package's own place (`LeaderOn` moves nothing in
    // `HUD_SingleRace`), without it 80 up, under the laps.
    let place = if view.leaderboard {
        LEADER_ON
    } else {
        LEADER_OFF
    };
    changes.object("BESTTIMECOUNTER").script = Some((feng_hash(place), 0.0));
    changes.only = Some(only);
    changes
}

/// Options > Player's cut of [`right`] (`hud_options`, `0x5F33B0`): Race
/// Position off takes the place's box away (feature `0x200`), Lap Info off
/// the lap's and the lap time's (feature `0x508`); a test run's panels stay.
pub fn apply_options(changes: &mut Changes, race_position: bool, lap_info: bool) {
    let Some(only) = changes.only.as_mut() else {
        return;
    };
    if !race_position {
        for name in ["POSITION", "POSITIONBACKING"] {
            only.remove(&feng_hash(name));
        }
    }
    if !lap_info {
        only.remove(&LAP_GROUP);
        for name in [
            "LAPNUMBER",
            "NUMBERLAPS",
            "LAPTEXT",
            "LAPCOUNTERBACKING_1",
            "BESTTIMECOUNTER",
        ] {
            only.remove(&feng_hash(name));
        }
    }
}

/// The live stats panel (`0x4C9CE0`'s rows): the G rows as N3 reads them
/// (`0x4C98B0`, `0x4C98F0`, `%$2.2f`); Best Lap and Time in the race's
/// time format (`0x577240`, flags 4): with no best yet its ticks are 0,
/// which print as zeros, and Time is the unset time before the lap starts.
fn stats_panel(stats: &Stats, lap_time: Option<f32>, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    let unset = || {
        strings
            .get(UNSET_TIME_KEY)
            .unwrap_or("--:--.--")
            .to_string()
    };
    let mut set = |hash: u32, text: String| {
        changes.by_hash.entry(hash).or_default().text = Some(text);
    };
    set(
        STATS_BEST_LAP,
        time_text(stats.best_lap.map_or(0, ticks), 4),
    );
    set(STATS_CURRENT_G, crate::g_meter::text(stats.current_g));
    set(STATS_MAX_G, crate::g_meter::text(stats.maximum_g));
    set(
        STATS_TIME,
        lap_time.map_or_else(unset, |seconds| time_text(ticks(seconds), 4)),
    );
    for (label, key) in [
        (STATS_HEADING, stats.heading),
        (STATS_BEST_LAP_LABEL, BEST_LAP_KEY),
        (STATS_CURRENT_G_LABEL, CURRENT_G_KEY),
        (STATS_MAX_G_LABEL, MAX_G_KEY),
        (STATS_TIME_LABEL, TIME_KEY),
    ] {
        if let Some(text) = strings.get(key) {
            set(label, text.to_string());
        }
    }
    hide_unlisted(&mut changes);
    changes.only = Some([STATS_GROUP].into_iter().collect());
    changes
}

/// Leaves a panel's unlisted pieces out ([`STATS_UNLISTED`]).
pub fn hide_unlisted(changes: &mut Changes) {
    for hash in STATS_UNLISTED {
        changes.by_hash.entry(hash).or_default().hidden = Some(true);
    }
}

/// The race-over message's script (`0x4C7F00`): `RACEOVER`, on the message
/// and its backing alike outside an outrun.
pub const RACE_OVER_SCRIPT: u32 = 0x657A_31F6;

/// The race-over messages' labels (`0x4C7F00`, set on the message by
/// `0x50C900`): 3 "You were knocked out!" (a Lap KO's), 8 "Blown engine!",
/// 9 "Totaled!", 11 a drift's countdown run out (N32: `HUD_TIMEUP`).
pub const RACE_OVER_LABELS: [(u8, u32); 4] = [
    (3, 0x1B59_940C),
    (8, 0x7449_D26D),
    (9, 0x4BA0_D22F),
    (11, 0x668C_7453),
];

/// The race-over message for a result (`0x4C7F00`), its label
/// ([`RACE_OVER_LABELS`]: a file lacking it leaves the package's own text),
/// `seconds` into its `RACEOVER`; the message and its backing, at the
/// centre. Other results show nothing here: code 1, a finish, is
/// [`finished`]'s.
pub fn race_over(code: u8, seconds: f32, strings: &Strings) -> Option<Changes> {
    let &(_, key) = RACE_OVER_LABELS.iter().find(|&&(at, _)| at == code)?;
    let mut changes = Changes::default();
    let ms = seconds * 1000.0;
    let message = changes.object("RACEOVERMESSAGE");
    message.text = strings.get(key).map(str::to_string);
    message.script = Some((RACE_OVER_SCRIPT, ms));
    changes.object("RACEOVERBACKING").script = Some((RACE_OVER_SCRIPT, ms));
    changes.only = Some(
        [feng_hash("RACEOVERMESSAGE"), feng_hash("RACEOVERBACKING")]
            .into_iter()
            .collect(),
    );
    Some(changes)
}

/// `0x7F66B4`: the finish's title by place ("Winner!", "You finished
/// second!" to fifth), and "You were last!" for the last place of more
/// than one (`0x4AB4B0`).
pub const PLACE_TITLES: [u32; 7] = [
    0x3708_3607,
    0xE815_BC6D,
    0xC9A6_4EFB,
    0x443F_AB5A,
    0xAC12_2037,
    0x4342_D430,
    LAST_TITLE,
];
pub const LAST_TITLE: u32 = 0xEAC7_20D3;
/// "Your time:" and "Your score:".
pub const YOUR_TIME: u32 = 0xC287_8EBC;
pub const YOUR_SCORE: u32 = 0x1364_0DE9;

/// `0x4AB4B0`: the title for `place` of `racers`, last when it is the race's
/// last place, else the table's; read through `0x4FFA80`, the default
/// string where a file lacks it.
pub fn place_title(place: u8, racers: u8, strings: &Strings) -> String {
    let key = if place == racers {
        LAST_TITLE
    } else {
        PLACE_TITLES
            .get(usize::from(place))
            .copied()
            .unwrap_or(PLACE_TITLES[0])
    };
    strings.resolve(key).to_string()
}

/// `0x4C7F00`'s result 1, a finish: `RACEOVER` on the message and its
/// backing, the message the place's title over "Your time:" and the time
/// (`0x577240`, flags 0; `0x795B20`, `"%s\n%s %s"`), or in a drift "Your
/// score:" and the points cut to a whole number (`0x795B14`); a race of one
/// leaves the title out (`0x794FD8`, `"%s %s"`). It stays until the HUD
/// goes; the 600 ms is its entrance.
pub fn finished(
    place: u8,
    racers: u8,
    ticks: i64,
    drift_score: Option<f32>,
    seconds: f32,
    strings: &Strings,
) -> Changes {
    let (label, value) = match drift_score {
        Some(score) => (YOUR_SCORE, (score as i64).to_string()),
        None => (YOUR_TIME, time_text(ticks, 0)),
    };
    // Through `0x4FFA80`, the default string where a file lacks it.
    let label = strings.resolve(label);
    let text = if racers <= 1 {
        format!("{label} {value}")
    } else {
        format!("{}\n{label} {value}", place_title(place, racers, strings))
    };
    let mut changes = Changes::default();
    let ms = seconds * 1000.0;
    let message = changes.object("RACEOVERMESSAGE");
    message.text = Some(text);
    message.script = Some((RACE_OVER_SCRIPT, ms));
    changes.object("RACEOVERBACKING").script = Some((RACE_OVER_SCRIPT, ms));
    changes.only = Some(
        [feng_hash("RACEOVERMESSAGE"), feng_hash("RACEOVERBACKING")]
            .into_iter()
            .collect(),
    );
    changes
}

/// The backing's script in an outrun (`0x4C7F00`: race kind 7 starts
/// `0x36819D93` on `RaceOverBacking`, `0x4E4566E5`, where every other race
/// starts `RACEOVER`), once, as the message's.
pub const OUTRUN_BACKING_SCRIPT: u32 = 0x3681_9D93;
/// "You Won the Outrun!" and "You Lost the Outrun!".
pub const OUTRUN_WON: u32 = 0xDC08_9C64;
pub const OUTRUN_LOST: u32 = 0x5D16_21B2;

/// `0x4C7F00`'s results 6 and 7, an outrun's end, `seconds` into its
/// scripts: the title over "Your time:" and the time (the player's
/// `+0x198`, `0x577240` flags 0; `"%s\n%s %s"`, `0x795B20`), and a win in
/// the career's session (`0x850078` 1) "Bank Reward:" and the stage's
/// outrun cash under them (`0x500C60(0x862838)`; `"%s\n%s %s\n%s %$d"`,
/// `0x795B04`). The message on `RACEOVER`, its backing on the outrun's
/// script. Every word read as the original reads it, the default string
/// where a file lacks one: a win's three through `0x4FFA80`, a loss's two
/// through `0x4FFA50`.
pub fn outrun_over(
    won: bool,
    ticks: i64,
    cash: Option<u32>,
    seconds: f32,
    strings: &Strings,
) -> Changes {
    let title = strings.resolve(if won { OUTRUN_WON } else { OUTRUN_LOST });
    let label = strings.resolve(YOUR_TIME);
    let mut text = format!("{title}\n{label} {}", time_text(ticks, 0));
    if let (true, Some(cash)) = (won, cash) {
        let bank = strings.resolve(crate::cash_hud::LABEL);
        text.push_str(&format!("\n{bank} {}", crate::feng::money(cash)));
    }
    let mut changes = Changes::default();
    let ms = seconds * 1000.0;
    let message = changes.object("RACEOVERMESSAGE");
    message.text = Some(text);
    message.script = Some((RACE_OVER_SCRIPT, ms));
    changes.object("RACEOVERBACKING").script = Some((OUTRUN_BACKING_SCRIPT, ms));
    changes.only = Some(
        [feng_hash("RACEOVERMESSAGE"), feng_hash("RACEOVERBACKING")]
            .into_iter()
            .collect(),
    );
    changes
}

/// The wrong-way notice's image and its scripts (`0x4F6420` binds
/// `WrongWayImage` at the HUD's `+0x44`; `0x4AAFC0` runs `FadeIn` and
/// `FadeOut`), in `HUD_SingleRace`, `HUD_Drift` and `HUD_Short_Track`;
/// `HUD_Drag` has none. `FADEIN` chains to `BLINK` in the package, which
/// loops: the flag grows at the centre, moves to the left and blinks.
pub const WRONG_WAY_IMAGE: &str = "WRONGWAYIMAGE";
const FADE_IN: &str = "FADEIN";
const BLINK: &str = "BLINK";
const FADE_OUT: &str = "FADEOUT";

/// The wrong-way notice (`0x4AAFC0`): on a warning while not shown, shown
/// and `FadeIn`; on its end while shown, `FadeOut` and not shown. The
/// image's `Init` has it clear, so it shows nothing before and after.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WrongWay {
    /// `+0x28`.
    shown: bool,
    /// `FadeIn` (true) or `FadeOut`, and when it began.
    script: Option<(bool, f32)>,
}

impl WrongWay {
    /// The player's wrong-way flag at `now`, seconds.
    pub fn step(&mut self, warned: bool, now: f32) {
        if warned && !self.shown {
            self.shown = true;
            self.script = Some((true, now));
        } else if !warned && self.shown {
            self.shown = false;
            self.script = Some((false, now));
        }
    }

    /// The image's script and time at `now`, from the package's lengths:
    /// `FadeIn`, then `Blink` round and round; `FadeOut` to its end, then
    /// nothing.
    pub fn changes(&self, now: f32, package: &crate::feng::Package) -> Option<Changes> {
        let (fading_in, began) = self.script?;
        let image = package
            .objects
            .iter()
            .find(|object| object.hash == feng_hash(WRONG_WAY_IMAGE))?;
        let length = |name: &str| {
            image
                .script(feng_hash(name))
                .map_or(0.0, |script| script.length as f32)
        };
        let ms = (now - began).max(0.0) * 1000.0;
        let script = if fading_in {
            let fade = length(FADE_IN);
            let blink = length(BLINK);
            if ms < fade || blink <= 0.0 {
                (feng_hash(FADE_IN), ms.min(fade))
            } else {
                (feng_hash(BLINK), (ms - fade) % blink)
            }
        } else {
            let fade = length(FADE_OUT);
            if ms > fade {
                return None;
            }
            (feng_hash(FADE_OUT), ms)
        };
        let mut changes = Changes::default();
        changes.object(WRONG_WAY_IMAGE).script = Some(script);
        changes.only = Some([feng_hash(WRONG_WAY_IMAGE)].into_iter().collect());
        Some(changes)
    }
}

/// The countdown and the lap's notice, at the screen's centre.
pub fn centre(view: &View, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    changes.only = Some(
        [
            COUNTDOWN_TEXT,
            feng_hash("LAP_TIME_TITLE"),
            feng_hash("LAP_TIME_TEXT"),
        ]
        .into_iter()
        .collect(),
    );
    let count = changes.by_hash.entry(COUNTDOWN_TEXT).or_default();
    match view.countdown.filter(|countdown| countdown.display() != 0) {
        Some(countdown) => {
            let (scale, alpha) = digit_look(countdown.phase());
            // GO! a label (`0x4AB606`, `0x50C900`): the package's own text
            // where a file lacks it.
            count.text = match countdown.display() {
                4 => strings.get(GO_KEY).map(str::to_string),
                digit => Some(format!("{digit}")),
            };
            count.size = Some([scale, scale]);
            count.alpha = Some(alpha);
        }
        None => count.hidden = Some(true),
    }
    match view.notice {
        Some((best, seconds)) => {
            let key = if best {
                BEST_LAP_TIME_KEY
            } else {
                LAP_TIME_KEY
            };
            changes.object("LAP_TIME_TITLE").text = strings.get(key).map(str::to_string);
            changes.object("LAP_TIME_TEXT").text = Some(time_text(ticks(seconds), 4));
        }
        None => {
            changes.object("LAP_TIME_TITLE").hidden = Some(true);
            changes.object("LAP_TIME_TEXT").hidden = Some(true);
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A frame of a race's screens as `main.rs` asks for them, `seconds`
    /// from the go: the tachometer, the boxes, the centre and the board of a
    /// circuit; the drag's own HUD by its groups; a drift's points.
    fn race_frame(
        [circuit, drag, drift]: [&crate::feng::Package; 3],
        strings: &Strings,
        seconds: f32,
    ) -> [Vec<Changes>; 3] {
        use crate::feng::hud;
        let clock = hud::loop_clock(std::time::Duration::from_secs_f32(seconds));
        // Through the gears: the revs rise and fall, the speed climbs.
        let gear = 2 + (seconds / 4.0) as usize % 5;
        let rpm = 2500.0 + 5500.0 * (seconds / 4.0).fract();
        let speed = 12.0 + 6.0 * gear as f32 + (seconds * 1.3).sin();
        let nitrous = 1.05 - (seconds * 0.02).min(1.1);
        let gauges = hud::Gauges {
            rpm,
            limiter: 8500.0,
            redline: 7800.0,
            speed,
            kmh: true,
            gear,
            clutch_in: (seconds / 4.0).fract() < 0.05,
            turbo: Some((seconds * 0.7).sin()),
            nitrous: Some(nitrous),
            hud_index: 0,
            tints: [None, Some([200, 40, 10]), None],
            shift: Some((7000.0, 1)),
            drift_angle: None,
            clock,
        };
        let mut countdown = Countdown::new();
        countdown.step(0.1);
        countdown.step(seconds);
        let view = View {
            countdown: Some(countdown).filter(|countdown| countdown.display() != 0),
            laps: Some((1 + (seconds / 25.0) as u8, 3)),
            completed: None,
            leaderboard: true,
            lap_time: Some(seconds % 25.0),
            notice: (seconds % 25.0 < 3.0 && seconds > 25.0).then_some((true, 24.5)),
            position: (1 + (seconds / 9.0) as u32 % 4, 4),
            stats: None,
            drift: None,
        };
        // The gaps every half second, as the board reads them.
        let step = (seconds * 2.0).floor();
        let entries: Vec<crate::race_board::Entry> = (0..4)
            .map(|racer| crate::race_board::Entry {
                name: format!("RACER {racer}"),
                gap: ((step * 0.4 + racer as f32).sin() * 9000.0) as i32,
                ..Default::default()
            })
            .collect();
        let rows = crate::race_board::ordinary_rows(
            &entries,
            view.position.0 as usize,
            (seconds / 5.0) as u32 % 2 == 0,
        );
        let board = Changes {
            only: Some([feng_hash("LeaderBoardGroup")].into()),
            ..crate::race_board::changes(&rows, false, circuit, strings)
        };
        let race = vec![
            hud::changes(&gauges, strings),
            right(&view, strings),
            centre(&view, strings),
            board,
        ];
        let split = |groups: Vec<Vec<u32>>, changes: Changes| -> Vec<Changes> {
            groups
                .into_iter()
                .map(|objects| Changes {
                    only: Some(objects.into_iter().collect()),
                    ..changes.clone()
                })
                .collect()
        };
        let gauges = hud::DragGauges {
            rpm,
            limiter: 8500.0,
            redline: 7800.0,
            speed,
            kmh: false,
            gear,
            clutch_in: false,
            needle: (-43.0, 43.0),
            turbo: Some(0.4),
            nitrous: Some(nitrous),
            pulse: hud::drag_pulse(rpm, 7000.0, 900.0, false, gear)
                .map(|pulse| (pulse, seconds * 1000.0 % 700.0)),
            nitrous_height: 256.0,
            position: Some((2, 4)),
            race_time: Some(seconds),
            heat: (seconds * 0.03).min(1.0),
            heat_height: 256.0,
            message: (seconds % 4.0 < 1.0).then_some((GO_KEY, seconds % 4.0 * 1000.0)),
            redline_blink: (rpm > 7800.0).then_some(seconds % 4.0 * 1000.0),
            clock,
        };
        let groups = hud::drag_groups(&gauges).map(|(objects, _)| objects);
        let strip = split(groups.to_vec(), hud::drag_changes(&gauges, drag, strings));
        let score = hud::DriftScore {
            best: 1200,
            total: (seconds * 40.0) as i32,
            total_lit: (seconds % 6.0 < 1.0).then_some(seconds % 6.0),
            multiplier: 1 + (seconds / 7.0) as i32 % 5,
            multiplier_lit: None,
            need: Some(4000 - (seconds * 55.0) as i32 % 4000),
            need_colour: [255, 200, 10, 255],
            warning: (seconds % 11.0 < 2.0).then_some((true, seconds % 11.0)),
            comment: (seconds % 8.0 < 1.5).then_some((GO_KEY, seconds % 8.0)),
            points: (seconds % 5.0 < 3.0).then_some((seconds % 5.0 * 300.0) as i32),
            points_colour: None,
            clock,
        };
        let groups = hud::drift_score_groups().map(|(objects, _)| objects);
        let points = split(
            groups.to_vec(),
            hud::drift_score_changes(&score, drift, strings),
        );
        [race, strip, points]
    }

    /// The race's packages, the fonts and the English texts, from the
    /// install.
    #[allow(clippy::type_complexity)]
    fn race_packages() -> Option<(
        [crate::feng::Package; 3],
        std::collections::HashMap<u32, crate::feng::Font>,
        Strings,
    )> {
        let read = |bundle: &str, name: &str| {
            let raw = std::fs::read(format!("../nfsu2/GLOBAL/{bundle}")).ok()?;
            crate::feng::packages(&raw)
                .into_iter()
                .find(|(each, _)| each.eq_ignore_ascii_case(name))
                .map(|(_, body)| crate::feng::Package::parse(&body))
        };
        let mut globala = std::fs::read("../nfsu2/GLOBAL/GLOBALA.BUN").ok()?;
        if globala.starts_with(b"JDLZ") {
            globala = gizmo_nfs::compression::decompress(&globala).ok()?;
        }
        Some((
            [
                read("InGameRace.bun", "HUD_SingleRace.fng")?,
                read("InGameDrag.bun", "HUD_Drag.fng")?,
                read("InGameDrift.bun", "HUD_Drift.fng")?,
            ],
            crate::feng::fonts(&globala),
            Strings::parse(&std::fs::read("../nfsu2/LANGUAGES/English.bin").ok()?),
        ))
    }

    /// Two minutes of a race at 30 frames a second, each screen asked of the
    /// kept ones (`feng::QuadsCache`) and built whole: the same quads in
    /// every frame, a circuit's, a drag's and a drift's; and all but a few
    /// given back or walked again in part (ours, item 62).
    #[test]
    fn a_race_s_kept_screens_are_the_ones_built_whole() {
        let Some((packages, fonts, strings)) = race_packages() else {
            return;
        };
        let mut kept = crate::feng::QuadsCache::default();
        let (mut asked, mut drawn) = (0u64, 0usize);
        for frame in 0..3600 {
            kept.next_frame();
            let screens = race_frame(packages.each_ref(), &strings, frame as f32 / 30.0);
            for (package, screens) in packages.iter().zip(&screens) {
                for (at, changes) in screens.iter().enumerate() {
                    let given = kept.quads_with(package, changes, &fonts, &strings, false);
                    let whole = crate::feng::quads(package, changes, &fonts, &strings);
                    assert!(*given == whole, "{} {at} frame {frame}", package.name);
                    asked += 1;
                    drawn += whole.len();
                }
            }
        }
        let (given, parts) = kept.take_kept();
        println!("{asked} screens: {given} given back, {parts} in part, {drawn} quads");
        assert!(drawn > 200_000, "{drawn}");
        assert!(
            (given + parts) * 100 > asked * 95,
            "{given} {parts} {asked}"
        );
    }

    /// The same race timed, built whole and kept: `cargo +nightly test
    /// --release --bin pcdrive a_race_s_screens_timed -- --ignored
    /// --nocapture`.
    #[test]
    #[ignore]
    fn a_race_s_screens_timed() {
        let Some((packages, fonts, strings)) = race_packages() else {
            return;
        };
        let mut kept = crate::feng::QuadsCache::default();
        let mut spent = [[std::time::Duration::ZERO; 2]; 3];
        let mut asking = std::time::Duration::ZERO;
        let frames = 3600;
        for frame in 0..frames {
            kept.next_frame();
            let started = std::time::Instant::now();
            let screens = race_frame(packages.each_ref(), &strings, frame as f32 / 30.0);
            asking += started.elapsed();
            for ((package, screens), spent) in packages.iter().zip(&screens).zip(&mut spent) {
                for changes in screens {
                    let started = std::time::Instant::now();
                    std::hint::black_box(crate::feng::quads(package, changes, &fonts, &strings));
                    spent[0] += started.elapsed();
                    let started = std::time::Instant::now();
                    std::hint::black_box(
                        kept.quads_with(package, changes, &fonts, &strings, false),
                    );
                    spent[1] += started.elapsed();
                }
            }
        }
        for (name, [whole, kept]) in ["circuit", "drag", "drift"].iter().zip(spent) {
            println!(
                "{name}: {:.1} us a frame built whole, {:.1} kept",
                whole.as_secs_f64() * 1e6 / f64::from(frames),
                kept.as_secs_f64() * 1e6 / f64::from(frames)
            );
        }
        println!(
            "the three's changes made: {:.1} us a frame",
            asking.as_secs_f64() * 1e6 / f64::from(frames)
        );
    }

    /// The wrong-way flag out of `HUD_Drift`: fading in for its 1.2 s, then
    /// blinking every 0.8 s while warned; fading out for 0.2 s after, then
    /// gone; `HUD_Drag` has none.
    #[test]
    fn the_wrong_way_flag_fades_in_blinks_and_fades_out() {
        let read = |bundle: &str, name: &str| {
            let raw = std::fs::read(format!("../nfsu2/GLOBAL/{bundle}")).ok()?;
            crate::feng::packages(&raw)
                .into_iter()
                .find(|(each, _)| each.eq_ignore_ascii_case(name))
                .map(|(_, body)| crate::feng::Package::parse(&body))
        };
        let Some(drift) = read("InGameDrift.bun", "HUD_Drift.fng") else {
            return;
        };
        // Its icon is in the drift bundle's own pack, which the front end
        // loads with the package.
        let packs =
            crate::feng::texture_packs(&std::fs::read("../nfsu2/GLOBAL/InGameDrift.bun").unwrap());
        let image = drift
            .objects
            .iter()
            .find(|object| object.hash == feng_hash(WRONG_WAY_IMAGE))
            .unwrap();
        let resource = &drift.resources[image.resource.unwrap()];
        assert!(resource.name.eq_ignore_ascii_case("icon_Wrongway.tga"));
        assert!(crate::feng::pack_texture(&packs, resource.texture_hash().unwrap()).is_some());
        let mut notice = WrongWay::default();
        assert!(notice.changes(0.0, &drift).is_none());
        notice.step(true, 10.0);
        let script = |notice: &WrongWay, now: f32| {
            notice
                .changes(now, &drift)
                .map(|changes| changes.by_hash[&feng_hash(WRONG_WAY_IMAGE)].script.unwrap())
        };
        assert_eq!(script(&notice, 10.5), Some((feng_hash("FADEIN"), 500.0)));
        let (blink, ms) = script(&notice, 12.0).unwrap();
        assert_eq!(blink, feng_hash("BLINK"));
        assert!((ms - 0.0).abs() < 1.0, "{ms}");
        let (_, ms) = script(&notice, 12.5).unwrap();
        assert!((ms - 500.0).abs() < 1.0, "{ms}");
        notice.step(true, 13.0);
        let (_, ms) = script(&notice, 13.0).unwrap();
        assert!(
            (ms - 200.0).abs() < 1.0,
            "a warning held does not start it again: {ms}"
        );
        notice.step(false, 20.0);
        assert_eq!(
            script(&notice, 20.1).map(|s| s.0),
            Some(feng_hash("FADEOUT"))
        );
        assert!(script(&notice, 20.3).is_none());
        if let Some(drag) = read("InGameDrag.bun", "HUD_Drag.fng") {
            notice.step(true, 30.0);
            assert!(notice.changes(30.5, &drag).is_none());
        }
    }

    /// `r3_countdown.py`'s vectors on the default 0.9 s: 3, 2, 1 at the
    /// interval's ticks, 4 from the third, racing then, GO! through one
    /// more interval and nothing after.
    #[test]
    fn the_count_runs_three_intervals_and_go_one() {
        let at = |seconds: f32| {
            let mut countdown = Countdown::new();
            let mut racing_at = None;
            let mut t = 0.0;
            while t + 1e-4 < seconds {
                let dt = (seconds - t).min(0.01);
                if countdown.step(dt) {
                    racing_at.get_or_insert(t + dt);
                }
                t += dt;
            }
            (countdown.display(), countdown.holds(), racing_at)
        };
        assert_eq!(at(0.0).0, 3);
        assert_eq!(at(0.89).0, 3);
        assert_eq!(at(0.91).0, 2);
        assert_eq!(at(1.79).0, 2);
        assert_eq!(at(1.81).0, 1);
        assert_eq!(at(2.69).0, 1);
        assert!(at(2.69).1, "held through the count");
        let (shown, held, racing) = at(2.71);
        assert_eq!((shown, held), (4, false), "GO! and racing at 2.7 s");
        assert!((racing.unwrap() - 2.7).abs() < 0.011);
        assert_eq!(at(3.55).0, 4, "GO! through one more interval");
        assert_eq!(at(3.65).0, 0);
    }

    /// `r3_countdown_visuals.py`: the phase's cosine in 16-bit steps and
    /// the scale.
    #[test]
    fn the_digit_grows_and_fades_as_the_originals() {
        assert_eq!(digit_look(0.0), (1.0, 255));
        assert_eq!(digit_look(0.25), (1.5, 235));
        assert_eq!(digit_look(0.5), (2.0, 180));
        assert_eq!(digit_look(0.75), (2.5, 97));
        assert_eq!(digit_look(1.0), (3.0, 0));
        let mut countdown = Countdown::new();
        countdown.step(INTERVAL * 0.5);
        assert!((countdown.phase() - 0.5).abs() < 1e-4);
        countdown.step(INTERVAL);
        assert!(
            (countdown.phase() - 0.5).abs() < 1e-3,
            "{}",
            countdown.phase()
        );
    }

    /// `r3_gauge_vectors.py`'s English vectors for `0x577240`.
    #[test]
    fn times_print_as_the_originals() {
        for (ticks, flags, text) in [
            (0, 0, "0.00"),
            (0, 4, "0.00"),
            (0, 10, "+0.00"),
            (39, 0, "0.00"),
            (40, 4, "0.01"),
            (40, 10, "+0.01"),
            (4000, 0, " 1.00"),
            (4000, 10, "+1.00"),
            (40000, 4, "10.00"),
            (40000, 10, "+10.00"),
            (240_000, 4, " 1:00.00"),
            (240_000, 10, "+1:00.00"),
            (2_400_000, 0, "10:00.00"),
            (2_400_000, 10, "+10:00.00"),
            (14_400_000, 4, " 1h:00:00"),
            (14_400_000, 10, "+1h:00:00"),
            (40000, 1, "-10.0"),
        ] {
            assert_eq!(time_text(ticks, flags), text, "{ticks} {flags}");
        }
        assert_eq!(time_text(ticks(65.23), 4), " 1:05.23");
        assert_eq!(time_text(0x7FFF_FFFF, 4), "0.00");
    }

    /// `0x576D30`'s templates by the language's id, read off the exe: the
    /// string each branch copies, and the times as each language prints
    /// them.
    #[test]
    fn times_take_their_language_s_template() {
        use crate::language::Language;
        let at = |text: &str, language: Language| (text.to_string(), language);
        let cases = [
            (ticks(65.23), 4, at(" 1:05,23", Language::Spanish)),
            (ticks(65.23), 4, at(" 1:05,23", Language::Dutch)),
            (ticks(65.23), 4, at(" 1.05,23", Language::Swedish)),
            (ticks(65.23), 4, at(" 1.05,23", Language::Danish)),
            (ticks(65.23), 4, at(" 1:05.23", Language::German)),
            (ticks(65.23), 4, at(" 1:05.23", Language::Korean)),
            (ticks(5.5), 0, at(" 5,50", Language::Danish)),
            (ticks(5.5), 0, at(" 5.50", Language::French)),
            (40, 4, at("0,01", Language::Spanish)),
            (14_400_000, 4, at(" 1:00:00", Language::German)),
            (14_400_000, 4, at(" 1:00:00", Language::Italian)),
            (14_400_000, 4, at(" 1.00:00", Language::Dutch)),
            (14_400_000, 4, at(" 1.00.00", Language::Swedish)),
            (14_400_000, 4, at(" 1h:00:00", Language::English)),
        ];
        for (ticks, flags, (text, language)) in cases {
            assert_eq!(time_text_in(ticks, flags, language), text, "{language:?}");
        }
    }

    /// `r3_position_suffix.py`: 1st, 2nd, 3rd, 4th, 10th, 20th.
    #[test]
    fn positions_take_their_suffix() {
        assert_eq!(ordinal_key(1), 0xBC4C_E12F);
        assert_eq!(ordinal_key(2), 0x63EB_6A03);
        assert_eq!(ordinal_key(3), 0xBD49_8562);
        assert_eq!(ordinal_key(4), 0x4657_3B3F);
        assert_eq!(ordinal_key(10), 0xBCDD_9448);
        assert_eq!(ordinal_key(20), 0x7447_C0E3);
    }

    /// A lap's time held 3 s in the box and 2 s at the centre; the first
    /// lap never a best, a later one when no slower.
    #[test]
    fn a_finished_lap_shows_its_time() {
        let mut board = LapBoard::default();
        assert_eq!(board.shown(5.0, None), None);
        assert_eq!(board.shown(5.0, Some(4.0)), Some(4.0));
        assert_eq!(board.notice(5.0), None);
        board.lap(70.0, 65.0, 65.0);
        assert_eq!(
            board.notice(71.0),
            Some((false, 65.0)),
            "the first is no best"
        );
        assert_eq!(board.shown(72.9, Some(2.9)), Some(65.0));
        assert_eq!(board.shown(73.1, Some(3.1)), Some(3.1));
        assert_eq!(board.notice(72.1), None);
        board.lap(133.0, 63.0, 63.0);
        assert_eq!(board.notice(134.0), Some((true, 63.0)));
        board.lap(200.0, 67.0, 63.0);
        assert_eq!(board.notice(200.5), Some((false, 67.0)));
    }

    /// The HUD's objects by name: the countdown's digit, GO! and its end;
    /// the boxes' text and the time box under the laps.
    #[test]
    fn the_boxes_carry_the_race() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = Strings::parse(&english);
        let mut countdown = Countdown::new();
        countdown.step(0.1);
        let view = View {
            countdown: Some(countdown),
            laps: Some((1, 10)),
            completed: None,
            leaderboard: false,
            lap_time: None,
            notice: None,
            position: (1, 1),
            stats: None,
            drift: None,
        };
        let centre_changes = centre(&view, &strings);
        let count = &centre_changes.by_hash[&COUNTDOWN_TEXT];
        assert_eq!(count.text.as_deref(), Some("3"));
        assert_eq!(count.hidden, None);
        assert_eq!(
            centre_changes.by_hash[&feng_hash("LAP_TIME_TITLE")].hidden,
            Some(true)
        );
        let right_changes = right(&view, &strings);
        let text = |name: &str| right_changes.by_hash[&feng_hash(name)].text.clone();
        assert_eq!(text("LAPNUMBER").as_deref(), Some(" 1"));
        assert_eq!(text("NUMBERLAPS").as_deref(), Some("/10"));
        assert_eq!(text("NUMBERRACERS").as_deref(), Some("/1"));
        assert_eq!(text("CURRENTLAPTIME").as_deref(), Some("--:--.--"));
        assert!(right_changes.only.as_ref().unwrap().contains(&LAP_GROUP));
        countdown.step(3.0 * INTERVAL);
        let go = centre(
            &View {
                countdown: Some(countdown),
                ..view
            },
            &strings,
        );
        assert_eq!(go.by_hash[&COUNTDOWN_TEXT].text.as_deref(), Some("GO!"));
        countdown.step(INTERVAL * 1.1);
        let gone = centre(
            &View {
                countdown: Some(countdown),
                ..view
            },
            &strings,
        );
        assert_eq!(gone.by_hash[&COUNTDOWN_TEXT].hidden, Some(true));
        let sprint = right(
            &View {
                laps: None,
                lap_time: Some(12.5),
                ..view
            },
            &strings,
        );
        assert!(!sprint.only.as_ref().unwrap().contains(&LAP_GROUP));
        assert_eq!(
            sprint.by_hash[&feng_hash("CURRENTLAPTIME")].text.as_deref(),
            Some("12.50")
        );
        // A sprint's box (`0x4AA1B0` with `0x89E7B4`): "Completed" and the
        // share of the route, truncated, `LapNumber` hidden; Lap Info off
        // takes it away as it does the laps.
        let completed = right(
            &View {
                laps: None,
                completed: Some(0.579),
                lap_time: Some(12.5),
                ..view
            },
            &strings,
        );
        assert!(completed.only.as_ref().unwrap().contains(&LAP_GROUP));
        assert_eq!(
            completed.by_hash[&feng_hash("NUMBERLAPS")].text.as_deref(),
            Some(" 57%")
        );
        assert_eq!(
            completed.by_hash[&feng_hash("LAPTEXT")].text.as_deref(),
            Some("Completed")
        );
        assert_eq!(
            completed.by_hash[&feng_hash("LAPNUMBER")].hidden,
            Some(true)
        );
        assert_eq!(completed_text(-0.2), "  0%");
        // The downhill drifts, laps or not; their neighbours by the laps.
        assert!(shows_completed(4174, false) && shows_completed(4179, false));
        assert!(!shows_completed(4173, false) && !shows_completed(4180, false));
        assert!(shows_completed(4001, true));
        assert_eq!((4174, 4179), (0x104E, 0x1053));
        assert_eq!(completed_text(1.0), "100%");
        let mut off = completed.clone();
        apply_options(&mut off, true, false);
        assert!(!off.only.as_ref().unwrap().contains(&LAP_GROUP));
        // The time box under the laps without the board, under the board
        // with it (`0x4CA090`).
        let script = |changes: &Changes| changes.by_hash[&feng_hash("BESTTIMECOUNTER")].script;
        assert_eq!(script(&completed), Some((feng_hash(LEADER_OFF), 0.0)));
        let boarded = right(
            &View {
                leaderboard: true,
                ..view
            },
            &strings,
        );
        assert_eq!(script(&boarded), Some((feng_hash(LEADER_ON), 0.0)));
        assert_eq!(feng_hash(LEADER_ON), 0x0B16_3269);
        assert_eq!(feng_hash(LAP_INFO_OFF), 0xC45E_AAC3);
        // Options > Player: Race Position and Lap Info off each take their
        // boxes away, and both leave nothing.
        let picked = |position: bool, laps: bool| {
            let mut changes = right(&view, &strings);
            apply_options(&mut changes, position, laps);
            changes.only.unwrap()
        };
        let no_place = picked(false, true);
        assert!(!no_place.contains(&feng_hash("POSITION")) && no_place.contains(&LAP_GROUP));
        let no_laps = picked(true, false);
        assert!(no_laps.contains(&feng_hash("POSITION")));
        assert!(!no_laps.contains(&LAP_GROUP) && !no_laps.contains(&feng_hash("BESTTIMECOUNTER")));
        // Both off, nothing: a drift's foot is in no feature's list.
        assert!(picked(false, false).is_empty());
        assert_eq!(feng_hash("Leader_bottom"), LEADER_BOTTOM);
    }

    /// `HUD_Drift`'s board foot, in the package yet drawn by nothing the
    /// race's boxes ask for; `StylePointsGroup` an empty group with none of
    /// the four places `0x4CA090` asks of it (`LapInfoOnLeaderOn` and the
    /// rest), so those calls move nothing.
    #[test]
    fn the_drift_boards_foot_is_never_drawn() {
        let Ok(raw) = std::fs::read("../nfsu2/GLOBAL/InGameDrift.bun") else {
            return;
        };
        let Some(drift) = crate::feng::packages(&raw)
            .into_iter()
            .find(|(each, _)| each.eq_ignore_ascii_case("HUD_Drift.fng"))
            .map(|(_, body)| crate::feng::Package::parse(&body))
        else {
            return;
        };
        let foot = drift
            .objects
            .iter()
            .find(|object| object.hash == LEADER_BOTTOM)
            .expect("HUD_Drift's Leader_bottom");
        // Shown as the package has it, so only the build's hiding keeps it
        // out: under none of the picked objects.
        assert_eq!(foot.flags & crate::feng::FLAG_INVISIBLE, 0);
        assert!(foot.parent.is_none());
        let points = drift
            .objects
            .iter()
            .position(|object| object.hash == feng_hash("StylePointsGroup"))
            .expect("StylePointsGroup");
        let group = &drift.objects[points];
        for name in [
            "LapInfoOnLeaderOn",
            "LapInfoOnLeaderOff",
            "LapInfoOffLeaderOn",
            "LapInfoOffLeaderOff",
        ] {
            assert!(group.script(feng_hash(name)).is_none(), "{name}");
        }
        assert!(drift
            .objects
            .iter()
            .all(|object| object.parent != Some(group.guid)));
    }

    /// A test run's panel takes the place and laps' corner: only its group,
    /// the G rows as `%$2.2f`, the times in the race's format.
    #[test]
    fn a_test_runs_panel_shows_the_g_meter() {
        let strings = Strings::default();
        let panel = right(
            &View {
                countdown: None,
                laps: Some((2, 10)),
                completed: None,
                leaderboard: false,
                lap_time: Some(15.5),
                notice: None,
                position: (1, 1),
                stats: Some(Stats {
                    best_lap: None,
                    current_g: 0.209_999_99,
                    maximum_g: 1.199_999_9,
                    heading: STREET_X_KEY,
                }),
                drift: None,
            },
            &strings,
        );
        let text = |hash: u32| panel.by_hash[&hash].text.clone();
        assert_eq!(panel.only, Some([STATS_GROUP].into_iter().collect()));
        assert_eq!(text(STATS_CURRENT_G).as_deref(), Some("0.21"));
        assert_eq!(text(STATS_MAX_G).as_deref(), Some("1.20"));
        assert_eq!(text(STATS_TIME).as_deref(), Some("15.50"));
        // No best prints as zeros (`0x577240` of 0 ticks).
        assert_eq!(text(STATS_BEST_LAP).as_deref(), Some("0.00"));
        for hash in STATS_UNLISTED {
            assert_eq!(panel.by_hash[&hash].hidden, Some(true));
        }
        assert!(!panel.by_hash.contains_key(&feng_hash("LAPNUMBER")));
    }

    /// The panels as the packages draw them: the mode's name over the rows,
    /// and nothing of the pieces no list of the original's holds.
    #[test]
    fn a_test_runs_panel_draws_its_listed_pieces_alone() {
        let Some((mut fonts, strings)) = crate::feng::rest_check::fonts_and_strings() else {
            return;
        };
        // The heading's font is the language file's.
        let english = std::fs::read("../nfsu2/LANGUAGES/English.bin").unwrap();
        fonts.extend(crate::feng::language_fonts(&english));
        let laps = |heading: u32| {
            stats_panel(
                &Stats {
                    best_lap: None,
                    current_g: 0.0,
                    maximum_g: 0.0,
                    heading,
                },
                None,
                &strings,
            )
        };
        let drift = crate::test_panel::drift_panel(&[0.0], 0.0, 0.0, &strings);
        for (bundle, name, changes, heading) in [
            (
                "GLOBAL/InGameFreeRoam.bun",
                "HUD_SingleRace.fng",
                laps(CIRCUIT_KEY),
                "Circuit",
            ),
            (
                "GLOBAL/InGameRace.bun",
                "HUD_Short_Track.fng",
                laps(STREET_X_KEY),
                "Street X",
            ),
            ("GLOBAL/InGameDrift.bun", "HUD_Drift.fng", drift, "Drift"),
        ] {
            let Some(package) = crate::feng::rest_check::package(bundle, name) else {
                return;
            };
            assert_eq!(
                changes.by_hash[&STATS_HEADING].text.as_deref(),
                Some(heading),
                "{name}"
            );
            let drawn = crate::feng::quads(&package, &changes, &fonts, &strings);
            let of = |hash: u32| {
                drawn
                    .iter()
                    .filter(|quad| package.objects[quad.object].hash == hash)
                    .count()
            };
            assert!(of(STATS_HEADING) > 0, "{name}");
            assert!(of(0xB2D2_E745) > 0, "{name}");
            for hash in STATS_UNLISTED {
                assert_eq!(of(hash), 0, "{name} {hash:08X}");
            }
        }
    }

    /// The names hash to the package's objects (`r3_hud_singlerace.tsv`).
    #[test]
    fn an_intro_scenes_interval_sets_the_counts() {
        // `IntroNis08`: the countdown frame 260 less the start 180, over
        // three counts of 30 frames a second.
        let interval = (260.0f32 / 30.0 - 6.0) / 3.0;
        let mut countdown = Countdown::with_interval(interval);
        assert_eq!(countdown.display(), 3);
        countdown.step(interval * 1.5);
        assert_eq!(countdown.display(), 2);
        assert!((countdown.phase() - 0.5).abs() < 1.0e-4);
        assert!(!countdown.step(interval * 1.4));
        assert!(countdown.step(interval * 0.2));
        assert!(!countdown.holds());
        // A count of nothing keeps the default.
        assert_eq!(Countdown::with_interval(0.0), Countdown::new());
    }

    #[test]
    fn the_objects_are_the_packages() {
        assert_eq!(feng_hash("POSITION"), 0xE843_4EB4);
        assert_eq!(feng_hash("POSITIONBACKING"), 0x4113_01E3);
        assert_eq!(feng_hash("BESTTIMECOUNTER"), 0x54BE_67BC);
        assert_eq!(feng_hash("LAP_TIME_TITLE"), 0x2246_5E2B);
        assert_eq!(feng_hash("LAP_TIME_TEXT"), 0x565F_28AE);
        assert_eq!(feng_hash("CURRENTLAPTIME"), 0x30D9_802E);
        assert_eq!(feng_hash("LEADEROFF"), 0x6DDC_7EC7);
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// the race HUD's boxes, a test run's panels, the countdown, the lap's
    /// notice, the race-over and finish messages and the wrong-way flag on
    /// each race package draw differently only where the rest moves or
    /// hides as the PC's and the code does not show; the boxes' place and
    /// the finish's message are seen.
    #[test]
    fn the_hud_draws_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let mut failures = Vec::new();
        for (bundle, name) in [
            ("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng"),
            ("GLOBAL/InGameRace.bun", "HUD_Short_Track.fng"),
            ("GLOBAL/InGameDrift.bun", "HUD_Drift.fng"),
            ("GLOBAL/InGameDrag.bun", "HUD_Drag.fng"),
        ] {
            let package = package(bundle, name).expect(name);
            let mut countdown = Countdown::new();
            countdown.step(1.0);
            let view = |stats: Option<Stats>, drift: Option<(f32, f32, f32)>| View {
                countdown: Some(countdown),
                laps: Some((2, 3)),
                completed: None,
                leaderboard: false,
                lap_time: Some(41.5),
                notice: Some((true, 40.25)),
                position: (2, 4),
                stats,
                drift,
            };
            let stats = Stats {
                best_lap: Some(40.25),
                current_g: 0.5,
                maximum_g: 1.2,
                heading: CIRCUIT_KEY,
            };
            let mut screens = vec![
                right(&view(None, None), &strings),
                right(&view(Some(stats), None), &strings),
                right(&view(None, Some((1_200.0, 600.0, 3.5))), &strings),
                centre(&view(None, None), &strings),
                finished(2, 4, 4_000, None, 1.0, &strings),
                finished(1, 1, 0, Some(12_345.0), 0.3, &strings),
            ];
            screens.extend(race_over(8, 1.0, &strings));
            let mut flag = WrongWay::default();
            flag.step(true, 0.0);
            screens.extend(flag.changes(2.0, &package));
            flag.step(false, 2.0);
            screens.extend(flag.changes(2.1, &package));
            for changes in &screens {
                failures.extend(unexplained(&package, changes, &fonts, &strings, &[]));
            }
            let drawn = crate::feng::quads(&package, &screens[0], &fonts, &strings);
            let seen = |object: &str| {
                let at = package.named(object);
                drawn
                    .iter()
                    .any(|quad| at.contains(&quad.object) && quad.colours[0][3] > 0)
            };
            if name != "HUD_Drag.fng" {
                assert!(seen("RACEPOSITIONNUMBER"), "{name}: the place");
            }
            let drawn = crate::feng::quads(&package, &screens[4], &fonts, &strings);
            let message = package.named("RACEOVERMESSAGE");
            assert!(
                drawn
                    .iter()
                    .any(|quad| message.contains(&quad.object) && quad.colours[0][3] > 0),
                "{name}: the finish's message"
            );
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
