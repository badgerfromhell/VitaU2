//! The tuning's drag and drift test runs' live stats panels (item 183,
//! research note N78, `tools/research-next/n78_handover_spec.json`,
//! `n78_live_spec.json`, `n78_sources_spec.json`).
//!
//! Feature `0x800` (N3) shows the panel in a test run alone; `0x4DAF10` binds
//! the drag's rows when the race is a drag (`0x89E7D8` or `0x890108`), the
//! drift's when a drift. `HUD_Drag` and `HUD_Drift` carry the panel as the
//! circuit's (`0xD292009B`, its rows' labels `0xC8D50791..93` and values
//! `0xF3828848..4A`), each row a callback:
//!
//! - **Drag** (`0x4C9B40`, `0x4C9A90`, `0x4C9AF0`): Burnout Distance
//!   (`P+0x1C8`, `%$2.1f`, metres or times 3.3 feet, the units object
//!   `0x32EEE5FB`), the 0-to-60 time (`P+0x1A8`, its label's computed key
//!   absent from English, so the package's own "0-60:" stands) and the
//!   400 m or quarter mile time (`P+0x1B4`); beside them the speed (`%3d`)
//!   and its units, and three one-shot notices in "Tuning Message"
//!   (`0x4C9CE0`: the quarter, then the 0-to, then the burnout, each with
//!   `ZoomIn`).
//! - **Drift** (`0x4C9BE0`, `0x4C9C20`, `0x4C9C70`): the best lap's points
//!   (the most of the 21 lap scores, `%$d`), the best drift (the scorer's
//!   `+0x44`, `%$d`) and the longest drift (`+0x40` seconds, as ticks in
//!   flags 0).
//!
//! The heading's label is the mode's name, "Drag" or "Drift"
//! (`0x4DB055`, `0x4DB30F`), over the package's "Drag Stats".
//!
//! The samplers (`0x5F7410`, from `0x6016A0`): the 0-to-60 at the first
//! positive tick the speed (`car+0x42C`) times 2.237 reaches 60, in either
//! units (the metric label reads the same sample); the quarter at 400 m
//! along the route (`0x5F7513`: from the start line along the drag's route,
//! N84, or along the strip where its paths give none), its ticks and speed
//! once; the burnout
//! (`0x5F770B`) waiting at -1, armed at 0 while the driven wheels' mean slip
//! (`0x592870`, `C+0x3B4`) is over 0.5 within 5 s of the start, and the
//! distance driven (`car+0x410`) once it falls under 0.5.
use crate::feng::Changes;
use crate::language::Strings;
use crate::race_hud::time_text;

/// The panel's group.
pub const PANEL_GROUP: u32 = 0xD292_009B;
/// The heading's keys, "Drag" and "Drift".
const DRAG_KEY: u32 = 0x3510_2EDF;
const DRIFT_KEY: u32 = 0xD716_2CFA;
const LABELS: [u32; 3] = [0xC8D5_0791, 0xC8D5_0792, 0xC8D5_0793];
const VALUES: [u32; 3] = [0xF382_8848, 0xF382_8849, 0xF382_884A];
/// The drag rows' units; only the first's is shown (`0x4DAF10`).
const UNITS: [u32; 3] = [0x32EE_E5FB, 0x32EE_E5FC, 0x32EE_E5FD];
/// The drag panel's speed and its units.
const SPEED: u32 = 0x72F6_8CC9;
const SPEED_UNITS: u32 = 0x29F9_1C7C;
/// "Tuning Message", the drag's notices (feature `0x34`).
pub const NOTICE: u32 = 0xD1B1_5E68;
/// `0x51CF70`'s script, `ZoomIn`.
pub const ZOOM_IN: u32 = 0x8AB8_3EDB;

const BURNOUT_DISTANCE: u32 = 0x823B_1FD8;
const FEET: u32 = 0xCE8E_DAB8;
/// `0x43DB50`'s keys for "0 to 60 Time:" and "0 to 100 Time:": in no
/// language file, so the package's text stays.
const ZERO_TO: [u32; 2] = [0x18C1_4461, 0x3F55_1A8C];
const QUARTER_MILE_TIME: u32 = 0xC93F_1717;
const METRES_400_TIME: u32 = 0xE591_119D;
const KMH: u32 = 0x8569_A25F;
const MPH: u32 = 0x8569_AB44;
const QUARTER_NOTICE: u32 = 0x761E_08CE;
const METRES_400_NOTICE: u32 = 0xC76C_65B4;
const ZERO_TO_NOTICE: u32 = 0xB6BB_5E46;
const BURNOUT_NOTICE: u32 = 0xC35E_2357;
const BEST_LAP: u32 = 0x7A04_C109;
const BEST_DRIFT: u32 = 0x0DB1_A145;
const LONGEST_DRIFT: u32 = 0x58B8_DF93;

/// `0x78426C`, `0x7904FC`: metres a second to miles and kilometres an hour.
pub const MPH_PER_MS: f32 = 2.237;
pub const KMH_PER_MS: f32 = 3.6;
/// `0x790AF4`: the live row's feet a metre.
const FEET_PER_METRE: f32 = 3.3;
/// `0x787590`, `0x78A54C`.
const SIXTY: f32 = 60.0;
const QUARTER_METRES: f32 = 400.0;
/// `0x7843E8`, `0x7A5694`: the burnout arms only so long after the start,
/// over this mean slip, and is taken under it.
const BURNOUT_ARM_SECONDS: f32 = 5.0;
const BURNOUT_SLIP: f32 = 0.5;
/// `0x784268`.
const SECONDS_PER_TICK: f32 = 0.000_250_000_01;

/// An unset tick field (`0` or `0x7FFFFFFF`).
fn unset(ticks: i64) -> bool {
    ticks == 0 || ticks == 0x7FFF_FFFF
}

/// A drag test run's samples (`P+0x1A8`, `+0x1B0`, `+0x1B4`, `+0x1C8`) and
/// its notices seen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drag {
    pub zero_to: i64,
    pub quarter_ticks: i64,
    pub quarter_speed: f32,
    pub burnout: f32,
    pub seen: [bool; 3],
}

impl Default for Drag {
    fn default() -> Self {
        Drag {
            zero_to: 0,
            quarter_ticks: 0,
            quarter_speed: -1.0,
            burnout: -1.0,
            seen: [false; 3],
        }
    }
}

/// `0x5F75AA`'s 0-to-60: the first positive tick the speed reaches it, the
/// product kept wide (26.821636 m/s is under 60).
pub fn zero_to(old: i64, ticks: i64, speed: f32) -> i64 {
    if unset(old) && ticks > 0 && f64::from(speed) * f64::from(MPH_PER_MS) >= f64::from(SIXTY) {
        ticks
    } else {
        old
    }
}

/// `0x5F770B`: the burnout's state, -1 waiting, 0 armed, the distance once
/// taken; `slips` the wheels' along, `active` the driven ones, `racing`
/// the race's state 4 and its kind not 7. With no wheel the original's
/// unordered compares neither arm nor take.
pub fn burnout(
    old: f32,
    ticks: i64,
    slips: &[f32; 4],
    active: &[bool; 4],
    distance: f32,
    racing: bool,
) -> f32 {
    if old > 0.0 || !racing {
        return old;
    }
    let mut total = 0.0f32;
    let mut count = 0u32;
    for (slip, &on) in slips.iter().zip(active) {
        if on {
            total += *slip;
            count += 1;
        }
    }
    if count == 0 {
        return old;
    }
    let mean = f64::from(total) / f64::from(count);
    if old < 0.0 {
        let late = ticks as f32 * SECONDS_PER_TICK >= BURNOUT_ARM_SECONDS;
        if !late && mean > f64::from(BURNOUT_SLIP) {
            0.0
        } else {
            old
        }
    } else if mean < f64::from(BURNOUT_SLIP) {
        distance
    } else {
        old
    }
}

/// A notice for "Tuning Message": its text, shown with `ZoomIn`.
#[derive(Clone, Debug, PartialEq)]
pub struct Notice(pub String);

impl Drag {
    /// One step of the samplers: `ticks` since GO, the speed along the car,
    /// the metres along the strip, the wheels' slips, the driven wheels and
    /// the distance driven.
    pub fn step(
        &mut self,
        ticks: i64,
        speed: f32,
        along: f32,
        slips: &[f32; 4],
        active: &[bool; 4],
        distance: f32,
    ) {
        self.zero_to = zero_to(self.zero_to, ticks, speed);
        if self.quarter_speed < 0.0 && along.abs() >= QUARTER_METRES {
            self.quarter_speed = speed;
            self.quarter_ticks = ticks;
        }
        self.burnout = burnout(self.burnout, ticks, slips, active, distance, true);
    }

    /// `0x4C9CE0`'s notices, each once, in its order: the quarter at 400 m
    /// (its speed raw, as the original prints it), the 0-to once timed, the
    /// burnout once taken; the last one wins the frame. Each template and
    /// the feet's word as `0x4FFA80` reads it (`Strings::resolve`), the
    /// default string where a file lacks it.
    pub fn notices(&mut self, along: f32, kmh: bool, strings: &Strings) -> Option<Notice> {
        let mut shown = None;
        if !self.seen[0] && along.abs() >= QUARTER_METRES {
            self.seen[0] = true;
            let key = if kmh {
                METRES_400_NOTICE
            } else {
                QUARTER_NOTICE
            };
            shown = Some(printf(
                strings.resolve(key),
                &[
                    Arg::Text(time_text(self.quarter_ticks, 0)),
                    Arg::Float(self.quarter_speed.max(0.0)),
                ],
            ));
        }
        if !self.seen[1] && !unset(self.zero_to) {
            self.seen[1] = true;
            shown = Some(printf(
                strings.resolve(ZERO_TO_NOTICE),
                &[
                    Arg::Int(if kmh { 100 } else { 60 }),
                    Arg::Text(time_text(self.zero_to, 4)),
                ],
            ));
        }
        if !self.seen[2] && self.burnout > 0.0 {
            self.seen[2] = true;
            let (value, unit) = burnout_units(self.burnout, kmh, strings);
            shown = Some(printf(
                strings.resolve(BURNOUT_NOTICE),
                &[Arg::Float(value), Arg::Text(unit)],
            ));
        }
        shown.map(Notice)
    }
}

/// The burnout in the units shown: metres, or 3.3 feet each.
fn burnout_units(metres: f32, kmh: bool, strings: &Strings) -> (f32, String) {
    let metres = metres.max(0.0);
    if kmh {
        // The metric unit is a literal in every language (`0x4C9CE0`
        // pushes `0x790AF8`, "m"), the imperial one a key.
        (metres, "m".to_string())
    } else {
        (
            (f64::from(metres) * f64::from(FEET_PER_METRE)) as f32,
            strings.resolve(FEET).to_string(),
        )
    }
}

/// The drag panel's rows, the speed (metres a second) and its units.
pub fn drag_panel(drag: &Drag, speed: f32, kmh: bool, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    let mut set = |hash: u32, text: String| {
        changes.by_hash.entry(hash).or_default().text = Some(text);
    };
    if let Some(text) = strings.get(DRAG_KEY) {
        set(crate::race_hud::STATS_HEADING, text.to_string());
    }
    if let Some(text) = strings.get(BURNOUT_DISTANCE) {
        set(LABELS[0], text.to_string());
    }
    let (value, unit) = burnout_units(drag.burnout, kmh, strings);
    set(VALUES[0], crate::g_meter::text_places(value, 1));
    set(UNITS[0], unit);
    if let Some(text) = strings.get(ZERO_TO[usize::from(kmh)]) {
        set(LABELS[1], text.to_string());
    }
    set(VALUES[1], time_text(drag.zero_to, 4));
    if let Some(text) = strings.get(if kmh {
        METRES_400_TIME
    } else {
        QUARTER_MILE_TIME
    }) {
        set(LABELS[2], text.to_string());
    }
    set(VALUES[2], time_text(drag.quarter_ticks, 4));
    let factor = if kmh { KMH_PER_MS } else { MPH_PER_MS };
    set(SPEED, format!("{:3}", (speed * factor) as i32));
    if let Some(text) = strings.get(if kmh { KMH } else { MPH }) {
        set(SPEED_UNITS, text.to_string());
    }
    for hidden in &UNITS[1..] {
        changes.by_hash.entry(*hidden).or_default().hidden = Some(true);
    }
    // The panel has the speed, so a test run's gauges hide theirs
    // (`0x4C71DB`).
    for name in ["3RDPERSONSPEED", "3RDPERSONSPEEDUNITS"] {
        changes.object(name).hidden = Some(true);
    }
    changes.only = Some([PANEL_GROUP].into_iter().collect());
    changes
}

/// The drift panel's rows: the best lap's points (the most of the lap
/// scores, none under 0), the best drift and the longest drift's seconds.
pub fn drift_panel(laps: &[f32], best: f32, longest: f32, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    let mut set = |hash: u32, text: String| {
        changes.by_hash.entry(hash).or_default().text = Some(text);
    };
    if let Some(text) = strings.get(DRIFT_KEY) {
        set(crate::race_hud::STATS_HEADING, text.to_string());
    }
    let best_lap = laps.iter().fold(0.0f32, |most, &lap| most.max(lap));
    for (row, key) in [BEST_LAP, BEST_DRIFT, LONGEST_DRIFT]
        .into_iter()
        .enumerate()
    {
        if let Some(text) = strings.get(key) {
            set(LABELS[row], text.to_string());
        }
    }
    set(VALUES[0], crate::feng::money(best_lap as u32));
    set(VALUES[1], crate::feng::money(best.max(0.0) as u32));
    let ticks = (f64::from(longest) * 4000.0 + 0.5) as i64;
    set(VALUES[2], time_text(ticks, 0));
    crate::race_hud::hide_unlisted(&mut changes);
    changes.only = Some([PANEL_GROUP].into_iter().collect());
    changes
}

/// The finish's labels (`0x4BF4D0`), imperial then metric, each fetched
/// with the default string where a file lacks it (`0x4FFA80`).
const FINISH_LABELS: [(u32, u32); 5] = [
    (0x1A09_BEF9, 0x365D_C8E2),
    (0x49FD_5DCB, 0x1C6F_2A82),
    (0xBCF1_255F, 0xAA46_1724),
    (0xC431_600C, 0xC431_600C),
    (0x5D30_4669, 0x5D30_4669),
];
/// "TEST RUN".
const TEST_RUN: u32 = 0x6950_EC05;
/// "DRAG RACE PERFORMANCE".
const PERFORMANCE: u32 = 0xF77E_6402;
/// `0x784258 x 0x7950B8`: the finish's feet a metre (100 x 1/26.4), not
/// the live row's 3.3.
const FINISH_FEET_PER_METRE: f64 = 100.0 * 0.037_878_787_878_787_87;

/// `%$3.2f` of the finish's values, its sign kept (a burnout never taken
/// stays -1).
fn signed_places(value: f32) -> String {
    if value < 0.0 {
        format!("-{}", crate::g_meter::text_places(-value, 2))
    } else {
        crate::g_meter::text_places(value, 2)
    }
}

/// The finish's units (`0x4BF4D0`, `0x83AA1A` the metric switch): the
/// speeds' `PRS_KMH` or `PRS_MPH`, the burnout's `PRS_METRES` or
/// `PRS_FEET`, each fetched with the default string where a file lacks it
/// (`0x4FFA80`).
pub fn finish_units(kmh: bool) -> (u32, u32) {
    if kmh {
        (0xE74B_7E13, 0xF0AE_B103)
    } else {
        (0xE74B_86F8, 0xD0B8_6077)
    }
}

/// The finish's five values: the 0-to time, the quarter's time, its speed,
/// the burnout and the top speed (`0x4BF4D0` on the frozen first result,
/// `0x850478`), each as printed.
pub fn finish_values(drag: &Drag, top: f32, kmh: bool, strings: &Strings) -> [String; 5] {
    // `%$3.2f %s` (`0x7950C0`) with the unit by its key (`0x4FFA80`).
    let unit = |key: u32| strings.resolve(key);
    let speed = |mps: f32| -> String {
        let factor = if kmh { KMH_PER_MS } else { MPH_PER_MS };
        format!(
            "{} {}",
            signed_places((f64::from(mps) * f64::from(factor)) as f32),
            unit(finish_units(kmh).0)
        )
    };
    let burnout = if kmh {
        format!(
            "{} {}",
            signed_places(drag.burnout),
            unit(finish_units(kmh).1)
        )
    } else {
        format!(
            "{} {}",
            signed_places((f64::from(drag.burnout) * FINISH_FEET_PER_METRE) as f32),
            unit(finish_units(kmh).1)
        )
    };
    [
        time_text(drag.zero_to, 0),
        time_text(drag.quarter_ticks, 0),
        speed(drag.quarter_speed.max(0.0)),
        burnout,
        speed(top),
    ]
}

/// A drag test run's finish (`0x4E9640` for a special test run's drag,
/// `0x4BF4D0`): `UI_PostRaceResults.fng` headed "TEST RUN", five rows of a
/// label and a value in place of the racers'. The Race Stats button
/// (`GROUP_BUTTON1`) stays hidden: its `INIT` chains to `HIDE` and only the
/// other branch shows it, though `PAD_BUTTON1` still opens the page
/// (`0x4E9ADC`).
pub fn drag_finish(drag: &Drag, top: f32, kmh: bool, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    changes.object("HEADER_TEXT").text = Some(strings.resolve(TEST_RUN).to_string());
    // The racers' columns' headers (`0x4A3F89..0x4A3FD2`): the first names
    // the table, the other two hidden.
    changes.object("HEADER_TEXT_1").text = Some(strings.resolve(PERFORMANCE).to_string());
    for name in ["HEADER_TEXT_2", "HEADER_TEXT_3"] {
        changes.object(name).hidden = Some(true);
    }
    let values = finish_values(drag, top, kmh, strings);
    for (row, (&(imperial, metric), value)) in FINISH_LABELS.iter().zip(values).enumerate() {
        let n = row + 1;
        let key = if kmh { metric } else { imperial };
        let label = changes.object(&format!("PLAYER_DATA_{n}"));
        label.hidden = Some(false);
        label.text = Some(strings.resolve(key).to_string());
        let shown = changes.object(&format!("TIME_DATA_{n}"));
        shown.hidden = Some(false);
        shown.text = Some(value);
    }
    for n in 1..=6 {
        for name in ["RANKING_DATA", "Car_Data", "High_Light"] {
            changes.object(&format!("{name}_{n}")).hidden = Some(true);
        }
    }
    for name in [
        "PLAYER_DATA_6",
        "TIME_DATA_6",
        "OL_COUNTDOWN_TIMER",
        "ONLINE_DATA_01",
        "GROUP_BUTTON1",
    ] {
        changes.object(name).hidden = Some(true);
    }
    changes
}

/// A printf argument.
#[derive(Clone, Debug)]
pub enum Arg {
    Text(String),
    Int(i64),
    Float(f32),
}

/// The language's formats as `0x43E950` prints them: `%s`, `%d` (`%$d`
/// grouped), `%$w.pf` grouped at `p` places, `%%`; widths are not padded.
pub fn printf(format: &str, args: &[Arg]) -> String {
    let mut out = String::new();
    let mut args = args.iter();
    let mut chars = format.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        if chars.peek() == Some(&'%') {
            chars.next();
            out.push('%');
            continue;
        }
        let mut grouped = false;
        let mut places = None;
        let mut in_places = false;
        let kind = loop {
            match chars.next() {
                Some('$') => grouped = true,
                Some('.') => {
                    in_places = true;
                    places = Some(0usize);
                }
                Some(d) if d.is_ascii_digit() => {
                    if in_places {
                        places = Some(places.unwrap_or(0) * 10 + d as usize - '0' as usize);
                    }
                }
                other => break other,
            }
        };
        match (kind, args.next()) {
            (Some('s'), Some(Arg::Text(text))) => out.push_str(text),
            (Some('d'), Some(Arg::Int(n))) => {
                if grouped && *n >= 0 {
                    out.push_str(&crate::feng::money(*n as u32));
                } else {
                    out.push_str(&n.to_string());
                }
            }
            (Some('f'), Some(Arg::Float(v))) => {
                let places = places.unwrap_or(6);
                out.push_str(&if grouped {
                    crate::g_meter::text_places(*v, places)
                } else {
                    crate::g_meter::text_plain(*v, places)
                })
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The TEST RUN table: its header, five rows, the racers' columns, the
    /// online parts and the Race Stats button hidden (`0x4E9640`'s drag
    /// branch never shows `GROUP_BUTTON1` nor relabels its `RESTART`).
    #[test]
    fn the_finish_hides_the_stats_button() {
        let changes = drag_finish(&Drag::default(), 0.0, false, &Strings::default());
        let at = |name: &str| &changes.by_hash[&crate::feng::feng_hash(name)];
        // No file: the default string's text (`0x4FFA80`), none here.
        assert_eq!(at("HEADER_TEXT").text.as_deref(), Some(""));
        assert_eq!(at("HEADER_TEXT_1").text.as_deref(), Some(""));
        for n in 1..=5 {
            assert_eq!(at(&format!("PLAYER_DATA_{n}")).hidden, Some(false));
            assert_eq!(at(&format!("TIME_DATA_{n}")).hidden, Some(false));
        }
        for name in [
            "GROUP_BUTTON1",
            "OL_COUNTDOWN_TIMER",
            "ONLINE_DATA_01",
            "PLAYER_DATA_6",
            "RANKING_DATA_1",
            "Car_Data_1",
            "HEADER_TEXT_2",
            "HEADER_TEXT_3",
        ] {
            assert_eq!(at(name).hidden, Some(true), "{name}");
        }
        assert!(!changes
            .by_hash
            .contains_key(&crate::feng::feng_hash("RESTART")));
    }
}
