//! The original's tuning screens over a live [`Tuner`] (item 80,
//! `tools/research-dyno/DYNO.md` 4): which rows each page lists, the words
//! and values they show, and what LEFT, RIGHT and reset do.
//!
//! The pages are the dyno's: Mode Select picks one of the five profiles
//! (`UI_PerformanceTuning_Setting`), MAIN offers Tune Settings, the dyno run,
//! Mode Select and Quit Tuning (`UI_PerformanceDyno_MAIN`), Tune Settings
//! lists the seven categories (`UI_PerformanceTuning_Master`), and each
//! category its settings as sliders (`UI_PerformanceTuning_Sliders`,
//! `_Drivetrain`). The ECU and turbo curves are the original's graph
//! (`UI_PerformanceTuning_Graph`), listed here a point a row (ours); the
//! nitrous pair is two rows that move together, as its one control does.
//!
//! A slider keeps its own value while its page is open (the widget's `+4`),
//! steps it by a thirtieth of the window (`0x522560`), holds it to the
//! window (`0x5101E0`, `0x510240`) and applies it as the screen's value
//! (`0x522500` -> `0x5B4670`); a curve point steps a tenth (`0x549E50`).

use std::collections::HashMap;

use crate::car_tuning::{Tuner, CURVE_POINTS, ECU_CURVE, TURBO_CURVE};

/// The tuning screens' bundle. Mode Select, MAIN and Tune Settings are
/// icon scrollers (`0x552330`, horizontal), each a row of the screen table
/// (`0x7F88B8`, `0x7F8810`, `0x7F882C`: the package, its factory and the
/// help bar's mask `0x404`).
pub const BUNDLE: &str = "GLOBAL/InGamePerformanceTuning.bun";
/// Mode Select (`0x55A620`, its rows `0x557410`).
pub const MODES_PACKAGE: &str = "UI_PerformanceTuning_Setting.fng";
/// MAIN (`0x55A460`, its rows `0x557350`: `0x5227E0` in the dyno,
/// `0x53C9E0` on a test run).
pub const MAIN_PACKAGE: &str = "UI_PerformanceDyno_MAIN.fng";
/// Tune Settings (`0x55AA40`, its rows `0x557680`), a locked category's
/// padlock its `LOCK_MASTER`.
pub const SETTINGS_PACKAGE: &str = "UI_PerformanceTuning_Master.fng";
/// MAIN's object `0x549760` writes the profile's title into
/// ([`PROFILE_TITLES`]); flagged `0x40`, hidden under the PC's help bar.
pub const MAIN_TITLE: u32 = 0x2422_17C1;

/// Every icon the three screens' rows take: GLOBALB's, and Quit Tuning's,
/// Resume's, Restart's and Options' out of `InGameCommon.bun`.
pub fn icons() -> Vec<u32> {
    let mut icons = PROFILE_ROWS
        .iter()
        .map(|&(_, icon)| icon)
        .collect::<Vec<_>>();
    icons.extend(
        MainRow::DYNO
            .iter()
            .chain(&MainRow::TEST_RUN)
            .map(|row| row.icon()),
    );
    icons.extend(Category::ALL.iter().map(|category| category.icon()));
    icons.sort_unstable();
    icons.dedup();
    icons
}

/// Mode Select's rows (`0x557410`): each profile's label and icon. A
/// row's label (`mov [eax+0x2C], label`, as every row of the three
/// screens: the icon option's) is drawn on `ICON_TITLE` by its hash, the
/// package's own where a file lacks it, for which the port's row takes
/// nothing.
pub const PROFILE_ROWS: [(u32, u32); 5] = [
    (0x93FD_EE74, 0xE963_8D3E),
    (0x3510_2EDF, 0xAAAB_31E9),
    (0xD716_2CFA, 0x0011_9144),
    (0x30DA_61E1, 0x13A4_CEEB),
    (0x75F9_03F4, 0x3F64_95C5),
];

/// MAIN's title for each profile (`0x549760`), a label set on
/// [`MAIN_TITLE`] (`0x495460`): nothing where a file lacks it.
pub const PROFILE_TITLES: [u32; 5] = [
    0x5AE1_D9E5,
    0x5B49_67F0,
    0xC476_882B,
    0xCA16_9C60,
    0xCC76_DEE5,
];

/// A label's text in `strings`: nothing where a file lacks it (the
/// package's own, which the port does not draw).
pub fn label_text(strings: &crate::language::Strings, label: u32) -> String {
    strings.get(label).unwrap_or_default().to_string()
}

/// MAIN's rows: in the dyno (`0x5227E0`) and in a test run (`0x53C9E0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainRow {
    TuneSettings,
    TestRun,
    DynoRun,
    ModeSelect,
    QuitTuning,
    ResumeTestRun,
    Restart,
    ReturnToDyno,
    Options,
}

impl MainRow {
    /// MAIN in the dyno. Save Profile, shown only with a changed profile,
    /// is left out: leaving tuning keeps it anyway (`0x50FAE0`, ours).
    pub const DYNO: [MainRow; 5] = [
        MainRow::TuneSettings,
        MainRow::TestRun,
        MainRow::DynoRun,
        MainRow::ModeSelect,
        MainRow::QuitTuning,
    ];

    /// MAIN in a test run, which the pause opens there.
    pub const TEST_RUN: [MainRow; 6] = [
        MainRow::ResumeTestRun,
        MainRow::Restart,
        MainRow::TuneSettings,
        MainRow::ReturnToDyno,
        MainRow::Options,
        MainRow::QuitTuning,
    ];

    /// The rows in the dyno or, `test_run`, on a test track.
    pub fn rows(test_run: bool) -> &'static [MainRow] {
        if test_run {
            &Self::TEST_RUN
        } else {
            &Self::DYNO
        }
    }

    /// Its label, the icon option's (see [`PROFILE_ROWS`]).
    pub fn label(self) -> u32 {
        match self {
            MainRow::TuneSettings => 0xA34E_13BD,
            MainRow::TestRun => 0xF622_34EF,
            MainRow::DynoRun => 0x436C_91D4,
            MainRow::ModeSelect => 0xFFE0_8459,
            MainRow::QuitTuning => 0xDE5C_DFB2,
            MainRow::ResumeTestRun => 0x1051_49CB,
            MainRow::Restart => 0x8083_3FC2,
            MainRow::ReturnToDyno => 0x18D5_A136,
            MainRow::Options => 0xB349_93C9,
        }
    }

    pub fn icon(self) -> u32 {
        match self {
            MainRow::TuneSettings => 0xD406_0FC4,
            MainRow::TestRun => 0xF188_098C,
            MainRow::DynoRun => 0xFE1E_723E,
            MainRow::ModeSelect => 0xC2B2_829C,
            MainRow::QuitTuning => 0x4C9E_34E6,
            MainRow::ResumeTestRun => 0x12BB_5EA2,
            MainRow::Restart => 0xB295_A6B6,
            MainRow::ReturnToDyno => 0xFE1E_723E,
            MainRow::Options => 0x520D_E4E3,
        }
    }
}

/// Tune Settings' categories, in `0x557680`'s order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Category {
    Suspension,
    Drivetrain,
    Aerodynamics,
    TiresBrakes,
    Ecu,
    Turbo,
    Nitrous,
}

impl Category {
    pub const ALL: [Category; 7] = [
        Category::Suspension,
        Category::Drivetrain,
        Category::Aerodynamics,
        Category::TiresBrakes,
        Category::Ecu,
        Category::Turbo,
        Category::Nitrous,
    ];

    /// Its label, pushed to its row's icon option (`0x522A70`, see
    /// [`PROFILE_ROWS`]).
    pub fn label(self) -> u32 {
        match self {
            Category::Suspension => 0xEF37_72C1,
            Category::Drivetrain => 0xE8DA_9E62,
            Category::Aerodynamics => 0x7ED5_54D1,
            Category::TiresBrakes => 0x6741_BF48,
            Category::Ecu => 0x135B_DD07,
            Category::Turbo => 0x5AE0_8536,
            Category::Nitrous => 0x135C_04DA,
        }
    }

    pub fn icon(self) -> u32 {
        match self {
            Category::Suspension => 0x1784_75E7,
            Category::Drivetrain => 0x01A2_9FFA,
            Category::Aerodynamics => 0x214D_B7CF,
            Category::TiresBrakes => 0xD6DC_23EE,
            Category::Ecu => 0x502A_BEED,
            Category::Turbo => 0x06EF_789C,
            Category::Nitrous => 0x9701_BDE4,
        }
    }

    /// Its rows, in its page's order (`0x549B40`, `0x549C20`, `0x549DC0`,
    /// `0x549E00`); the settings `0x5225C0` unlocks it by.
    pub fn settings(self) -> &'static [usize] {
        match self {
            Category::Suspension => &[3, 7, 0, 4, 1, 5, 2, 6, 8],
            Category::Drivetrain => &[10, 11, 12, 13, 14, 15, 9],
            Category::Aerodynamics => &[21, 22],
            Category::TiresBrakes => &[19, 20, 18],
            Category::Ecu => &[ECU_CURVE],
            Category::Turbo => &[TURBO_CURVE],
            Category::Nitrous => &[16, 17],
        }
    }

    /// Locked (`+0x22`) unless one of its settings is offered.
    pub fn locked(self, tuner: &Tuner) -> bool {
        !self.settings().iter().any(|&s| tuner.available(s))
    }
}

/// A setting's name (`0x50FE90`).
pub fn setting_label(setting: usize) -> u32 {
    const NAMES: [u32; 25] = [
        0xFE22_B6A2,
        0xEFDB_2567,
        0xB6D4_44B4,
        0x0B16_1EC3,
        0x93B7_D1A3,
        0x87C8_6448,
        0xFF0C_BFD5,
        0x534E_99E4,
        0x2430_E6BE,
        0x6A71_E798,
        0x7D82_2B64,
        0x7D82_2B65,
        0x7D82_2B66,
        0x7D82_2B67,
        0x7D82_2B68,
        0x7D82_2B69,
        0x55C6_0293,
        0xFBBD_D223,
        0x2308_F06C,
        0x3988_FAEF,
        0xE4EE_BD70,
        0xD99F_C2E4,
        0x21D8_3E05,
        0xC8B8_FBF1,
        0xFE82_FDE0,
    ];
    NAMES[setting.min(24)]
}

/// The unit a setting's name carries in parentheses (`0x50FFB0`): metric
/// then imperial.
pub fn unit_key(setting: usize) -> Option<(u32, u32)> {
    match setting {
        3 | 7 => Some((0x5E1F_61EE, 0x6382_ECE0)),
        10 => Some((0xCBBC_8BF8, 0x8569_AB44)),
        17 | ECU_CURVE | TURBO_CURVE => Some((0x5B81_D613, 0xACB8_DFF3)),
        _ => None,
    }
}

/// The labels at a slider's two ends, low then high.
pub fn end_labels(setting: usize) -> (u32, u32) {
    match setting {
        3 | 7 => (0x2603_3125, 0xE667_08F3),
        0 | 4 | 1 | 5 | 2 | 6 => (0xE66D_2A8F, 0xE666_E852),
        8 => (0xE669_2B0A, 0xE669_E1C6),
        18 => (0x001C_0CC9, 0x02CB_DC28),
        9 => (0xCEBF_AA36, 0x95A7_073D),
        _ => (0xE66F_30DB, 0x36C3_0E70),
    }
}

/// A slider's name as its update writes it (`0x53CD30`): alone a label
/// (`0x50C900`), nothing where a file lacks it; with a unit, the name and
/// the unit each fetched with the default string where a file lacks one
/// (`0x4FF9D0`, `0xC01A6F63`) and printed `%s (%s)` (`0x79BEB0`).
pub fn setting_name(strings: &crate::language::Strings, setting: usize, metric: bool) -> String {
    let name = setting_label(setting);
    match unit_key(setting) {
        Some((metric_unit, imperial_unit)) => format!(
            "{} ({})",
            strings.resolve(name),
            strings.resolve(if metric { metric_unit } else { imperial_unit })
        ),
        None => label_text(strings, name),
    }
}

/// One row of a tuning page.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub setting: usize,
    /// A curve's point, 0 for the rest.
    pub point: usize,
    pub name: String,
    pub value: String,
    /// The words at the slider's ends.
    pub low: String,
    pub high: String,
    /// Where the value sits on the bar, 0 to 1 of the display range; the
    /// brake bias's handle runs the other way.
    pub share: f32,
}

/// The value as the row prints it: `%$2.2f`, a gear `%$2.1f`.
fn value_text(setting: usize, value: f32) -> String {
    if (10..=15).contains(&setting) {
        format!("{value:.1}")
    } else {
        format!("{value:.2}")
    }
}

/// `category`'s rows over `tuner`, only the settings it offers, their
/// words in `strings` ([`setting_name`]; the ends labels, `0x50C900` on
/// the slider's `+0x5C` and `+0x60`).
pub fn rows(tuner: &Tuner, category: Category, strings: &crate::language::Strings) -> Vec<Row> {
    let mut out = Vec::new();
    for &setting in category.settings() {
        if !tuner.available(setting) {
            continue;
        }
        let (low, high) = end_labels(setting);
        let points = if setting == ECU_CURVE || setting == TURBO_CURVE {
            CURVE_POINTS
        } else {
            1
        };
        for point in 0..points {
            let name = if points > 1 {
                // A point a row, named by its rpm (ours: the original's
                // graph puts the nine along an rpm axis).
                format!("{:.0} rpm", tuner.curve_rpm(point))
            } else {
                setting_name(strings, setting, tuner.metric)
            };
            let value = tuner.byte_value(setting, point, true);
            let (range_low, range_high) = tuner.display_range(setting);
            let mut share = if range_high > range_low {
                (value - range_low) / (range_high - range_low)
            } else {
                0.0
            };
            if setting == 18 {
                share = 1.0 - share;
            }
            out.push(Row {
                setting,
                point,
                name,
                value: value_text(setting, value),
                low: label_text(strings, low),
                high: label_text(strings, high),
                share: share.clamp(0.0, 1.0),
            });
        }
    }
    out
}

/// The page's sliders' own values while it is open.
#[derive(Clone, Debug, Default)]
pub struct Widgets {
    values: HashMap<(usize, usize), f32>,
}

impl Widgets {
    /// LEFT (-1) or RIGHT (+1) on a row: its value steps within the window
    /// and goes to the tuner as the screen's value. False when it was
    /// already at that end.
    pub fn step(
        &mut self,
        tuner: &mut Tuner,
        setting: usize,
        point: usize,
        direction: i32,
    ) -> bool {
        let Some((low, high)) = tuner.display_window(setting, point) else {
            return false;
        };
        let curve = setting == ECU_CURVE || setting == TURBO_CURVE;
        let step = if curve {
            (high - low) * 0.1
        } else {
            tuner.step(setting)
        };
        let now = *self
            .values
            .entry((setting, point))
            .or_insert_with(|| tuner.byte_value(setting, point, true));
        // The brake bias's handle runs the other way: RIGHT is Front, less
        // of the rear share.
        let direction = if setting == 18 { -direction } else { direction };
        let next = if direction > 0 {
            (now + step).min(high)
        } else {
            (now - step).max(low)
        };
        if next == now {
            return false;
        }
        self.values.insert((setting, point), next);
        tuner.apply(next, setting, point, true);
        // What the edit moved with it reads afresh: the other gears, the
        // nitrous pair's partner, the curve's other points.
        self.values
            .retain(|&(s, p), _| (s, p) == (setting, point) || !linked(s, setting));
        true
    }

    /// Reset (`PAD_BUTTON1`): the setting's bytes back to rest, and the car
    /// rebuilt from them, as a drivetrain row does at once (`0x50FDA0`).
    pub fn reset(&mut self, tuner: &mut Tuner, setting: usize) {
        tuner.reset(setting);
        tuner.rebuild();
        self.values.clear();
    }
}

/// Whether an edit to `edited` moves `other` too.
fn linked(other: usize, edited: usize) -> bool {
    other == edited
        || ((10..=15).contains(&other) && (10..=15).contains(&edited))
        || (matches!(other, 16 | 17) && matches!(edited, 16 | 17))
}

/// The tuning's two questions on MAIN (`UI_PerformanceDyno_MAIN`, its
/// handler `0x5647E0`), each `0x558790` with Yes `0xF770` and No `0x61C`
/// and the size by its body (`generic_dialog`).
///
/// - **Store**, `CONFIRM_SETTINGS_CHANGED_STORE` (`0x55A580`, Mode Select's
///   row): asked when the tuner's setup is not its profile's working copy
///   ([`asks_store`]). Yes `0x2B5DFEF6` keeps it (`0x50FC20`) and opens Mode
///   Select; No `0xB4EDEB6D` opens Mode Select without (`0x5648FA`), the
///   edits kept in the tuner, unstored (MAIN asks again), until Mode
///   Select's pick loads the picked working copy over them (`0x55A740` ->
///   `0x50FC60`), which never stores; BACK `0x34DC1BCF` stays on MAIN
///   (`0x538CA0`).
/// - **Save**, `CONFIRM_SETTINGS_CHANGED_SAVE` (`0x5647E0` on Quit
///   Tuning's `0x30ED2368`): asked when `0x50FD10` finds the tuner or any
///   working copy off the car's stored profiles and the profile has a save
///   point (`0x844AD8`) ([`asks_save`]); else tuning is left at once
///   (`0x53CC70`). Yes `0x24DD40CF` puts the profiles on the car
///   (`0x50FAE0`) and saves (`0x4A3100` with `0x151`); No `0x1FAB5998` puts
///   them on the car (`0x50FAE0`) and leaves (`0x53CC70`) unsaved; BACK
///   `0x34DC1BCF` stays on MAIN.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    Store,
    Save,
}

impl Ask {
    /// The body's language label and its hash.
    pub fn label(self) -> (&'static str, u32) {
        match self {
            Ask::Store => ("CONFIRM_SETTINGS_CHANGED_STORE", 0xA232_3032),
            Ask::Save => ("CONFIRM_SETTINGS_CHANGED_SAVE", 0x7185_1654),
        }
    }

    /// Yes's, No's and BACK's messages.
    pub fn messages(self) -> [u32; 3] {
        match self {
            Ask::Store => [0x2B5D_FEF6, 0xB4ED_EB6D, 0x34DC_1BCF],
            Ask::Save => [0x24DD_40CF, 0x1FAB_5998, 0x34DC_1BCF],
        }
    }
}

/// Quit Tuning's question (`0x564DD0`, the row's activation in its vtable
/// `0x79B760`, the row both MAIN builders make: the dyno's `0x5227E0` and a
/// test run's `0x53C9E0`), asked before anything is left: `0x558790` with
/// the empty package (sized by its body, `generic_dialog`), Yes `0xF770`
/// sending `0x30ED2368` (MAIN's handler `0x5647E0` then asks [`Ask::Save`]
/// or leaves, [`Leave`]), No `0x61C` and BACK both `0x34DC1BCF`, which
/// stay on MAIN (`0x538CA0`). Mode Select's BACK before a profile is picked
/// (`0x55A740` on `0x911AB364` with `0x83A63C` at `0xFF`) asks the same
/// question, the same three messages.
pub const QUIT_MESSAGES: [u32; 3] = [0x30ED_2368, 0x34DC_1BCF, 0x34DC_1BCF];

/// The session `0x564DD0` asks the online question in (`0x850078`).
pub const ONLINE_TUNING_SESSION: u32 = 0x100;
/// The career's session (`0x850078`).
pub const CAREER_SESSION: u32 = 1;

/// Quit Tuning's body (`0x564DD0`): online tuning's `0xFC820867`; in the
/// career (`0x850078` 1) `STRING_QUIT_GARAGE` when tuning returns to the
/// crib (`0x83A640` 0, `UI_CareerCrib.fng` by `0x53CC70`), else
/// `STRING_QUIT_PERFORMANCE` (`0x83A640` 1 or 2, the Performance or the
/// Customize shop; `(-(x != 0) & 0xCE5A854B) + 0xE5A0D45E`);
/// `CONFIRM_QUIT_TUNING` in every other session (Quick Race's 2, the main
/// menu's Customize `0x20`).
pub fn quit_body(session: u32, to_crib: bool) -> (&'static str, u32) {
    if session == ONLINE_TUNING_SESSION {
        ("OL_MSG_CONFIRM_QUIT_ONLINE_TUNING", 0xFC82_0867)
    } else if session == CAREER_SESSION && to_crib {
        ("STRING_QUIT_GARAGE", 0xE5A0_D45E)
    } else if session == CAREER_SESSION {
        ("STRING_QUIT_PERFORMANCE", 0xB3FB_59A9)
    } else {
        ("CONFIRM_QUIT_TUNING", 0x4081_3F63)
    }
}

/// How tuning is left once Quit Tuning's question is answered Yes
/// (`0x5647E0` on `0x30ED2368`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// [`Ask::Save`]'s Yes (`0x24DD40CF`): the tuner and the working copies
    /// become the car's profiles (`0x50FAE0`) and the game is saved
    /// (`0x4A3100` with `0x151`), then out.
    Saved,
    /// [`Ask::Save`]'s No (`0x1FAB5998`): the car's profiles (`0x50FAE0`),
    /// out unsaved (`0x53CC70`).
    Unsaved,
    /// No question ([`asks_save`] false: `0x50FD10` found nothing off the
    /// car's profiles, or Gameplay > Save is Off, `0x844AD8` clear): out at
    /// once (`0x564897`, `0x53CC70`), past `0x50FAE0` (`0x564892`), so
    /// nothing is put on the car; with Save Off any edits are dropped.
    Dropped,
}

impl Leave {
    /// [`Ask::Save`]'s answer: Yes saves, No leaves unsaved.
    pub fn answered(save: bool) -> Leave {
        if save {
            Leave::Saved
        } else {
            Leave::Unsaved
        }
    }

    /// Whether the edits become the car's profiles (`0x50FAE0`).
    pub fn puts_on_car(self) -> bool {
        matches!(self, Leave::Saved | Leave::Unsaved)
    }

    /// Whether the game is saved (`0x4A3100`).
    pub fn saves(self) -> bool {
        self == Leave::Saved
    }
}

/// `0x55A580`'s test (`0x59AE90`, all 41 bytes): the tuner's setup is not
/// its profile's working copy. No tuner, no question.
pub fn asks_store(
    tuner: Option<&crate::car_tuning::Setup>,
    working: &crate::car_tuning::Setup,
) -> bool {
    tuner.is_some_and(|setup| setup != working)
}

/// `0x50FD10` and `0x844AD8`: the tuner off the car's stored profile
/// `profile` (`0x50FCA0`), or any working copy off its stored one, with a
/// save point to write.
pub fn asks_save(
    tuner: Option<&crate::car_tuning::Setup>,
    profile: usize,
    working: &[crate::car_tuning::Setup; crate::car_tuning::PROFILE_COUNT],
    stored: &[crate::car_tuning::Setup; crate::car_tuning::PROFILE_COUNT],
    save_point: bool,
) -> bool {
    let tuner_off = tuner.is_some_and(|setup| Some(setup) != stored.get(profile));
    save_point && (tuner_off || working.iter().zip(stored).any(|(a, b)| a != b))
}

/// START on a tuning page (`PAD_START`, `0xB5AF2461`): whether it closes
/// the pages and resumes the scene behind them, the dyno's or the test
/// run's, the tuning going on unasked and unkept (no `0x50FAE0`).
///
/// - Mode Select (`0x55A740`): only with a profile picked (`0x83A63C` not
///   `0xFF`), `0x5F4240(1)`.
/// - MAIN (`0x5647E0`): with a scene behind (`0x5100E0`: in the dyno area,
///   `0x83A644`, or the world's player, `0x571A60`), the pages' hide
///   (`0x537C60` of `0xDE6EFF34` on `0x47FF4E7C`).
/// - Tune Settings (`0x55D910`) and its sliders (`0x5650C0`) and graphs
///   (`0x5654D0`): the car rebuilt (`0x5F6C20(1)`, the graphs'
///   `0x50FDD0`), the same hide or `0x5F4240(1)`.
/// - The dyno's Chart and Results: nothing; every one of them nothing
///   while a dyno run runs (`0x83A7A4`).
///
/// Each drops the PC's help bar (`0x5379A0` of `UI_PC_Help_Bar.fng`).
/// START in the scene brings MAIN back. Ours: in Bayview the shop's set is
/// the dyno's scene when Dyno scene is Off; the front end's Customize has
/// none (`scene` false). `None`: not a tuning page.
pub fn start_closes(
    page: crate::pause_menu::Page,
    profile_picked: bool,
    scene: bool,
) -> Option<bool> {
    use crate::pause_menu::Page;
    match page {
        Page::TuneModes => Some(profile_picked),
        Page::TuneMain => Some(scene),
        Page::TuneCategories | Page::TuneSliders => Some(true),
        Page::Dyno => Some(false),
        _ => None,
    }
}

/// Whether START closing the pages on `page` rebuilds the car first with
/// the tuning as it stands (`0x5F6C20(1)`): Tune Settings (`0x55D910`
/// calls it, `0x55DA1B`) and its sliders (`0x5650C0`, `0x565380`) and
/// graphs (`0x5654D0` through `0x50FDD0`, `0x56564B`), so the car behind
/// the pages is the one being tuned; Mode Select and MAIN close them over
/// the car as it is.
pub fn start_rebuilds(page: crate::pause_menu::Page) -> bool {
    use crate::pause_menu::Page;
    matches!(page, Page::TuneCategories | Page::TuneSliders)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_tuning::Setup;
    use crate::car_upgrades::{Levels, Shop};

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").ok()
    }

    fn extreme_240sx(globalb: &[u8]) -> Tuner {
        let shop = Shop::parse(globalb).unwrap();
        let mut parts = shop.fit(&Levels([3; 9])).parts;
        shop.fit_aero(&mut parts, [3; 4], false);
        Tuner::for_car(globalb, "240SX", &shop.fit_parts(parts), Setup::default()).unwrap()
    }

    fn english() -> Option<crate::language::Strings> {
        let bytes = std::fs::read("../nfsu2/LANGUAGES/English.bin").ok()?;
        Some(crate::language::Strings::parse(&bytes))
    }

    /// Each screen holds the icon row (`OPTION_MASTER`, `ICON_TITLE`, its
    /// slots), Tune Settings its padlock and MAIN its title; and every row's
    /// icon is in GLOBALB's or InGameCommon's pack.
    #[test]
    fn the_packages_and_icons_are_there() {
        use crate::feng::rest_check::{bundle, package};
        let Some(main) = package(BUNDLE, MAIN_PACKAGE) else {
            return;
        };
        let modes = package(BUNDLE, MODES_PACKAGE).unwrap();
        let settings = package(BUNDLE, SETTINGS_PACKAGE).unwrap();
        for (name, screen, rows) in [
            (MODES_PACKAGE, &modes, PROFILE_ROWS.len()),
            (MAIN_PACKAGE, &main, MainRow::TEST_RUN.len()),
            (SETTINGS_PACKAGE, &settings, Category::ALL.len()),
        ] {
            for object in ["OPTION_MASTER", "ICON_TITLE"] {
                assert!(!screen.named(object).is_empty(), "{name} {object}");
            }
            let slots = (1..=64)
                .take_while(|n| !screen.named(&format!("option_{n}")).is_empty())
                .count();
            assert!(slots >= rows, "{name} {slots}");
        }
        assert!(!settings.named("LOCK_MASTER").is_empty());
        assert!(main.objects.iter().any(|object| object.hash == MAIN_TITLE));
        let mut packs = crate::feng::texture_packs(&bundle("GLOBAL/GLOBALB.BUN").unwrap());
        packs.extend(crate::feng::texture_packs(
            &bundle("GLOBAL/InGameCommon.bun").unwrap(),
        ));
        let index = crate::feng::PackIndex::new(&packs);
        for icon in icons() {
            assert!(index.texture(&packs, icon).is_some(), "{icon:08X}");
        }
    }

    /// The Extreme 240SX's pages: every category open, the suspension's nine
    /// rows in the original's order with their units and ends, the
    /// drivetrain's six gears then the final drive, a curve's nine points.
    #[test]
    fn the_pages_list_the_original_rows() {
        let Some(globalb) = globalb() else {
            return;
        };
        let tuner = extreme_240sx(&globalb);
        assert!(Category::ALL.iter().all(|c| !c.locked(&tuner)));
        let Some(english) = english() else {
            return;
        };
        let suspension = rows(&tuner, Category::Suspension, &english);
        let names: Vec<&str> = suspension.iter().map(|r| r.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "Front Lowering (cm)",
                "Rear Lowering (cm)",
                "Front Springs",
                "Rear Springs",
                "Front Shocks",
                "Rear Shocks",
                "Front Sway Bar",
                "Rear Sway Bar",
                "Steering Ratio",
            ]
        );
        assert_eq!(
            (suspension[2].low.as_str(), suspension[2].high.as_str()),
            ("Soft", "Hard")
        );
        // At rest the springs read 75 on a range of 12 to 84: 8.75 of 0..10.
        assert_eq!(suspension[2].value, "8.75");
        let drivetrain = rows(&tuner, Category::Drivetrain, &english);
        assert_eq!(drivetrain.len(), 7);
        assert_eq!(drivetrain[0].name, "1st Gear (KM/H)");
        assert_eq!(drivetrain[6].setting, 9);
        assert_eq!(rows(&tuner, Category::Ecu, &english).len(), CURVE_POINTS);
        let stock = Shop::parse(&globalb)
            .map(|shop| shop.fit_parts([false; 68]))
            .unwrap();
        let stock = Tuner::for_car(&globalb, "240SX", &stock, Setup::default()).unwrap();
        assert!(Category::ALL.iter().all(|c| c.locked(&stock)));
    }

    /// RIGHT on the front springs runs up to the window's top in four,
    /// 84, and one more does nothing; reset puts it back at 75. LEFT on the
    /// bottle's duration moves the nitrous torque the other way.
    #[test]
    fn a_slider_steps_to_its_window_and_resets() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut tuner = extreme_240sx(&globalb);
        let mut widgets = Widgets::default();
        let mut moved = 0;
        while widgets.step(&mut tuner, 0, 0, 1) {
            moved += 1;
            assert!(moved < 100);
        }
        // From rest at 8.75 of the 0 to 10 window, a thirtieth a press.
        assert_eq!(moved, 4);
        let lane =
            |t: &Tuner, at: usize| f32::from_le_bytes(t.record[at..at + 4].try_into().unwrap());
        assert!(
            (lane(&tuner, 0x284) - 84.0).abs() < 1e-3,
            "{}",
            lane(&tuner, 0x284)
        );
        assert_eq!(tuner.setup.byte(0, 0), 113);
        widgets.reset(&mut tuner, 0);
        assert_eq!(tuner.setup.byte(0, 0), 100);
        assert!((lane(&tuner, 0x284) - 75.0).abs() < 1e-3);

        let torque = lane(&tuner, 0x3BC);
        assert!(widgets.step(&mut tuner, 16, 0, -1));
        assert!(lane(&tuner, 0x3B0) < 6.0 && lane(&tuner, 0x3BC) > torque);
        assert_eq!(
            u16::from(tuner.setup.byte(16, 0)) + u16::from(tuner.setup.byte(17, 0)),
            200
        );
    }

    /// The tuning's questions as `0x55A580` and `0x5647E0` ask them: the
    /// tuner (`ecx = [0x83A540] + 0x14`) against the working copy
    /// (`0x83A544 + profile * 0x29`), the bodies and messages pushed, and
    /// what each answer calls.
    #[test]
    fn the_tunings_questions_are_maines() {
        let a = Setup::default();
        let mut b = a;
        b.0[3] = 7;
        assert!(!asks_store(None, &a));
        assert!(!asks_store(Some(&a), &a));
        assert!(asks_store(Some(&b), &a));
        let profiles = [a; crate::car_tuning::PROFILE_COUNT];
        assert!(!asks_save(Some(&a), 1, &profiles, &profiles, true));
        assert!(asks_save(Some(&b), 1, &profiles, &profiles, true));
        assert!(!asks_save(Some(&b), 1, &profiles, &profiles, false));
        let mut working = profiles;
        working[4] = b;
        assert!(asks_save(Some(&a), 1, &working, &profiles, true));
    }

    /// Quit Tuning's question (`0x564DD0`): the row's vtable `0x79B760`
    /// in both MAIN builders, the body by the session and the return
    /// screen, the empty package, Yes `0x30ED2368`, No and BACK
    /// `0x34DC1BCF`; Mode Select's BACK (`0x55A740`) asking the same.
    #[test]
    fn quit_tuning_asks_first() {
        assert_eq!(
            quit_body(CAREER_SESSION, true),
            ("STRING_QUIT_GARAGE", 0xE5A0_D45E)
        );
        assert_eq!(
            quit_body(CAREER_SESSION, false).0,
            "STRING_QUIT_PERFORMANCE"
        );
        assert_eq!(quit_body(2, true).0, "CONFIRM_QUIT_TUNING");
        assert_eq!(quit_body(0x20, false).0, "CONFIRM_QUIT_TUNING");
        assert_eq!(
            quit_body(ONLINE_TUNING_SESSION, true).0,
            "OL_MSG_CONFIRM_QUIT_ONLINE_TUNING"
        );
        for (session, crib) in [(1, true), (1, false), (2, true), (0x100, false)] {
            let (label, hash) = quit_body(session, crib);
            assert_eq!(crate::car_materials::bstring_hash(label), hash, "{label}");
        }
    }

    /// Quit Tuning's Yes in MAIN's handler (`0x5647E0` on `0x30ED2368`,
    /// `0x56494A`): `0x50FD10`'s test and the save point (`0x844AD8`)
    /// each jump, when clear, to `0x564897`, the `0x53CC70` call just past
    /// Save's No's `0x50FAE0` (`0x564892`): no question, nothing on the
    /// car. Yes puts and saves, No puts and leaves.
    #[test]
    fn a_skipped_save_question_drops_the_edits() {
        assert_eq!(Leave::answered(true), Leave::Saved);
        assert_eq!(Leave::answered(false), Leave::Unsaved);
        assert!(Leave::Saved.puts_on_car() && Leave::Saved.saves());
        assert!(Leave::Unsaved.puts_on_car() && !Leave::Unsaved.saves());
        assert!(!Leave::Dropped.puts_on_car() && !Leave::Dropped.saves());
    }

    /// `start_rebuilds` on the exe: Tune Settings' and the sliders'
    /// START branches call `0x5F6C20` with 1, the graphs' through
    /// `0x50FDD0`, which is `0x5F6C20(1)`; Mode Select's and MAIN's call
    /// neither.
    #[test]
    fn start_rebuilds_the_car_on_the_settings() {
        use crate::pause_menu::Page;
        for page in [Page::TuneCategories, Page::TuneSliders] {
            assert!(start_rebuilds(page), "{page:?}");
        }
        for page in [Page::TuneModes, Page::TuneMain, Page::Dyno, Page::Garage] {
            assert!(!start_rebuilds(page), "{page:?}");
        }
    }

    /// `start_closes` on the exe: each page's `0xB5AF2461` branch, its
    /// gates and what it calls, none of them Quit Tuning's `0x50FAE0`.
    #[test]
    fn start_closes_the_pages_and_keeps_tuning() {
        use crate::pause_menu::Page;
        assert_eq!(start_closes(Page::TuneModes, false, true), Some(false));
        assert_eq!(start_closes(Page::TuneModes, true, false), Some(true));
        assert_eq!(start_closes(Page::TuneMain, true, true), Some(true));
        assert_eq!(start_closes(Page::TuneMain, true, false), Some(false));
        for page in [Page::TuneCategories, Page::TuneSliders] {
            assert_eq!(start_closes(page, true, false), Some(true), "{page:?}");
        }
        assert_eq!(start_closes(Page::Dyno, true, true), Some(false));
        assert_eq!(start_closes(Page::Garage, true, true), None);
    }
}
