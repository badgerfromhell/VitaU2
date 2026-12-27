//! Quick Race's screens (research note N66, `tools/research-next/NEXT.md` "N66 —
//! main menu and Quick Race", `n66_handover_spec.json`; the packets
//! `n66_rows_spec.json`, `n66_actions_spec.json`, `n66_navigation_spec.json`,
//! `n66_flow_seed_spec.json`, `n66_registry_spec.json`,
//! `n66_options_spec.json`, `n66_admission_spec.json`,
//! `n66_racejoins_spec.json`): the race modes, the way between the screens,
//! the per-mode settings record and its option rows, and what a race takes
//! from them. The track list is `quick_race_tracks`'s, the car list
//! `quick_race_cars`'s.
//!
//! - **The modes** (`0x4B2D60`, [`MODE_ROWS`]): Circuit, Sprint, Drag,
//!   Drift, Street X, Underground Racing League and Free Run (Outrun in its
//!   place for sessions 4, 8 and `0x200`). Each row's Accept sets the kind
//!   (`0x83AAB4`: circuit 0, sprint 1, drag 2, drift 3, U.R.L. 4, outrun 8,
//!   free run 9, Street X 10) through `0x4B2C00`, which writes the kind's
//!   humans and opponents ([`select_kind`]); Free Run also sets track 4000
//!   forward. The builder clears the track record's `+8` (its Lap KO).
//! - **The way** (`0x4B2A80`, `0x4B2AF0`, `0x498220`..`0x4982B0`,
//!   `0x4FA470`; [`forward`], [`back`]): mode, track, options, car; Free
//!   Run mode to car. Accept and Back wait on the screen's dim script and
//!   take effect on its `0xE1FDE1D1` (`0x4B2B30`).
//! - **The record** (`0x83AAB4`, [`Settings`]): the kind, then a 20-byte
//!   row a kind from `+0x10`: humans, opponents, difficulty, traffic,
//!   catch-up, and the track record at `+0x18` (the track, its laps, its
//!   direction and Lap KO at `+8`); the outrun's two indices at `+0x108` and
//!   `+0x10C`.
//! - **The rows** (`0x4CCF60`, `0x4CD2D0`, `0x4CD530`, `0x4CD7A0`,
//!   `0x4B47B0`, `0x4B4A10`, `0x4CDA20`; [`option_rows`]): by the kind, the
//!   session and the track (its reverse flag `+0x86`, its drift type
//!   `+0x80`, its id).
//! - **The edits** (`0x4B37F0`..`0x4B41B2`, [`edit`]): Left (`0x9120409E`)
//!   and Right (`0xB5971BF1`) step a row's value; Lap KO forces three laps
//!   and three opponents whenever it ends on.
//! - **The race** (`0x53FC20`, [`RaceSetup`]): what the record gives the
//!   race's globals (`0x89E7A0`..`0x89E7F8`) for the race code (R1 to R6).
//!
//! - **The record's start** (`0x515800`, the profile's constructor
//!   `0x515AA0` calling it on `+0xD4`, [`Settings::initial`]): every kind
//!   one human, three opponents, Medium, Minimum traffic and catch-up on,
//!   then the kinds' own (the circuit's track 4021, Street X's 4601 and ten
//!   laps, Free Run's no opponents and no laps, and the rest).
//!
//! A track's laps the record leaves at 0 (the circuit's, U.R.L.'s) come in
//! at 0 until the Laps row is touched, which the race reads as one
//! ([`RaceSetup::of`]). `Settings::default()` is the record zeroed, the
//! profile's memory before its constructor; the front end starts from
//! [`Settings::initial`].

use crate::front_end::message;

pub const MODE_SELECT: &str = "UI_QRModeSelect.fng";
pub const MODE_OPTIONS: &str = "UI_QRModeOptions.fng";
pub const TRACK_SELECT: &str = "UI_QRTrackSelect.fng";
pub const CAR_SELECT: &str = "UI_QRCarSelect.fng";

/// The kinds (`0x83AAB4`).
pub mod kind {
    pub const CIRCUIT: u32 = 0;
    pub const SPRINT: u32 = 1;
    pub const DRAG: u32 = 2;
    pub const DRIFT: u32 = 3;
    pub const URL: u32 = 4;
    pub const OUTRUN: u32 = 8;
    pub const FREE_RUN: u32 = 9;
    pub const STREET_X: u32 = 10;
    /// The split-screen kind, its own row at `+0x100`.
    pub const SPLIT: u32 = 12;
}

/// The session (`0x850078`): Quick Race's is 2.
pub const SESSION: u32 = crate::front_end::session::QUICK_RACE;

/// One mode row: its icon, its label's key and the kind its Accept sets.
/// The label is the icon option's (`0x51F670(icon, label, 0)` in
/// `0x4B2D60`, drawn on `ICON_TITLE`): the file's text, the package's own
/// where a file lacks it; every language file holds the eight.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ModeRow {
    pub icon: u32,
    pub label: u32,
    pub kind: u32,
}

/// `0x4B2D60`'s rows for a local Quick Race (session 2).
pub const MODE_ROWS: [ModeRow; 7] = [
    ModeRow {
        icon: 0xE963_8D3E,
        label: 0x93FD_EE74,
        kind: kind::CIRCUIT,
    },
    ModeRow {
        icon: 0x2521_E5EB,
        label: 0xDCB9_F861,
        kind: kind::SPRINT,
    },
    ModeRow {
        icon: 0xAAAB_31E9,
        label: 0x3510_2EDF,
        kind: kind::DRAG,
    },
    ModeRow {
        icon: 0x0011_9144,
        label: 0xD716_2CFA,
        kind: kind::DRIFT,
    },
    ModeRow {
        icon: 0x9170_3AEF,
        label: 0x30DA_61E1,
        kind: kind::STREET_X,
    },
    ModeRow {
        icon: 0x3F64_95C5,
        label: 0xC786_C4E7,
        kind: kind::URL,
    },
    ModeRow {
        icon: 0x713D_99C1,
        label: 0x6F24_21B7,
        kind: kind::FREE_RUN,
    },
];

/// Outrun's row, in Free Run's place for sessions 4, 8 and `0x200`.
pub const OUTRUN_ROW: ModeRow = ModeRow {
    icon: 0x086C_74CB,
    label: 0x613D_3106,
    kind: kind::OUTRUN,
};

/// `0x4B2D60`: the rows for `session`.
pub fn mode_rows(session: u32) -> [ModeRow; 7] {
    let mut rows = MODE_ROWS;
    if matches!(session, 4 | 8 | 0x200) {
        rows[6] = OUTRUN_ROW;
    }
    rows
}

/// The track screen's race type (`0x4988C0`, from `0x4CE331`): its own
/// words by kind (the table at `0x498970`), fetched with the default string
/// (`0x4FFA50`) and set on `TRACK_TYPE` (`0x537B80`). U.R.L.'s is "URL
/// Race", not its row's "Underground Racing League"; Outrun's and the
/// kinds the table does not list are Circuit's.
pub fn type_label(kind: u32) -> u32 {
    match kind {
        kind::SPRINT => 0xDCB9_F861,
        kind::DRAG => 0x3510_2EDF,
        kind::DRIFT => 0xD716_2CFA,
        kind::URL => 0x75F9_03F4,
        kind::FREE_RUN => 0x6F24_21B7,
        kind::STREET_X => 0x30DA_61E1,
        _ => 0x93FD_EE74,
    }
}

/// Free Run's track (`0x4B2CF0`: the record's id 4000, forward).
pub const FREE_RUN_TRACK: u16 = 4000;

/// A kind's row of the record (`0x83AAC4 + 20 kind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct KindSettings {
    /// `+0x10`.
    pub humans: u8,
    /// `+0x11`.
    pub opponents: u8,
    /// `+0x12`: 0 easy, 1 medium, 2 hard.
    pub difficulty: u8,
    /// `+0x14`: none, minimum, moderate, maximum.
    pub traffic: u8,
    /// `+0x15`.
    pub catch_up: u8,
    /// `+0x18`: the track's id.
    pub track: u16,
    /// `+0x1A`.
    pub laps: u16,
    /// `+0x1C`: 0 forward, else reverse.
    pub direction: u32,
    /// `+0x20`: Lap KO.
    pub lap_ko: u8,
}

/// The record, the kinds 0 to 12 (`0x83AAB4`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Settings {
    pub kind: u32,
    pub kinds: [KindSettings; 13],
    /// `+0x108`, `+0x10C`: the outrun's points and time indices.
    pub outrun_wins: u32,
    pub outrun_time: u32,
}

impl Settings {
    /// The current kind's row (`0x5026F0` and its kin).
    pub fn current(&self) -> &KindSettings {
        &self.kinds[(self.kind as usize).min(12)]
    }

    pub fn current_mut(&mut self) -> &mut KindSettings {
        &mut self.kinds[(self.kind as usize).min(12)]
    }

    /// The record as a new profile makes it (`0x515800`): the kind 0; every
    /// row one human, three opponents, difficulty 1 (Medium), traffic 1
    /// (Minimum) and catch-up on (and `+0x13` 1, `+0x16` 0, which no row
    /// reads); then the circuit on track 4021, the sprint and the drag one
    /// lap, the drift three laps at traffic 2, U.R.L. five opponents, kind 5
    /// one opponent at Easy, Free Run no opponents and no laps, Street X on
    /// track 4601 for ten laps at Easy with no traffic; the outrun's indices
    /// 2 and 0.
    pub fn initial() -> Settings {
        let row = KindSettings {
            humans: 1,
            opponents: 3,
            difficulty: 1,
            traffic: 1,
            catch_up: 1,
            ..KindSettings::default()
        };
        let mut settings = Settings {
            kind: 0,
            kinds: [row; 13],
            outrun_wins: 2,
            outrun_time: 0,
        };
        let rows = &mut settings.kinds;
        rows[kind::CIRCUIT as usize].track = 4021;
        rows[kind::SPRINT as usize].laps = 1;
        rows[kind::DRAG as usize].laps = 1;
        rows[kind::DRIFT as usize].laps = 3;
        rows[kind::DRIFT as usize].traffic = 2;
        rows[kind::URL as usize].opponents = 5;
        rows[5].opponents = 1;
        rows[5].difficulty = 0;
        rows[kind::FREE_RUN as usize].opponents = 0;
        rows[kind::FREE_RUN as usize].laps = 0;
        let street_x = &mut rows[kind::STREET_X as usize];
        street_x.track = 4601;
        street_x.laps = 10;
        street_x.difficulty = 0;
        street_x.traffic = 0;
        settings
    }

    /// The record as its file keeps it (ours): one `key=value` a line, after
    /// [`RECORD_LINE`].
    pub fn format(&self) -> String {
        let mut text = format!(
            "{RECORD_LINE}\nkind={}\noutrun={},{}\n",
            self.kind, self.outrun_wins, self.outrun_time
        );
        for (index, row) in self.kinds.iter().enumerate() {
            text.push_str(&format!(
                "kind{index}={},{},{},{},{},{},{},{},{}\n",
                row.humans,
                row.opponents,
                row.difficulty,
                row.traffic,
                row.catch_up,
                row.track,
                row.laps,
                row.direction,
                row.lap_ko
            ));
        }
        text
    }

    /// The record out of its file, from [`Settings::initial`]: anything
    /// missing keeps the original's start. A file without [`RECORD_LINE`]
    /// was written while the port started the record at zero, so its rows
    /// are the port's zeros, not the player's: they start again from the
    /// original's (its kind kept).
    pub fn parse(text: &str) -> Settings {
        let mut settings = Settings::initial();
        let current = text.lines().any(|line| line.trim() == RECORD_LINE);
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let numbers: Vec<u32> = value
                .split(',')
                .filter_map(|v| v.trim().parse().ok())
                .collect();
            match key.trim() {
                "kind" => settings.kind = numbers.first().copied().unwrap_or(0).min(12),
                "outrun" if current && numbers.len() == 2 => {
                    settings.outrun_wins = numbers[0];
                    settings.outrun_time = numbers[1];
                }
                _ if !current => continue,
                other => {
                    let Some(index) = other
                        .strip_prefix("kind")
                        .and_then(|n| n.parse::<usize>().ok())
                        .filter(|&n| n < 13)
                    else {
                        continue;
                    };
                    if numbers.len() == 9 {
                        settings.kinds[index] = KindSettings {
                            humans: numbers[0] as u8,
                            opponents: numbers[1] as u8,
                            difficulty: numbers[2] as u8,
                            traffic: numbers[3] as u8,
                            catch_up: numbers[4] as u8,
                            track: numbers[5] as u16,
                            laps: numbers[6] as u16,
                            direction: numbers[7],
                            lap_ko: numbers[8] as u8,
                        };
                    }
                }
            }
        }
        settings
    }
}

/// The record file's first line (ours): written since the record starts
/// from the original's [`Settings::initial`].
pub const RECORD_LINE: &str = "record=0x515800";

/// `0x4B2C00(kind)`: a mode row's Accept. Outside sessions 8 and `0x200`
/// the kind goes to `0x83AAB4`; session 4 writes the kind's humans and
/// opponents 2 and 2, any other 1 and, for U.R.L., 5 opponents, else 3.
pub fn select_kind(settings: &mut Settings, session: u32, chosen: u32) {
    if matches!(session, 8 | 0x200) {
        return;
    }
    settings.kind = chosen.min(12);
    let row = settings.current_mut();
    if session == 4 {
        row.humans = 2;
        row.opponents = 2;
    } else {
        row.humans = 1;
        row.opponents = if chosen == kind::URL { 5 } else { 3 };
    }
}

/// Free Run's own write after its kind (`0x4B2CF0`): track 4000 forward.
pub fn free_run_track(settings: &mut Settings) {
    let row = settings.current_mut();
    row.track = FREE_RUN_TRACK;
    row.direction = 0;
}

/// The Quick Race screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Main,
    ModeSelect,
    TrackSelect,
    ModeOptions,
    CarSelect,
}

impl Screen {
    pub fn package(self) -> &'static str {
        match self {
            Screen::Main => crate::front_end::MAIN,
            Screen::ModeSelect => MODE_SELECT,
            Screen::TrackSelect => TRACK_SELECT,
            Screen::ModeOptions => MODE_OPTIONS,
            Screen::CarSelect => CAR_SELECT,
        }
    }
}

/// A screen's Accept (its node's `+0xC`, `0x4B29A0`), for a local session:
/// the mode screen to the car for Free Run (`0x4B2A80`), else to the track;
/// the track to the options (`0x498240`); the options to the car
/// (`0x498220`). The car screen is the final one: its Accept starts the
/// race instead.
pub fn forward(screen: Screen, kind: u32) -> Screen {
    match screen {
        Screen::Main => Screen::ModeSelect,
        Screen::ModeSelect if kind == kind::FREE_RUN => Screen::CarSelect,
        Screen::ModeSelect => Screen::TrackSelect,
        Screen::TrackSelect => Screen::ModeOptions,
        Screen::ModeOptions | Screen::CarSelect => Screen::CarSelect,
    }
}

/// A screen's Back (`+0x10`, `0x4B2A00`; the car's `0x4FA470`): the mode
/// screen to the main menu (`0x498290`'s constructor argument), the track
/// to the modes (`0x4982B0`), the options to the track (`0x4B2AF0`), the car
/// to the options, to the modes for Free Run and to the track for the kinds
/// 5, 6, 11 and 12, which have no options screen of their own here.
pub fn back(screen: Screen, kind: u32) -> Screen {
    match screen {
        Screen::Main | Screen::ModeSelect => Screen::Main,
        Screen::TrackSelect => Screen::ModeSelect,
        Screen::ModeOptions => Screen::TrackSelect,
        Screen::CarSelect if kind == kind::FREE_RUN => Screen::ModeSelect,
        Screen::CarSelect if matches!(kind, 5 | 6 | 11 | 12) => Screen::TrackSelect,
        Screen::CarSelect => Screen::ModeOptions,
    }
}

/// `0x4B2D60` (the mode screen's rows) and `0x4E2F30` (the track screen's
/// constructor) clear the current kind's Lap KO (`0x502910`'s `+8`) as they
/// build: Lap KO holds from the options screen to the car screen and back,
/// and goes off whenever the modes or the tracks are shown again.
pub fn clear_lap_ko(settings: &mut Settings) {
    settings.current_mut().lap_ko = 0;
}

/// The options screen's title (`0x4EF4CD`, a local session's): its
/// `HEADER_TEXT` given the label `QR_GAME_OPTIONS`, "Quick Race Game
/// Options" (`0x537A10`, `0x50C900` at `0x4EF4E1`), over the package's
/// `QR_MODE_OPTIONS_TITLE`, which a file lacking it leaves.
pub const HEADER_TEXT: u32 = 0x42AD_B44C;
pub const OPTIONS_TITLE: u32 = 0x4759_7606;

/// The options' cursor at the screen's build (`0x539650(0)`): the first row
/// that takes input, the first row if none does.
pub fn first_option(rows: &[Admitted]) -> usize {
    rows.iter().position(|row| row.enabled).unwrap_or(0)
}

/// UP and DOWN on the options (`0x556020` -> `0x5390E0`, the widget
/// menu's step, its wrap byte `+0x144` 0 from `0x552780`): from `at` to the
/// next row that takes input that way, passing greyed rows (Laps under Lap
/// KO), held at either end; a greyed last or first row is where it stops.
pub fn step_option(rows: &[Admitted], at: usize, down: bool) -> usize {
    let last = rows.len().saturating_sub(1);
    let mut at = at.min(last);
    if down {
        while at < last {
            at += 1;
            if rows[at].enabled {
                break;
            }
        }
    } else {
        while at > 0 {
            at -= 1;
            if rows[at].enabled {
                break;
            }
        }
    }
    at
}

/// The options' rows (the widgets' vtables, `0x4B37F0`..).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionRow {
    Direction,
    LapKnockout,
    Laps,
    Traffic,
    Opponents,
    Difficulty,
    CatchUp,
    OutrunWins,
    OutrunTimeLimit,
}

impl OptionRow {
    /// The row's label key, set on its widget's title through `0x50C900`
    /// (a file lacking it leaves the package's own; every file holds the
    /// nine).
    pub fn label(self) -> u32 {
        match self {
            OptionRow::Opponents => 0x3384_A679,
            OptionRow::Difficulty => 0x4D15_6786,
            OptionRow::CatchUp => 0x8B8E_913A,
            OptionRow::Traffic => 0xEB9D_FC09,
            OptionRow::OutrunWins => 0x81CA_A8E6,
            OptionRow::OutrunTimeLimit => 0xFE40_7A18,
            OptionRow::Laps => 0x4849_4E83,
            OptionRow::LapKnockout => 0x7FD7_3849,
            OptionRow::Direction => 0xA88F_FEB4,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            OptionRow::Opponents => "opponents",
            OptionRow::Difficulty => "difficulty",
            OptionRow::CatchUp => "catch_up",
            OptionRow::Traffic => "traffic",
            OptionRow::OutrunWins => "outrun_wins",
            OptionRow::OutrunTimeLimit => "outrun_time_limit",
            OptionRow::Laps => "laps",
            OptionRow::LapKnockout => "lap_knockout",
            OptionRow::Direction => "direction",
        }
    }
}

/// What the rows read of the selected track.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackFacts {
    pub id: i16,
    /// `+0x86`: the track runs backward too.
    pub reverse: bool,
    /// `+0x80`: a drift's type (0 a lap, 1 a downhill with traffic, 2 the
    /// rest).
    pub drift_type: u32,
}

/// One admitted row and whether it takes input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Admitted {
    pub row: OptionRow,
    pub enabled: bool,
}

/// The rows' builders: what the options screen lists for `settings`' kind
/// in `session` on `track`, `unlocked` the reverse's gate (`0x5156F0(1, id,
/// 1, 0)`), and what the build writes: Circuit in session 4 clears Lap KO,
/// a drift of type 1 zeroes the opponents (`0x89E7C4`).
pub fn option_rows(
    settings: &mut Settings,
    session: u32,
    track: TrackFacts,
    unlocked: bool,
) -> (Vec<Admitted>, Option<u32>) {
    let local = session != 4;
    let kind = settings.kind;
    let row = |row: OptionRow| Admitted { row, enabled: true };
    let mut rows = Vec::new();
    let mut opponents_global = None;
    let gated_direction = track.reverse && unlocked;
    match kind {
        kind::CIRCUIT => {
            if track.reverse {
                rows.push(row(OptionRow::Direction));
            }
            if local {
                rows.push(row(OptionRow::LapKnockout));
            } else {
                settings.current_mut().lap_ko = 0;
            }
            rows.push(Admitted {
                row: OptionRow::Laps,
                enabled: settings.current().lap_ko == 0,
            });
            rows.push(row(OptionRow::Traffic));
            if local {
                rows.push(row(OptionRow::Opponents));
                rows.push(row(OptionRow::Difficulty));
            }
            rows.push(row(OptionRow::CatchUp));
        }
        kind::SPRINT | kind::DRAG => {
            if gated_direction {
                rows.push(row(OptionRow::Direction));
            }
            let no_traffic = kind == kind::DRAG && (4211..=4223).contains(&track.id);
            if !no_traffic {
                rows.push(row(OptionRow::Traffic));
            }
            if local {
                rows.push(row(OptionRow::Opponents));
                rows.push(row(OptionRow::Difficulty));
            }
            rows.push(row(OptionRow::CatchUp));
        }
        kind::DRIFT => {
            if gated_direction {
                rows.push(row(OptionRow::Direction));
            }
            match track.drift_type {
                0 => {
                    rows.push(row(OptionRow::Laps));
                    if local {
                        rows.push(row(OptionRow::Opponents));
                        rows.push(row(OptionRow::Difficulty));
                    }
                }
                1 => {
                    if local {
                        rows.push(row(OptionRow::Difficulty));
                    }
                    rows.push(row(OptionRow::Traffic));
                    opponents_global = Some(0);
                }
                _ => {
                    if local {
                        rows.push(row(OptionRow::Difficulty));
                    }
                }
            }
        }
        kind::OUTRUN => {
            rows.push(row(OptionRow::OutrunWins));
            rows.push(row(OptionRow::OutrunTimeLimit));
        }
        kind::FREE_RUN => {
            if gated_direction {
                rows.push(row(OptionRow::Direction));
            }
            rows.push(row(OptionRow::Traffic));
        }
        _ => {
            // U.R.L., Street X and kind 5 (`0x4B47B0`).
            if gated_direction {
                rows.push(row(OptionRow::Direction));
            }
            rows.push(row(OptionRow::Laps));
            if local {
                rows.push(row(OptionRow::Opponents));
                rows.push(row(OptionRow::Difficulty));
            }
            rows.push(row(OptionRow::CatchUp));
        }
    }
    (rows, opponents_global)
}

/// `0x4B37F0`: the opponents' bounds, `(least, most)`: five for U.R.L.,
/// two for a Quick Race drag on track 4402, three otherwise, less the
/// humans past the first; the least 0 in Quick Race, else 1.
pub fn opponent_bounds(kind: u32, session: u32, humans: u8, track: u16) -> (i32, i32) {
    let capacity = if session == SESSION && kind == kind::DRAG && track == 4402 {
        2
    } else if kind == kind::URL {
        5
    } else {
        3
    };
    let most = capacity - i32::from(humans) + 1;
    let least = if session == SESSION { 0 } else { 1 };
    (least, most)
}

/// The outrun's two tables (`0x7992CC`, `0x7992D4`): their index's top.
pub const OUTRUN_WINS_TOP: u32 = 6;
pub const OUTRUN_TIME_TOP: u32 = 4;

/// A row's edit on `message`: the record's value after it, what the race's
/// direction global (`0x89E7A4`) is set to, if anything.
pub fn edit(settings: &mut Settings, session: u32, row: OptionRow, message: u32) -> Option<u32> {
    let step = match message {
        message::LEFT => -1,
        message::RIGHT => 1,
        _ => 0,
    };
    let cycle = |value: u32, top: u32| -> u32 {
        match step {
            -1 if value == 0 => top,
            -1 => value - 1,
            1 if value >= top => 0,
            1 => value + 1,
            _ => value,
        }
    };
    let kind = settings.kind;
    match row {
        OptionRow::Difficulty => {
            let row = settings.current_mut();
            row.difficulty = cycle(u32::from(row.difficulty), 2) as u8;
        }
        OptionRow::Traffic => {
            let row = settings.current_mut();
            row.traffic = cycle(u32::from(row.traffic), 3) as u8;
        }
        OptionRow::CatchUp => {
            if step != 0 {
                let row = settings.current_mut();
                row.catch_up = u8::from(row.catch_up == 0);
            }
        }
        OptionRow::Laps => {
            let row = settings.current_mut();
            row.laps = match step {
                -1 if row.laps <= 1 => 10,
                -1 => row.laps - 1,
                1 if row.laps >= 10 => 1,
                1 => row.laps + 1,
                _ => row.laps,
            };
        }
        OptionRow::LapKnockout => {
            let row = settings.current_mut();
            if step != 0 {
                row.lap_ko = u8::from(row.lap_ko == 0);
            }
            if row.lap_ko != 0 {
                row.laps = 3;
                row.opponents = 3;
            }
        }
        OptionRow::Direction => {
            if step != 0 {
                let row = settings.current_mut();
                row.direction = u32::from(row.direction == 0);
                return Some(row.direction);
            }
        }
        OptionRow::Opponents => {
            let row = *settings.current();
            let (least, most) = opponent_bounds(kind, session, row.humans, row.track);
            let value = i32::from(row.opponents);
            let next = match step {
                -1 if value <= least => most,
                -1 => value - 1,
                1 if value >= most => least,
                1 => value + 1,
                _ => value,
            };
            settings.current_mut().opponents = next.clamp(0, 255) as u8;
        }
        OptionRow::OutrunWins => {
            settings.outrun_wins = cycle(settings.outrun_wins, OUTRUN_WINS_TOP)
        }
        OptionRow::OutrunTimeLimit => {
            settings.outrun_time = cycle(settings.outrun_time, OUTRUN_TIME_TOP)
        }
    }
    None
}

/// A row's value as its display writes it (`0x4B38C0`..`0x4B4150`): the
/// language's word, or the number. Each word is a label the display sets
/// on the value (`0x50C900`, [`VALUE_LABELS`]), the slot's own text where
/// a file lacks it; every language file holds them, and the port's list
/// takes an empty value (hidden) in that case. No English is typed in
/// their place.
pub fn value_text(
    row: OptionRow,
    settings: &Settings,
    strings: &dyn Fn(u32) -> Option<String>,
) -> String {
    let word = |hash: u32| strings(hash).unwrap_or_default();
    let current = settings.current();
    match row {
        OptionRow::Opponents => current.opponents.to_string(),
        OptionRow::Laps => current.laps.to_string(),
        OptionRow::Difficulty => word(match current.difficulty {
            0 => DIFFICULTY_WORDS[0],
            1 => DIFFICULTY_WORDS[1],
            _ => DIFFICULTY_WORDS[2],
        }),
        OptionRow::CatchUp | OptionRow::LapKnockout => {
            let on = if row == OptionRow::CatchUp {
                current.catch_up != 0
            } else {
                current.lap_ko != 0
            };
            word(if on { ON_OFF[0] } else { ON_OFF[1] })
        }
        OptionRow::Traffic => word(TRAFFIC_WORDS[usize::from(current.traffic.min(3))]),
        OptionRow::Direction => word(DIRECTION_WORDS[usize::from(current.direction != 0)]),
        OptionRow::OutrunWins => settings.outrun_wins.to_string(),
        OptionRow::OutrunTimeLimit => settings.outrun_time.to_string(),
    }
}

/// The values' labels: Easy, Medium, Hard (`0x4B39DD`..`0x4B39EB`, the
/// difficulty from `esi`); On and Off (`0x4B3A74`, `0x4B3A7F`); None to
/// Maximum (`0x4B3B4C`..`0x4B3B61`); Forward and Reverse (`0x4B4190`,
/// `0x4B41A3`).
pub const DIFFICULTY_WORDS: [u32; 3] = [0xDBBB_4E8F, 0xCAB2_62DE, 0xDBBC_F37C];
pub const ON_OFF: [u32; 2] = [0x0000_063C, 0x0000_CCFA];
pub const TRAFFIC_WORDS: [u32; 4] = [0x896B_CB4D, 0xB6BD_9C95, 0x907C_555E, 0xB672_F15A];
pub const DIRECTION_WORDS: [u32; 2] = [0x9E4C_4648, 0x22F2_54AF];

/// What the race takes from the record (`0x53FC20` through the kind's
/// setup, `n66_racejoins_spec.json`'s effects): the globals R1 to R6 read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaceSetup {
    pub kind: u32,
    /// `0x89E7A0`.
    pub track: u16,
    /// `0x89E7A4`.
    pub reverse: bool,
    /// `0x89E7BC`.
    pub laps: u16,
    /// `0x89E7C4`.
    pub opponents: u8,
    /// `0x89E7F4`.
    pub difficulty: u8,
    /// `0x89E7F8`.
    pub catch_up: bool,
    /// `0x89E7A8`.
    pub traffic: u8,
    /// `0x89E7B0` 3: Lap KO.
    pub lap_knockout: bool,
}

impl RaceSetup {
    /// The race of `settings` for one human: the track record's id, laps and
    /// direction; the opponents only for one human (Free Run's track 4000
    /// three ambient ones, its others none); a drag's and a free run's laps
    /// one and none, their catch-up off; a drift of type 1 one lap and no
    /// opponents; Lap KO only for a circuit. `drift_type` is the track's
    /// `+0x80`. A record's laps of 0 (the circuit's and U.R.L.'s start,
    /// `0x515800`) run one lap (ours).
    pub fn of(settings: &Settings, drift_type: u32) -> RaceSetup {
        let kind = settings.kind;
        let row = settings.current();
        let humans_one = row.humans <= 1;
        let mut setup = RaceSetup {
            kind,
            track: row.track,
            reverse: row.direction != 0,
            laps: row.laps.max(1),
            opponents: if humans_one { row.opponents } else { 0 },
            difficulty: row.difficulty,
            catch_up: row.catch_up != 0,
            traffic: row.traffic,
            // `0x53F150`: race kind 3 for the session's circuit with the
            // option on (`race_knockout::race_kind`).
            lap_knockout: crate::race_knockout::race_kind(SESSION, kind, row.lap_ko)
                == crate::race_knockout::KIND,
        };
        match kind {
            kind::DRAG => {
                setup.laps = 1;
                setup.catch_up = false;
                setup.opponents = row.opponents;
            }
            kind::FREE_RUN => {
                setup.laps = 0;
                setup.catch_up = false;
                setup.opponents = if row.track == FREE_RUN_TRACK { 3 } else { 0 };
            }
            kind::DRIFT if drift_type == 1 => {
                setup.laps = 1;
                setup.opponents = 0;
            }
            _ => {}
        }
        setup
    }

    /// The port's race type for this kind (`career_race::Race::race_type`:
    /// circuit 0, sprint 1, Street X 2, drag 4, drift 5); U.R.L. a circuit,
    /// and so a LAN game's Outrun, a race with no route (`lan_outrun`).
    pub fn race_type(&self) -> Option<u8> {
        match self.kind {
            kind::CIRCUIT | kind::URL | kind::OUTRUN => Some(0),
            kind::SPRINT => Some(1),
            kind::STREET_X => Some(2),
            kind::DRAG => Some(4),
            kind::DRIFT => Some(5),
            _ => None,
        }
    }

    /// [`Self::race_type`] the other way: an event's type (`+0x0F`) and
    /// whether it is U.R.L.'s (`+0x34` 2, a circuit) as the race kind
    /// (`0x850088`, `0x83AAB4`) a race's setup dispatches on.
    #[cfg(test)]
    pub fn kind_of(race_type: u8, url: bool) -> Option<u32> {
        match race_type {
            0 if url => Some(kind::URL),
            0 => Some(kind::CIRCUIT),
            1 => Some(kind::SPRINT),
            2 => Some(kind::STREET_X),
            4 => Some(kind::DRAG),
            5 => Some(kind::DRIFT),
            _ => None,
        }
    }

    /// The setup as the boot request keeps it (ours).
    pub fn format(&self) -> String {
        format!(
            "{},{},{},{},{},{},{},{},{}",
            self.kind,
            self.track,
            u8::from(self.reverse),
            self.laps,
            self.opponents,
            self.difficulty,
            u8::from(self.catch_up),
            self.traffic,
            u8::from(self.lap_knockout)
        )
    }

    pub fn parse(text: &str) -> Option<RaceSetup> {
        let n: Vec<u32> = text
            .split(',')
            .map(|v| v.trim().parse().ok())
            .collect::<Option<_>>()?;
        let [kind, track, reverse, laps, opponents, difficulty, catch_up, traffic, ko] =
            n.as_slice().try_into().ok()?;
        Some(RaceSetup {
            kind,
            track: track as u16,
            reverse: reverse != 0,
            laps: laps as u16,
            opponents: opponents.min(5) as u8,
            difficulty: difficulty.min(2) as u8,
            catch_up: catch_up != 0,
            traffic: traffic.min(3) as u8,
            lap_knockout: ko != 0,
        })
    }
}

/// The skill rows the opponents of a Quick Race draw from (`0x4FED00`,
/// `GLOBALB.BUN`'s `0x34B00` at `+0x9F4 + 0x28 difficulty`): ten cumulative
/// thresholds each.
pub fn skill_thresholds(tuning_chunk: &[u8], difficulty: u8) -> Option<[f32; 10]> {
    let at = 0x9F4 + 0x28 * usize::from(difficulty.min(2));
    let mut out = [0.0f32; 10];
    for (i, value) in out.iter_mut().enumerate() {
        let o = at + 4 * i;
        *value = f32::from_le_bytes(tuning_chunk.get(o..o + 4)?.try_into().ok()?);
    }
    Some(out)
}

/// `0x4FED00`: the first skill whose cumulative threshold is at least the
/// draw (`0x43C1F0(1)`); 0 when none is.
pub fn skill_of(thresholds: &[f32; 10], draw: f32) -> i32 {
    thresholds
        .iter()
        .position(|&threshold| threshold >= draw)
        .unwrap_or(0) as i32
}

/// A Quick Race's opponents' slots (R4's shared path, `0x53EE90`: the
/// racers' names drawn without repeats from the 53 of `0x7F6CD0` by
/// `0x4FE970`, a random car matched to the player's (`RANDOM`, selector 1,
/// `0x532010`), and each one's skill drawn by `0x4FED00` on the race's
/// difficulty row): `draw(n)` is the generator's `0x43C1C0(n)`, `unit()`
/// its `0x43C1F0(1)`.
pub fn opponent_slots(
    count: u8,
    thresholds: Option<&[f32; 10]>,
    names: &[&str],
    draw: &mut dyn FnMut(u32) -> u32,
    unit: &mut dyn FnMut() -> f32,
) -> Vec<crate::career::OpponentSlot> {
    let random = crate::career::bstring_hash("RANDOM");
    let mut taken: Vec<usize> = Vec::new();
    let mut slots = Vec::new();
    for _ in 0..count {
        let mut pick = None;
        // `0x4FE970` gives up after 100 repeats (its slot then unset).
        for _ in 0..100 {
            let at = draw(names.len().max(1) as u32) as usize % names.len().max(1);
            if !taken.contains(&at) {
                pick = Some(at);
                break;
            }
        }
        let Some(at) = pick else {
            break;
        };
        taken.push(at);
        let skill = thresholds.map_or(0, |rows| skill_of(rows, unit())) as i8;
        slots.push(crate::career::OpponentSlot {
            name: names.get(at).copied().unwrap_or_default().to_string(),
            selector: 1,
            skill: 0,
            car: random,
            // The skill drawn (`0x53EE90`) and Block's selector 1
            // (`0x53EF65`).
            skills: [skill; 3],
            behavior: 1,
        });
    }
    slots
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `RaceSetup::kind_of` undoes `race_type` for every race kind.
    #[test]
    fn a_race_type_reads_back_as_its_kind() {
        for kind in [
            kind::CIRCUIT,
            kind::SPRINT,
            kind::DRAG,
            kind::DRIFT,
            kind::URL,
            kind::STREET_X,
        ] {
            let setup = RaceSetup {
                kind,
                track: 0,
                reverse: false,
                laps: 0,
                opponents: 0,
                difficulty: 0,
                catch_up: false,
                traffic: 0,
                lap_knockout: false,
            };
            let race_type = setup.race_type().unwrap();
            assert_eq!(RaceSetup::kind_of(race_type, kind == kind::URL), Some(kind));
        }
        assert_eq!(RaceSetup::kind_of(3, false), None);
    }

    /// A race's car is built with its kind's profile (`0x525ED0`,
    /// `car_tuning::race_profile`), the career's and Quick Race's alike
    /// (`test_track::career`): a My Cars or career car's Drag profile in a
    /// drag, Drift in a drift, Street X in Street X, U.R.L. at a U.R.L.
    /// race, Circuit in a circuit or a sprint.
    #[test]
    fn a_race_is_built_with_its_kinds_profile() {
        for (race_type, url) in [
            (0u8, false),
            (1, false),
            (2, false),
            (4, false),
            (5, false),
            (0, true),
        ] {
            let kind = RaceSetup::kind_of(race_type, url).unwrap();
            let setup = crate::test_track::career(race_type, url, 0, 1, false, false);
            assert_eq!(
                setup.profile,
                crate::car_tuning::race_profile(kind),
                "race type {race_type} url {url}"
            );
        }
    }

    #[test]
    fn the_record_reads_back() {
        let mut settings = Settings::default();
        select_kind(&mut settings, SESSION, kind::URL);
        settings.current_mut().track = 4701;
        settings.current_mut().laps = 4;
        settings.current_mut().direction = 1;
        settings.kinds[0].lap_ko = 1;
        settings.outrun_wins = 3;
        assert_eq!(Settings::parse(&settings.format()), settings);
        let setup = RaceSetup::of(&settings, 0);
        assert_eq!(RaceSetup::parse(&setup.format()), Some(setup));
        assert_eq!(setup.opponents, 5);
        assert_eq!(setup.race_type(), Some(0));
    }

    /// Lap KO is the circuit's alone (`0x53F150`, R5's selector): the
    /// option's byte on a U.R.L. race runs it as an ordinary one.
    #[test]
    fn lap_ko_is_the_circuits() {
        let mut settings = Settings::default();
        select_kind(&mut settings, SESSION, kind::CIRCUIT);
        settings.current_mut().lap_ko = 1;
        let setup = RaceSetup::of(&settings, 0);
        assert!(setup.lap_knockout);
        assert_eq!(RaceSetup::parse(&setup.format()), Some(setup));
        select_kind(&mut settings, SESSION, kind::URL);
        settings.current_mut().lap_ko = 1;
        assert!(!RaceSetup::of(&settings, 0).lap_knockout);
    }

    #[test]
    fn the_opponents_draw_unique_names_and_their_skills() {
        let names = ["A", "B", "C"];
        let mut n = 0u32;
        let mut draw = |_upper: u32| {
            n += 1;
            [0, 0, 2, 1][(n as usize - 1) % 4]
        };
        let rows = [0.1, 0.2, 0.5, 0.7, 0.9, 1.0, 1.0, 1.0, 1.0, 1.0];
        let mut unit = || 0.6;
        let slots = opponent_slots(3, Some(&rows), &names, &mut draw, &mut unit);
        let got: Vec<&str> = slots.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(got, ["A", "C", "B"]);
        assert!(slots
            .iter()
            .all(|s| s.skills == [3; 3] && s.behavior == 1 && s.selector == 1));
        assert_eq!(skill_of(&rows, 0.1), 0);
        assert_eq!(skill_of(&rows, 0.95), 5);
        assert_eq!(skill_of(&[0.0; 10], 0.5), 0);
    }

    #[test]
    fn a_free_run_keeps_its_track() {
        let mut settings = Settings::default();
        select_kind(&mut settings, SESSION, kind::FREE_RUN);
        free_run_track(&mut settings);
        let setup = RaceSetup::of(&settings, 0);
        assert_eq!(setup.track, 4000);
        assert_eq!(setup.laps, 0);
        assert_eq!(setup.opponents, 3);
        assert_eq!(
            forward(Screen::ModeSelect, kind::FREE_RUN),
            Screen::CarSelect
        );
        assert_eq!(back(Screen::CarSelect, kind::FREE_RUN), Screen::ModeSelect);
    }

    /// A file written since the record starts from the original's reads
    /// back whole; one from before (no record line) starts its rows again
    /// from the original's, its kind kept.
    #[test]
    fn an_older_record_file_starts_again() {
        let mut settings = Settings::initial();
        select_kind(&mut settings, SESSION, kind::DRIFT);
        settings.current_mut().traffic = 3;
        let text = settings.format();
        assert!(text.starts_with(RECORD_LINE));
        assert_eq!(Settings::parse(&text), settings);
        let older: String = text
            .lines()
            .filter(|line| *line != RECORD_LINE)
            .map(|line| format!("{line}\n"))
            .collect();
        let read = Settings::parse(&older);
        assert_eq!(read.kind, kind::DRIFT);
        assert_eq!(read.kinds, Settings::initial().kinds);
        assert_eq!(Settings::parse(""), Settings::initial());
    }
}
