//! The original's tuning screens over a live [`Tuner`] (item 80,
//! `tools/research-dyno/DYNO.md` 4): which rows each page lists, the words
//! and values they show, and what LEFT, RIGHT and reset do.
//!
//! The pages are the dyno's: Mode Select picks one of the five profiles
//! (`UI_PerformanceTuning_Setting`), MAIN offers Tune Settings, the dyno run,
//! Mode Select and Quit Tuning (`UI_PerformanceDyno_MAIN`), Tune Settings
//! lists the seven categories (`UI_PerformanceTuning_Master`), and each
//! category its own screen (`crate::tuning_screens`): sliders
//! (`UI_PerformanceTuning_Sliders`, `_Drivetrain`), the ECU's and the
//! turbo's nine-point graph (`_Graph`) and the nitrous's one control
//! (`_NOS`).
//!
//! A slider steps by a thirtieth of its window (`0x522560`), is held to the
//! window (`0x5101E0`, `0x510240`), applied as the screen's value
//! (`0x5B4670`) and then read back from the byte that left
//! (`0x5B3E40`, `0x564F10`), so a step is a whole number of the byte's
//! hundredths. A curve's point steps a tenth (`0x549E50`) and reads back
//! the same way; the nitrous's control steps a tenth and keeps its own
//! value while the page is open (`0x523210`).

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

/// The labels under a slider's two ends, low then high: none on a gear's,
/// the curves' and the nitrous's.
pub fn end_labels(setting: usize) -> Option<(u32, u32)> {
    Some(match setting {
        10..=15 | 16 | 17 | ECU_CURVE | TURBO_CURVE => return None,
        3 | 7 => (0x2603_3125, 0xE667_08F3),
        0 | 4 | 1 | 5 | 2 | 6 => (0xE66D_2A8F, 0xE666_E852),
        8 => (0xE669_2B0A, 0xE669_E1C6),
        18 => (0x001C_0CC9, 0x02CB_DC28),
        9 => (0xCEBF_AA36, 0x95A7_073D),
        _ => (0xE66F_30DB, 0x36C3_0E70),
    })
}

/// A setting's tip (`DYNO_TIP_*`), the text `PAD_BUTTON4` opens in a notice
/// (`0x558430`): the sliders' by `0x510120`, the ECU's, the turbo's and the
/// nitrous's by the page (`0x5654D0` on the category, `0x83A648`).
pub fn tip(setting: usize) -> u32 {
    match setting {
        0 | 4 => 0xD7C2_416A,
        1 | 5 => 0x6AD0_772F,
        2 | 6 => 0xC455_3F70,
        3 | 7 => 0xF51B_D160,
        8 => 0x184A_B1A3,
        9 => 0x2EA4_3025,
        10..=15 => 0xE2E9_8554,
        18 => 0x76E7_21C7,
        19 | 20 => 0xC7E6_E649,
        21 | 22 => 0x9DCC_6E8B,
        ECU_CURVE => 0xDACF_52C1,
        TURBO_CURVE => 0xCD08_5170,
        _ => 0x46B4_1BB8,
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

/// One setting of a tuning page, or one point of its curve, as the tuner
/// holds it: everything a screen draws of it, in display units.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    pub setting: usize,
    /// A curve's point, 0 for the rest, and where it sits (idle to the
    /// limiter in eighths).
    pub point: usize,
    pub rpm: f32,
    /// Its name with its unit; a curve point's rpm (ours, for the run log:
    /// the graph names no point).
    pub name: String,
    pub value: String,
    /// The words under the slider's ends, empty where it has none.
    pub low: String,
    pub high: String,
    /// The value its byte stands for (`0x5B3E40`).
    pub at: f32,
    /// What the fitted parts allow (`0x5B2980`).
    pub window: (f32, f32),
    /// The setting's whole range (`0x5B09A0`), the bar's ends.
    pub range: (f32, f32),
}

impl Row {
    /// Where the value sits on the bar, 0 to 1 of the range.
    pub fn share(&self) -> f32 {
        let (low, high) = self.range;
        if high > low {
            ((self.at - low) / (high - low)).clamp(0.0, 1.0)
        } else {
            0.0
        }
    }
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
/// words in `strings` ([`setting_name`]; the ends' labels, `0x50C900` on
/// the slider's `+0x5C` and `+0x60`).
pub fn rows(tuner: &Tuner, category: Category, strings: &crate::language::Strings) -> Vec<Row> {
    let mut out = Vec::new();
    for &setting in category.settings() {
        if !tuner.available(setting) {
            continue;
        }
        let curve = setting == ECU_CURVE || setting == TURBO_CURVE;
        let end = |label: Option<u32>| label.map_or(String::new(), |l| label_text(strings, l));
        let ends = end_labels(setting);
        let range = tuner.display_range(setting);
        for point in 0..if curve { CURVE_POINTS } else { 1 } {
            let at = tuner.byte_value(setting, point, true);
            let rpm = if curve { tuner.curve_rpm(point) } else { 0.0 };
            out.push(Row {
                setting,
                point,
                rpm,
                name: if curve {
                    format!("{rpm:.0} rpm")
                } else {
                    setting_name(strings, setting, tuner.metric)
                },
                value: value_text(setting, at),
                low: end(ends.map(|(low, _)| low)),
                high: end(ends.map(|(_, high)| high)),
                at,
                window: tuner.display_window(setting, point).unwrap_or(range),
                range,
            });
        }
    }
    out
}

/// How many rows `category`'s page steps through with UP and DOWN: its
/// sliders; the graph and the nitrous are one control each.
pub fn row_count(tuner: &Tuner, category: Category) -> usize {
    match category {
        Category::Ecu | Category::Turbo | Category::Nitrous => 1,
        _ => category
            .settings()
            .iter()
            .filter(|&&setting| tuner.available(setting))
            .count(),
    }
}

/// What a page keeps while it is open.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Widgets {
    /// The graph's current point, the first as it opens (`0x550580`).
    pub point: usize,
    /// The nitrous control's own value, once it has moved (`0x523210`).
    nitrous: Option<f32>,
}

impl Widgets {
    /// A slider's LEFT (-1) or RIGHT (+1), a curve point's DOWN or UP, the
    /// nitrous's LEFT or RIGHT: the value steps within its window and goes
    /// to the tuner as the screen's value. Whether a byte moved.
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
        let nitrous = matches!(setting, 16 | 17);
        let step = if nitrous || setting == ECU_CURVE || setting == TURBO_CURVE {
            (high - low) * 0.1
        } else {
            tuner.step(setting)
        };
        let now = self
            .nitrous
            .filter(|_| nitrous)
            .unwrap_or_else(|| tuner.byte_value(setting, point, true));
        let next = if direction > 0 {
            (now + step).min(high)
        } else {
            (now - step).max(low)
        };
        if next == now {
            return false;
        }
        let before = tuner.setup;
        tuner.apply(next, setting, point, true);
        self.nitrous = nitrous.then_some(next);
        tuner.setup != before
    }

    /// The nitrous control's value on its bar: its own while the page is
    /// open, else the byte's.
    pub fn nitrous(&self, tuner: &Tuner) -> f32 {
        self.nitrous
            .unwrap_or_else(|| tuner.byte_value(16, 0, true))
    }

    /// LEFT (-1) and RIGHT (+1) along the graph's nine points, round at the
    /// ends (`0x522EB0`).
    pub fn pick(&mut self, direction: i32) {
        let points = CURVE_POINTS as i32;
        self.point = (self.point as i32 + direction).rem_euclid(points) as usize;
    }

    /// "Reset to default" (`PAD_BUTTON1`): the setting's bytes back to rest
    /// (a curve's nine, the nitrous's pair), and the car rebuilt from them.
    /// The original rebuilds at once for a gear, a curve and the nitrous
    /// (`0x50FDA0`), and for any other slider as the pages are left.
    pub fn reset(&mut self, tuner: &mut Tuner, setting: usize) {
        tuner.reset(setting);
        tuner.rebuild();
        self.nitrous = None;
    }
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

/// Whether tuning stands in the dyno (`0x83A7A4`): set on entering tuning
/// (`0x50F800`), by Return To Dyno (`0x50F7E0`) and by the Chart of a new
/// run (`0x557A10`); clear on a test track, once Test Run has left the dyno
/// (`0x53C929`).
fn in_dyno(on_track: bool) -> bool {
    !on_track
}

/// START (`PAD_START`, `0xB5AF2461`) does nothing on a tuning page in the
/// dyno: Mode Select (`0x55A91C`), MAIN (`0x564B4B`), Tune Settings
/// (`0x55D9F5`), its sliders (`0x56535A`) and graphs (`0x565635`) test
/// `0x83A7A4` before anything else, and the Chart and the Results have no
/// branch for it. On a test track it goes back to the run from any of them.
pub fn start_refused(page: crate::pause_menu::Page, on_track: bool) -> bool {
    use crate::pause_menu::Page;
    in_dyno(on_track)
        && matches!(
            page,
            Page::TuneModes
                | Page::TuneMain
                | Page::TuneCategories
                | Page::TuneSliders
                | Page::Dyno
        )
}

/// BACK (`PAD_BACK`, `0x911AB364`) does nothing on MAIN in the dyno: its
/// handler (`0x5647E0`) returns on it before its base's, so without a sound
/// either, and its bar names Continue alone (`help_bar::Shop::DynoMain`).
/// Mode Select and Quit Tuning are the ways off it. On a test track BACK
/// goes back to the run.
pub fn back_refused(page: crate::pause_menu::Page, on_track: bool) -> bool {
    in_dyno(on_track) && page == crate::pause_menu::Page::TuneMain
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
        extreme_240sx_tuned(globalb, Setup::default())
    }

    fn extreme_240sx_tuned(globalb: &[u8], setup: Setup) -> Tuner {
        let shop = Shop::parse(globalb).unwrap();
        let mut parts = shop.fit(&Levels([3; 9])).parts;
        shop.fit_aero(&mut parts, [3; 4], false);
        Tuner::for_car(globalb, "240SX", &shop.fit_parts(parts), setup).unwrap()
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
        for category in Category::ALL {
            let sliders = category.settings().len();
            let count = match category {
                Category::Ecu | Category::Turbo | Category::Nitrous => 1,
                _ => sliders,
            };
            assert_eq!(row_count(&tuner, category), count, "{category:?}");
        }
        let stock = Shop::parse(&globalb)
            .map(|shop| shop.fit_parts([false; 68]))
            .unwrap();
        let stock = Tuner::for_car(&globalb, "240SX", &stock, Setup::default()).unwrap();
        assert!(Category::ALL.iter().all(|c| c.locked(&stock)));
    }

    /// A saved tuning reads as it did when every page was one plain list:
    /// what those rows printed of these 41 bytes, setting by setting.
    #[test]
    fn a_saved_tuning_prints_what_it_did() {
        let Some(globalb) = globalb() else {
            return;
        };
        let mut bytes = [0u8; crate::car_tuning::SETUP_BYTES];
        for (index, byte) in bytes.iter_mut().enumerate() {
            *byte = (index * 37 % 201) as u8;
        }
        let mut tuner = extreme_240sx_tuned(&globalb, Setup(bytes));
        tuner.metric = true;
        let kept = tuner.setup;
        let printed: [&[&str]; 7] = [
            &[
                "-3.01", "-4.11", "0.05", "9.96", "3.03", "10.00", "5.92", "0.05", "1.09",
            ],
            &["55.9", "186.2", "224.5", "235.7", "248.0", "294.1", "4.15"],
            &["10.00", "0.20"],
            &["10.00", "10.00", "-0.39"],
            &[
                "141.10", "204.20", "267.30", "345.40", "374.00", "268.80", "278.90", "259.52",
                "262.86",
            ],
            &[
                "19.75", "0.00", "3.60", "42.85", "96.90", "160.95", "205.00", "154.40", "149.11",
            ],
            &["11.00", "0.10"],
        ];
        let none = crate::language::Strings::default();
        for (category, printed) in Category::ALL.into_iter().zip(printed) {
            let rows = rows(&tuner, category, &none);
            let values: Vec<&str> = rows.iter().map(|row| row.value.as_str()).collect();
            assert_eq!(values, printed, "{category:?}");
        }
        assert_eq!(tuner.setup, kept);
    }

    /// RIGHT on the front springs runs up to the window's top, 84, in
    /// five, a thirtieth of the window a press less what the byte rounds
    /// off, and one more does nothing; reset puts it back at 75. LEFT on
    /// the bottle's duration moves the nitrous torque the other way.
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
        // From rest at 8.75 of the 0 to 10 window: 0.33 a press, 3 of the
        // byte's hundredths (`0x5B3E40` read back, `0x564F10`).
        assert_eq!(moved, 5);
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

        // The brake bias goes the way of its value, whatever its ends'
        // words say (`0x5B2800` has no case of its own for it).
        let bias = tuner.byte_value(18, 0, true);
        assert!(widgets.step(&mut tuner, 18, 0, 1));
        assert!(tuner.byte_value(18, 0, true) > bias);
        widgets.reset(&mut tuner, 18);
        assert_eq!(tuner.byte_value(18, 0, true), bias);

        let torque = lane(&tuner, 0x3BC);
        assert!(widgets.step(&mut tuner, 16, 0, -1));
        assert!(lane(&tuner, 0x3B0) < 6.0 && lane(&tuner, 0x3BC) > torque);
        assert_eq!(
            u16::from(tuner.setup.byte(16, 0)) + u16::from(tuner.setup.byte(17, 0)),
            200
        );
        // The nitrous's control keeps its own value, a tenth of its window
        // a press, until the pair is reset.
        let (low, high) = tuner.display_window(16, 0).unwrap();
        let mut presses = 1;
        while widgets.step(&mut tuner, 16, 0, -1) {
            presses += 1;
        }
        assert!(presses <= 10, "{presses}");
        assert_eq!(widgets.nitrous(&tuner), low);
        assert!(widgets.step(&mut tuner, 16, 0, 1));
        assert!((widgets.nitrous(&tuner) - low - (high - low) * 0.1).abs() < 1e-4);
        widgets.reset(&mut tuner, 16);
        assert_eq!(
            (tuner.setup.byte(16, 0), tuner.setup.byte(17, 0)),
            (100, 100)
        );
        assert_eq!(widgets.nitrous(&tuner), tuner.byte_value(16, 0, true));

        // A curve's point moves a tenth of its window, taking its
        // neighbours along.
        let before = tuner.setup;
        assert!(widgets.step(&mut tuner, ECU_CURVE, 4, 1));
        assert!(tuner.setup.byte(ECU_CURVE, 4) > before.byte(ECU_CURVE, 4));
        widgets.reset(&mut tuner, ECU_CURVE);
        assert_eq!(tuner.setup, before);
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

    /// The dyno's pages against the executable: the flag's writers, each
    /// START branch's test of it, and MAIN's BACK and bar.
    #[test]
    fn the_dyno_s_pages_take_no_start_nor_main_back() {
        use crate::pause_menu::Page;
        for page in [
            Page::TuneModes,
            Page::TuneMain,
            Page::TuneCategories,
            Page::TuneSliders,
            Page::Dyno,
        ] {
            assert!(start_refused(page, false), "{page:?}");
            assert!(!start_refused(page, true), "{page:?} on a track");
            assert_eq!(
                back_refused(page, false),
                page == Page::TuneMain,
                "{page:?}"
            );
            assert!(!back_refused(page, true), "{page:?} on a track");
        }
        for page in [Page::Garage, Page::Options, Page::Root] {
            assert!(!start_refused(page, false), "{page:?}");
            assert!(!back_refused(page, false), "{page:?}");
        }
        // The rows that lead off MAIN with BACK gone.
        for row in [MainRow::ModeSelect, MainRow::QuitTuning] {
            assert!(MainRow::rows(false).contains(&row), "{row:?}");
        }
    }
}
