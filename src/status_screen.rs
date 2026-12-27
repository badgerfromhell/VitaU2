//! The career's status screen (item 70, research note N67,
//! `tools/research-next/NEXT.md` "N67 — status screen",
//! `n67_handover_spec.json`, `n67_flow_spec.json`, `n67_stats_spec.json`,
//! `n67_display_spec.json`): its pages, the way between them, the snapshot
//! it reads, the Career page's rows, the Region and DVD pages' writes and
//! the Master's input.
//!
//! - **Opening** (`JOY_EVENT_REQUEST_LEGEND`, `0xC1`, the PC's Career
//!   Statistics key; flow `0x13`, `0x606730`, with the flow at 4 or more:
//!   career free roam, `0x500B60`): `UI_Status_Master.fng` (in
//!   `GLOBAL/GLOBALB.BUN`) snapshots the career (`0x4E1B80` -> `0x528A60`,
//!   [`Snapshot`]) and opens on Overall Career Statistics
//!   (`UI_Status_Career.fng`).
//! - **The pages** (`0x4CC5C0`, [`tabs`]): before stage 6 also the stage's
//!   page (`UI_Status_Region.fng`: Intro Status at stage 0, else "Stage %d -
//!   %s Status" with the region's name) and DVD Unlocks
//!   (`UI_Status_DVD.fng`); from stage 6 the Career page alone.
//! - **Paging** (`0x4B1E60`, `0x4B1DF0`, [`switch`]): Left and Right, no
//!   wrap; the arrows hide at the first and the last page.
//! - **The Master's input** (`0x4B1F20`..`0x4B2034`, [`Master`]): Accept and
//!   Back are ignored on the clock tick the Master was made at; otherwise
//!   they set the closing flag, and the next tick removes the Master and
//!   steps the flow back (`0x5F4240(1)`).
//! - **The Career page's rows** (`0x4E13C0`, [`career_rows`]): Overall
//!   Status and its six values, Races Won and its six kinds, Rewards and its
//!   three, Total Reputation and Average Reputation Per Race each with their
//!   admitted stages, Hidden Shops Discovered and its admitted regions when
//!   the first stage is complete, Unlocks and Parts Unlocked. Seven rows
//!   show at once (`0x566BF789 + i` the label, `0xA148528A + i` the value,
//!   `0x28887216 + i` the backing); Up and Down scroll them (`0x4B1B60`,
//!   [`scroll`]).
//! - **The formats** (`0x4B1780`, [`Value`]): a fraction as its whole
//!   percent, truncated, `%d %%`, with its meter; a float `%.1f`; a ratio
//!   `%d/%d`; the rest `%d`. A heading's text `0xFFCAF48A` and its backing's
//!   alpha `0xDC`, a value's white and `0x7D`, the backing's colour kept.
//! - **The Region page** (`0x497040`, [`region_writes`]) and **the DVD page**
//!   (`0x497330`, [`dvd_writes`]).
//!
//! Races Entered (`0x85AD40 + 0x872C`, each engage's count, `0x541160`) is
//! the save's (`savegame::SaveGame::races_entered`) and the win percent the
//! wins over it ([`Snapshot::of_career`]); Total Spent On Car (`+0x7F0` of
//! the car in use, what its purchases cost) the caller's, from the car's
//! save (`savegame::CarSave::spent`). Parts Unlocked (`0x515470` over
//! `0x5017F0`) is the caller's too, from the price lanes
//! (`shop_access::parts_unlocked`).

/// The packages, `GLOBAL/GLOBALB.BUN`'s.
pub const MASTER: &str = "UI_Status_Master.fng";
pub const CAREER: &str = "UI_Status_Career.fng";
pub const REGION: &str = "UI_Status_Region.fng";
pub const DVD: &str = "UI_Status_DVD.fng";

/// The tabs' language keys.
pub mod tab {
    pub const CAREER: u32 = 0xA353_2050;
    pub const INTRO: u32 = 0xD56A_FE23;
    /// "Stage %d - %s Status", the region's name `0xC08AF0B2 + stage`.
    pub const STAGE: u32 = 0x94D3_715B;
    pub const REGION_NAME_BASE: u32 = 0xC08A_F0B2;
    pub const DVD: u32 = 0x74E4_99B0;
}

/// One page and its tab's key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tab {
    pub package: &'static str,
    pub key: u32,
}

/// `0x4CC5C0`: the pages for the career's stage (`0x862838`).
pub fn tabs(stage: u32) -> Vec<Tab> {
    let mut tabs = vec![Tab {
        package: CAREER,
        key: tab::CAREER,
    }];
    if stage < 6 {
        tabs.push(Tab {
            package: REGION,
            key: if stage == 0 { tab::INTRO } else { tab::STAGE },
        });
        tabs.push(Tab {
            package: DVD,
            key: tab::DVD,
        });
    }
    tabs
}

/// The region's name key for a stage's tab.
pub fn region_name_key(stage: u32) -> u32 {
    tab::REGION_NAME_BASE.wrapping_add(stage)
}

/// A tab's title: the language's text, the stage's filled in.
pub fn tab_title(tab: Tab, stage: u32, word: &dyn Fn(u32) -> String) -> String {
    if tab.key == tab::STAGE {
        word(tab::STAGE)
            .replacen("%d", &stage.to_string(), 1)
            .replacen("%s", &word(region_name_key(stage)), 1)
    } else {
        word(tab.key)
    }
}

/// `0x4B1E60`: the page after Left (`next` false) or Right, `None` at the
/// end it would pass.
pub fn switch(page: usize, next: bool, count: usize) -> Option<usize> {
    if next {
        (page + 1 < count).then_some(page + 1)
    } else {
        page.checked_sub(1)
    }
}

/// Rows shown at once.
pub const VISIBLE: usize = 7;

/// `0x4B1B60`: the Career page's scroll after Up (`down` false) or Down,
/// within `0..=maximum`.
pub fn scroll(index: usize, maximum: usize, down: bool) -> usize {
    if down {
        if index < maximum {
            index + 1
        } else {
            index
        }
    } else {
        index.saturating_sub(1)
    }
}

/// The Master's messages.
pub mod message {
    pub const READY: u32 = 0x35F8_620B;
    pub const ACCEPT: u32 = 0x0C40_7210;
    pub const PRESS_ACCEPT: u32 = 0x4064_15E3;
    pub const BACK: u32 = 0x911A_B364;
    pub const TICK: u32 = 0xC983_56BA;
    pub const LEFT: u32 = 0x9120_409E;
    pub const RIGHT: u32 = 0xB597_1BF1;
    /// The cursor on an arrow (`0x52D100`: the previous one 1, the next 2).
    pub const CURSOR: u32 = 0x9803_F6E2;
}

/// What the Master's handler does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MasterStep {
    None,
    /// Accept or Back taken: the closing flag set.
    Closing,
    /// The tick after: the Master removed, the flow stepped back.
    Close,
    /// Left (`false`) or Right.
    Page(bool),
}

/// The Master's closing flag (`0x837AA4`) and its handler (`0x4B1F20`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Master {
    pub closing: u8,
}

impl Master {
    /// One message; `same_clock` when the clock still reads the Master's
    /// stamp (`+0x100`), `hit` the cursor's arrow.
    pub fn message(&mut self, message: u32, same_clock: bool, hit: u8) -> MasterStep {
        match message {
            message::ACCEPT | message::PRESS_ACCEPT | message::BACK if !same_clock => {
                self.closing = 1;
                MasterStep::Closing
            }
            message::TICK if self.closing != 0 => {
                self.closing = 0;
                MasterStep::Close
            }
            message::LEFT => MasterStep::Page(false),
            message::RIGHT => MasterStep::Page(true),
            message::CURSOR if hit == 1 => MasterStep::Page(false),
            message::CURSOR if hit == 2 => MasterStep::Page(true),
            _ => MasterStep::None,
        }
    }
}

/// A value as `0x4B1780` and the row helpers print it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Value {
    Integer(i32),
    /// Its whole percent, truncated, and a meter.
    Fraction(f32),
    /// `%.1f`.
    Float(f32),
    Ratio(i32, i32),
}

impl Value {
    pub fn text(self) -> String {
        match self {
            Value::Integer(n) => n.to_string(),
            Value::Fraction(f) => format!("{} %", (f64::from(f) * 100.0).trunc() as i64),
            Value::Float(f) => format!("{f:.1}"),
            Value::Ratio(a, b) => format!("{a}/{b}"),
        }
    }

    /// The meter's value, a fraction's only (the slider bounds it).
    pub fn meter(self) -> Option<f32> {
        match self {
            Value::Fraction(f) => Some(f),
            _ => None,
        }
    }
}

/// A stage's DVD rows (`0x9C + 0x28 stage`): each threshold and whether it
/// is done, the count and the stage's magazines.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DvdStage {
    pub rows: Vec<(f32, bool)>,
    pub magazines: i32,
}

/// The snapshot the pages read (`0x835C00`, `0x528A60`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Snapshot {
    /// `+0x00`.
    pub bank: i32,
    /// `+0x04`, `+0x08`, `+0x0C`.
    pub entered: i32,
    pub wins: i32,
    pub win_fraction: f32,
    /// `+0x10` circuit, `+0x14` sprint, `+0x18` drag, `+0x1C` drift, `+0x20`
    /// Street X, `+0x24` U.R.L.
    pub circuit: i32,
    pub sprint: i32,
    pub drag: i32,
    pub drift: i32,
    pub street_x: i32,
    pub url: i32,
    /// `+0x28` won, `+0x2C` total.
    pub magazines: (i32, i32),
    /// `+0x30`.
    pub sponsors: i32,
    /// `+0x34 + 4 stage`: found and total, signed shorts, stages 0 to 7.
    pub hidden_shops: [(i16, i16); 8],
    /// `+0x54`.
    pub parts: f32,
    /// `+0x68`.
    pub completion: f32,
    /// `+0x6C`..`+0x98`: the current stage and its done and quota pairs.
    pub stage: i32,
    pub regular: (i32, i32),
    pub url_races: (i32, i32),
    pub sponsor_races: (i32, i32),
    /// `+0x88`/`+0x8C` all DVDs, `+0x90`/`+0x94` the stage's.
    pub dvds: (i32, i32),
    pub stage_dvds: (i32, i32),
    pub stage_completion: f32,
    /// `+0x9C + 0x28 stage`, stages 0 to 5.
    pub dvd_stages: [DvdStage; 6],
    /// `+0x1DC + 4 stage`, `+0x1FC + 4 stage`.
    pub reputation: [f32; 8],
    pub average: [f32; 8],
}

fn i32_at(b: &[u8], o: usize) -> i32 {
    b.get(o..o + 4)
        .map_or(0, |s| i32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn f32_at(b: &[u8], o: usize) -> f32 {
    f32::from_bits(i32_at(b, o) as u32)
}

fn i16_at(b: &[u8], o: usize) -> i16 {
    b.get(o..o + 2)
        .map_or(0, |s| i16::from_le_bytes([s[0], s[1]]))
}

/// The regular, U.R.L. and sponsor quotas by stage (`0x7F7BA8 + 0x10
/// stage`, compiled, `SPEED2.EXE`'s).
pub const QUOTAS: [[i32; 3]; 6] = [
    [0, 0, 0],
    [5, 0, 0],
    [10, 3, 3],
    [20, 3, 5],
    [30, 3, 7],
    [35, 3, 9],
];

/// What [`Snapshot::of_career`] reads of the port's career.
pub struct Career<'a> {
    pub bank: i32,
    /// The races entered (`+0x872C`).
    pub entered: i32,
    /// The catalogue's events (`0x34A11`): hash, category (`+0x34`) and
    /// race type (`+0x0F`), in order.
    pub events: &'a [(u32, u8, u8)],
    /// The objectives (`0x34A16`): hash, type (`+0x24`), stage (`+0x25`) and
    /// threshold (`+0x3C`), in order.
    pub photos: &'a [(u32, u8, u8, f32)],
    /// The shops (`0x34A12`): hash, discovery (`+0x51`) and stage (`+0x9D`).
    pub shops: &'a [(u32, u8, i8)],
    /// Done (`0x862840`'s state 1): the save's won list.
    pub done: &'a dyn Fn(u32) -> bool,
    /// Found (its progress record's `+4`): the save's found shops.
    pub found: &'a dyn Fn(u32) -> bool,
    /// The sponsors signed by stage (`+0xE8`).
    pub sponsors: &'a [u32],
    /// The career's stage (`0x862838`).
    pub stage: i32,
    /// By stage: the 35 regular, the four U.R.L. and the ten sponsor races'
    /// presence counts (`0x5004D0`, `+0x8C`, `0x500520`), the reputation
    /// (`+0xE0`) and the races counted (`+0xE4`).
    pub blocks: &'a [(i32, i32, i32, f32, i32)],
}

impl Snapshot {
    /// The snapshot out of its bytes (the packets' fixtures).
    pub fn parse(b: &[u8]) -> Snapshot {
        let mut s = Snapshot {
            bank: i32_at(b, 0x00),
            entered: i32_at(b, 0x04),
            wins: i32_at(b, 0x08),
            win_fraction: f32_at(b, 0x0C),
            circuit: i32_at(b, 0x10),
            sprint: i32_at(b, 0x14),
            drag: i32_at(b, 0x18),
            drift: i32_at(b, 0x1C),
            street_x: i32_at(b, 0x20),
            url: i32_at(b, 0x24),
            magazines: (i32_at(b, 0x28), i32_at(b, 0x2C)),
            sponsors: i32_at(b, 0x30),
            parts: f32_at(b, 0x54),
            completion: f32_at(b, 0x68),
            stage: i32_at(b, 0x6C),
            regular: (i32_at(b, 0x70), i32_at(b, 0x74)),
            url_races: (i32_at(b, 0x78), i32_at(b, 0x7C)),
            sponsor_races: (i32_at(b, 0x80), i32_at(b, 0x84)),
            dvds: (i32_at(b, 0x88), i32_at(b, 0x8C)),
            stage_dvds: (i32_at(b, 0x90), i32_at(b, 0x94)),
            stage_completion: f32_at(b, 0x98),
            ..Snapshot::default()
        };
        for stage in 0..8 {
            s.hidden_shops[stage] = (i16_at(b, 0x34 + 4 * stage), i16_at(b, 0x36 + 4 * stage));
            s.reputation[stage] = f32_at(b, 0x1DC + 4 * stage);
            s.average[stage] = f32_at(b, 0x1FC + 4 * stage);
        }
        for stage in 0..6 {
            let at = 0x9C + 0x28 * stage;
            let count = i32_at(b, at + 0x20).clamp(0, 4) as usize;
            s.dvd_stages[stage] = DvdStage {
                rows: (0..count)
                    .map(|i| {
                        (
                            f32_at(b, at + 8 * i),
                            b.get(at + 4 + 8 * i).is_some_and(|&v| v != 0),
                        )
                    })
                    .collect(),
                magazines: i32_at(b, at + 0x24),
            };
        }
        s
    }

    /// `0x528A60` from the port's career.
    pub fn of_career(c: &Career) -> Snapshot {
        let mut s = Snapshot {
            bank: c.bank,
            entered: c.entered,
            stage: c.stage,
            ..Snapshot::default()
        };
        let mut completed = 0usize;
        for &(hash, category, race_type) in c.events {
            if !(c.done)(hash) {
                continue;
            }
            completed += 1;
            if !(1..=3).contains(&category) {
                continue;
            }
            let count = if category == 2 {
                &mut s.url
            } else {
                match race_type {
                    0 => &mut s.circuit,
                    1 => &mut s.sprint,
                    2 => &mut s.street_x,
                    4 => &mut s.drag,
                    5 => &mut s.drift,
                    _ => continue,
                }
            };
            *count += 1;
        }
        s.wins = s.circuit + s.sprint + s.drag + s.drift + s.street_x + s.url;
        s.win_fraction = if s.entered != 0 {
            s.wins as f32 / s.entered as f32
        } else {
            0.0
        };
        s.completion = if c.events.is_empty() {
            0.0
        } else {
            completed as f32 / c.events.len() as f32
        };
        for &(hash, kind, stage, threshold) in c.photos {
            let done = (c.done)(hash);
            match kind {
                1 | 3 => {
                    s.magazines.1 += 1;
                    s.magazines.0 += i32::from(done);
                    if let Some(row) = s.dvd_stages.get_mut(usize::from(stage)) {
                        row.magazines += 1;
                    }
                }
                2 | 4 => {
                    s.dvds.1 += 1;
                    s.dvds.0 += i32::from(done);
                    if let Some(row) = s.dvd_stages.get_mut(usize::from(stage)) {
                        if row.rows.len() < 4 {
                            row.rows.push((threshold, done));
                        }
                    }
                    if i32::from(stage) == c.stage {
                        s.stage_dvds.1 += 1;
                        s.stage_dvds.0 += i32::from(done);
                    }
                }
                _ => {}
            }
        }
        for &(hash, discovery, stage) in c.shops {
            if discovery == 0 {
                continue;
            }
            if let Some(slot) = usize::try_from(stage).ok().filter(|&s| s < 8) {
                s.hidden_shops[slot].1 += 1;
                s.hidden_shops[slot].0 += i16::from((c.found)(hash));
            }
        }
        s.sponsors = c.sponsors.iter().take(8).filter(|&&h| h != 0).count() as i32;
        let stage = usize::try_from(c.stage).unwrap_or(0);
        if let Some(&(regular, url, sponsor, _, _)) = c.blocks.get(stage) {
            let quota = QUOTAS.get(stage).copied().unwrap_or([0; 3]);
            s.regular = (regular, quota[0]);
            s.url_races = (url, quota[1]);
            s.sponsor_races = (sponsor, quota[2]);
        }
        let done = s.regular.0 + s.url_races.0 + s.sponsor_races.0 + s.stage_dvds.0;
        let total = s.regular.1 + s.url_races.1 + s.sponsor_races.1 + s.stage_dvds.1;
        s.stage_completion = if total != 0 {
            (f64::from(done) / f64::from(total)) as f32
        } else {
            0.0
        };
        let mut counts = [0i32; 8];
        for (stage, &(_, _, _, total, races)) in c.blocks.iter().enumerate().take(8) {
            s.reputation[stage] = total;
            counts[stage] = races;
            s.average[stage] = if races > 0 { total / races as f32 } else { 0.0 };
        }
        // Stage 1 shows stages 0 and 1 together (`0x528F39..0x529184`).
        let sum = f64::from(s.reputation[0]) + f64::from(s.reputation[1]);
        let races = counts[0] + counts[1];
        s.reputation[1] = sum as f32;
        if races != 0 {
            s.average[1] = (sum / f64::from(races)) as f32;
        }
        s
    }
}

/// `0x528A60`'s races won: the events done of categories 1 to 3 that it
/// counts by kind, a U.R.L. event whatever its type (`+0x08`).
pub fn wins(events: &[(u32, u8, u8)], done: &dyn Fn(u32) -> bool) -> i32 {
    events
        .iter()
        .filter(|&&(hash, category, race_type)| {
            done(hash)
                && (1..=3).contains(&category)
                && (category == 2 || matches!(race_type, 0 | 1 | 2 | 4 | 5))
        })
        .count() as i32
}

/// One row of the Career page: a heading (its key) or a label and value.
#[derive(Clone, Debug, PartialEq)]
pub struct Row {
    /// The label's language key, 0 for a built label.
    pub key: u32,
    /// A built label (the stages').
    pub label: Option<String>,
    pub value: Option<Value>,
    pub heading: bool,
}

/// The headings' keys, in order.
pub mod heading {
    pub const OVERALL: u32 = 0x9226_0F04;
    pub const RACES_WON: u32 = 0xC375_5F6D;
    pub const REWARDS: u32 = 0x11F7_AC44;
    pub const TOTAL_REPUTATION: u32 = 0xA490_03BA;
    pub const AVERAGE_REPUTATION: u32 = 0xA63A_4AF1;
    pub const HIDDEN_SHOPS: u32 = 0x2E8D_7E4B;
    pub const UNLOCKS: u32 = 0xEA33_E5B6;
}

/// The values' keys, in the writer's order.
pub mod field {
    pub const COMPLETION: u32 = 0xABBA_6482;
    pub const BANK: u32 = 0x13B4_9408;
    pub const SPENT: u32 = 0x3B10_CB47;
    pub const ENTERED: u32 = 0xC967_AEE0;
    pub const WINS: u32 = 0x241B_E921;
    pub const WIN_PERCENT: u32 = 0x0D81_7A4A;
    /// Circuit, Sprint, Drift, Drag, Street X, URL.
    pub const KINDS: [u32; 6] = [
        0x151C_443F,
        0x22A1_44EC,
        0x8EAB_27C5,
        0x8090_B36A,
        0xEF31_7ADA,
        0xE6E0_BC3F,
    ];
    pub const MAGAZINES: u32 = 0xC35D_D09E;
    pub const DVDS: u32 = 0x6781_44AE;
    pub const SPONSORS: u32 = 0x5F77_BB60;
    pub const PARTS: u32 = 0xE0AF_0D6A;
    /// "Stage %d:" (`English.bin`'s row at `23188`).
    pub const STAGE: u32 = 0x8B84_E940;
    /// `CSTATISTICS_REGION_NAME_1`, "City Core:", and the four after it.
    pub const REGION_BASE: u32 = 0x0097_E000;
}

/// The stages' indent (`0x797668`).
pub const INDENT: &str = "    ";

/// `0x4E13C0`: every row in its order. `completed` is `0x500C00` by stage
/// (bit n stage n complete), `discovered` the regions' blocks with a config
/// (`0x86221C + 0x104 (stage - 1)`, bit n region n,
/// `career_progress::configured`), `spent` the selected
/// career car's `+0x7F0` (`0x86347D` and `0x513C30` gate it; 0 otherwise);
/// `word(key)` the language's text.
pub fn career_rows(
    s: &Snapshot,
    completed: u32,
    discovered: u32,
    spent: i32,
    word: &dyn Fn(u32) -> String,
) -> Vec<Row> {
    let reached = |n: usize| completed & (1 << n) != 0;
    let mut rows = Vec::new();
    let head = |key: u32| Row {
        key,
        label: None,
        value: None,
        heading: true,
    };
    let row = |key: u32, value: Value| Row {
        key,
        label: None,
        value: Some(value),
        heading: false,
    };
    rows.push(head(heading::OVERALL));
    rows.push(row(field::COMPLETION, Value::Fraction(s.completion)));
    rows.push(row(field::BANK, Value::Integer(s.bank)));
    rows.push(row(field::SPENT, Value::Integer(spent)));
    rows.push(row(field::ENTERED, Value::Integer(s.entered)));
    rows.push(row(field::WINS, Value::Integer(s.wins)));
    rows.push(row(
        field::WIN_PERCENT,
        Value::Float(s.win_fraction * 100.0),
    ));
    rows.push(head(heading::RACES_WON));
    let kinds = [s.circuit, s.sprint, s.drift, s.drag, s.street_x, s.url];
    for (key, wins) in field::KINDS.iter().zip(kinds) {
        rows.push(row(*key, Value::Integer(wins)));
    }
    rows.push(head(heading::REWARDS));
    rows.push(row(
        field::MAGAZINES,
        Value::Ratio(s.magazines.0, s.magazines.1),
    ));
    rows.push(row(field::DVDS, Value::Ratio(s.dvds.0, s.dvds.1)));
    rows.push(row(field::SPONSORS, Value::Integer(s.sponsors)));
    // Stage 1 always, each later one while the stage before is complete.
    let stages: Vec<usize> = (1..=5).take_while(|&n| n == 1 || reached(n - 1)).collect();
    let stage_row = |stage: usize, value: f32| Row {
        key: field::STAGE,
        label: Some(format!(
            "{INDENT}{} ",
            word(field::STAGE).replacen("%d", &stage.to_string(), 1)
        )),
        value: Some(Value::Float(value)),
        heading: false,
    };
    rows.push(head(heading::TOTAL_REPUTATION));
    for &n in &stages {
        rows.push(stage_row(n, s.reputation[n]));
    }
    rows.push(head(heading::AVERAGE_REPUTATION));
    for &n in &stages {
        rows.push(stage_row(n, s.average[n]));
    }
    if reached(0) {
        rows.push(head(heading::HIDDEN_SHOPS));
        for region in 1..=5usize {
            if discovered & (1 << region) == 0 {
                break;
            }
            let (found, total) = s.hidden_shops[region];
            rows.push(row(
                field::REGION_BASE + region as u32 - 1,
                Value::Ratio(i32::from(found), i32::from(total)),
            ));
            if !reached(region) {
                break;
            }
        }
    }
    rows.push(head(heading::UNLOCKS));
    rows.push(row(field::PARTS, Value::Fraction(s.parts)));
    rows
}

/// A row's label text.
pub fn row_label(row: &Row, word: &dyn Fn(u32) -> String) -> String {
    row.label.clone().unwrap_or_else(|| word(row.key))
}

/// The Career page's visible slots' objects.
pub mod slot {
    pub const LABEL: u32 = 0x566B_F789;
    pub const VALUE: u32 = 0xA148_528A;
    pub const BACKING: u32 = 0x2888_7216;
}

/// The Career page's scroll arrows (`+0x104` up, `+0x100` down, found at
/// `0x4E1A30`'s neighbour by `0x537A60`), their `Init` chained to `HIDE`.
pub const ARROW_UP: u32 = 0x640F_0F22;
pub const ARROW_DOWN: u32 = 0x640F_0F23;
/// The arrows' script while shown (alpha 150, `0x496F50`).
pub const STATIC: u32 = 0x7AB7_0D67;
/// The Master's page arrows, the previous page and the next.
pub const PAGE_ARROWS: [&str; 2] = ["SCROLLBAR_ARROW_1", "SCROLLBAR_ARROW_2"];

/// The rows' colours (`0x4B1780`'s flag 2): a heading's text and backing
/// alpha, a value's.
pub const HEADING_ARGB: u32 = 0xFFCA_F48A;
pub const HEADING_ALPHA: u8 = 0xDC;
pub const VALUE_ARGB: u32 = 0xFFFF_FFFF;
pub const VALUE_ALPHA: u8 = 0x7D;

/// What a page writes to its package's objects.
#[derive(Clone, Debug, PartialEq)]
pub enum Write {
    Text(u32, String),
    /// A language key's text.
    Language(u32, u32),
    Visible(u32, bool),
    Texture(u32, u32),
    /// The page's completion meter.
    Meter(f32),
}

/// The Region page's objects (`0x497040`).
pub mod region {
    pub const LABEL_1: u32 = 0x4D2F_5C61;
    pub const LABEL_2: u32 = 0x4D2F_5C62;
    pub const GO_TO_CAR_LOT: u32 = 0x2EEE_AA14;
    pub const GO_TO_GARAGE: u32 = 0xFD12_3B59;
    pub const COMPLETION: u32 = 0x317A_D6F2;
    pub const REGULAR: u32 = 0x317A_D6F3;
    pub const URL: u32 = 0x317A_D6F4;
    pub const SPONSOR: u32 = 0x317A_D6F5;
    pub const DVDS: u32 = 0x317A_D6F6;
    /// Stage 0 hides the first two values and the five meter groups.
    pub const STAGE0_HIDDEN: [u32; 7] = [
        0x317A_D6F2,
        0x317A_D6F3,
        0x7342_982D,
        0xD734_D0B8,
        0xBDCD_0D7C,
        0xD734_C2CF,
        0x8DAF_A5E4,
    ];
    /// Before stage 1 is complete: the last three labels, their partners and
    /// values.
    pub const LATE_HIDDEN: [u32; 9] = [
        0x949F_4949,
        0x4D2F_5C63,
        0x949F_494A,
        0x4D2F_5C64,
        0x949F_494B,
        0x4D2F_5C65,
        0x317A_D6F4,
        0x317A_D6F5,
        0x317A_D6F6,
    ];
}

/// `0x497040`: the stage page. Stage 0 relabels its first two rows Go to
/// Car Lot and Go To Garage and hides its values and meters; a later stage
/// shows the stage's completion (two decimals) and the regular races; the
/// U.R.L., sponsor and DVD pairs once stage 1 is complete (`0x500C00(1)`),
/// hidden before.
pub fn region_writes(s: &Snapshot, stage: u32, completed: u32) -> Vec<Write> {
    let mut out = Vec::new();
    let ratio = |(a, b): (i32, i32)| format!("{a}/{b}");
    if stage == 0 {
        out.push(Write::Language(region::LABEL_1, region::GO_TO_CAR_LOT));
        out.push(Write::Language(region::LABEL_2, region::GO_TO_GARAGE));
        out.extend(
            region::STAGE0_HIDDEN
                .iter()
                .map(|&o| Write::Visible(o, false)),
        );
    } else {
        out.push(Write::Meter(s.stage_completion));
        out.push(Write::Text(
            region::COMPLETION,
            format!("{:.2} %", f64::from(s.stage_completion) * 100.0),
        ));
        out.push(Write::Text(region::REGULAR, ratio(s.regular)));
    }
    if completed & 2 != 0 {
        if stage != 0 {
            out.push(Write::Text(region::URL, ratio(s.url_races)));
            out.push(Write::Text(region::SPONSOR, ratio(s.sponsor_races)));
            out.push(Write::Text(region::DVDS, ratio(s.stage_dvds)));
        }
    } else {
        out.extend(
            region::LATE_HIDDEN
                .iter()
                .map(|&o| Write::Visible(o, false)),
        );
    }
    out
}

/// The DVD page's objects (`0x497330`), four templates.
pub mod dvd {
    pub const ROW: u32 = 0x02A9_AFED;
    pub const TITLE: u32 = 0x2734_FB0E;
    pub const GOAL: u32 = 0xB627_67F2;
    pub const ICON: u32 = 0x449A_7D70;
    /// Shown when the stage has no DVD.
    pub const NONE: u32 = 0x42E7_3D71;
    /// "DVD Cover #%d  %$.1f Star Car" and "Achieve %$.1f star rating".
    pub const TITLE_TEXT: u32 = 0x35CC_C129;
    pub const GOAL_TEXT: u32 = 0x0303_53CD;
    /// `MINIMAP_ICON_TICK` and `MINIMAP_ICON_CROSS`, `InGameCommon.bun`'s.
    pub const TICK: u32 = 0x62BC_0DFC;
    pub const CROSS: u32 = 0xB90F_50BB;
}

/// `0x497330`: the stage's DVD rows in their order, every threshold, the
/// tick or the cross; the "none" group when it has none; the unused
/// templates hidden.
pub fn dvd_writes(s: &Snapshot, stage: u32, word: &dyn Fn(u32) -> String) -> Vec<Write> {
    let rows = s
        .dvd_stages
        .get(stage as usize)
        .map_or(&[][..], |d| d.rows.as_slice());
    let mut out = Vec::new();
    for (i, &(threshold, done)) in rows.iter().enumerate().take(4) {
        let i32_i = i as u32;
        out.push(Write::Visible(dvd::ROW + i32_i, true));
        out.push(Write::Text(
            dvd::TITLE + i32_i,
            word(dvd::TITLE_TEXT)
                .replacen("%d", &(i + 1).to_string(), 1)
                .replacen("%$.1f", &format!("{threshold:.1}"), 1),
        ));
        out.push(Write::Text(
            dvd::GOAL + i32_i,
            word(dvd::GOAL_TEXT).replacen("%$.1f", &format!("{threshold:.1}"), 1),
        ));
        out.push(Write::Texture(
            dvd::ICON + i32_i,
            if done { dvd::TICK } else { dvd::CROSS },
        ));
    }
    out.push(Write::Visible(dvd::NONE, rows.is_empty()));
    for i in rows.len().min(4)..4 {
        out.push(Write::Visible(dvd::ROW + i as u32, false));
    }
    out
}

/// The Master's tab title (`"Career Status"` in the package).
pub const MASTER_TITLE: u32 = 0x3223_A234;

/// The Career page's thirty star objects, hidden as the stars widget's
/// set-up leaves them (`0x53DAA0`: the ten full stars from `0x6EC2F0DE`,
/// then `REP_Half_Star_1..20`, each through `0x50CA00`); the stars a car's
/// rating shows are `rating_meter::star_changes`'s (`0x53D870`, called at
/// `0x4E153F`). The bar's base `vr_base` is left as authored: the set-up
/// does not touch it and the update shows it (`0x523650`'s `0x512240(1)`).
pub fn star_pieces() -> Vec<u32> {
    use crate::rating_meter::{star_object, Member};
    (1..=10u8)
        .flat_map(|star| {
            [Member::Full, Member::FirstHalf, Member::SecondHalf]
                .map(|member| star_object(star, member))
        })
        .collect()
}

/// The pages' sliders (`0x540C10`, FEng's slider widget): the Career page's
/// seven, one a slot, named from 1 (`0x4EE8B0`: `Slider_base_%d` and the
/// rest), and the Region page's one (`0x497040`). Both run from 0 to 1 with
/// 46 each end of the track (`0x42380000`) and lie flat (`0x540D20`).
pub mod slider {
    use crate::feng::feng_hash;

    pub const PADDING: f32 = 46.0;
    pub const LOW: f32 = 0.0;
    pub const HIGH: f32 = 1.0;

    /// A slider's objects: the base (`+0x0C`), the knob FEng calls the
    /// slider (`+0x10`), the fill it calls the handle (`+0x18`) and the two
    /// caps (`+0x1C`, `+0x20`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub struct Names {
        pub base: u32,
        pub knob: u32,
        pub fill: u32,
        pub begin: u32,
        pub end: u32,
    }

    impl Names {
        pub fn all(self) -> [u32; 5] {
            [self.base, self.knob, self.fill, self.begin, self.end]
        }
    }

    /// The Career page's slot `slot`, 0 to 6.
    pub fn career(slot: usize) -> Names {
        let n = slot + 1;
        Names {
            base: feng_hash(&format!("Slider_base_{n}")),
            knob: feng_hash(&format!("Slider_slider_{n}")),
            fill: feng_hash(&format!("Slider_handle_{n}")),
            begin: feng_hash(&format!("Slider_Beg_{n}")),
            end: feng_hash(&format!("Slider_End_{n}")),
        }
    }

    /// The Region page's.
    pub fn region() -> Names {
        Names {
            base: feng_hash("Slider_base"),
            knob: feng_hash("Slider_slider"),
            fill: feng_hash("Slider_handle"),
            begin: feng_hash("Slider_beg"),
            end: feng_hash("Slider_end"),
        }
    }
}

/// `0x540D20` on one of a page's sliders: the value held to 0..1
/// (`0x4FF550`), the knob and the fill placed from the base's left and top
/// edges (`0x51D070`) by `rating_meter::horizontal` with the knob's size, the
/// fill as wide as the value's share of the track and as high as authored;
/// the base, the knob and the fill shown (`0x512240(1)`), the caps left as
/// they were. `None` where the page lacks a piece.
pub fn slider_changes(
    page: &crate::feng::Package,
    names: slider::Names,
    value: f32,
) -> Option<crate::feng::Changes> {
    use crate::feng::{float, Change};
    let words = |hash: u32| {
        page.objects
            .iter()
            .find(|object| object.hash == hash)
            .map(|object| object.init_state())
    };
    let (base, knob, fill) = (words(names.base)?, words(names.knob)?, words(names.fill)?);
    let ratio = value.min(slider::HIGH).max(slider::LOW);
    let ratio = (ratio - slider::LOW) / (slider::HIGH - slider::LOW);
    let (width, height) = (float(&base, 14), float(&base, 15));
    let left = (f64::from(float(&base, 7)) - f64::from(width) * 0.5) as f32;
    let top = (f64::from(float(&base, 8)) - f64::from(height) * 0.5) as f32;
    let (knob_width, knob_height) = (float(&knob, 14), float(&knob, 15));
    let fill_height = float(&fill, 15);
    let bar = crate::rating_meter::horizontal(
        ratio,
        width,
        height,
        left,
        top,
        knob_width,
        knob_height,
        slider::PADDING,
    );
    let centre = |edge: [f32; 2], w: f32, h: f32| {
        [
            (f64::from(edge[0]) + f64::from(w) * 0.5) as f32,
            (f64::from(edge[1]) + f64::from(h) * 0.5) as f32,
        ]
    };
    let mut out = crate::feng::Changes::default();
    out.by_hash.insert(
        names.base,
        Change {
            hidden: Some(false),
            ..Change::default()
        },
    );
    out.by_hash.insert(
        names.knob,
        Change {
            hidden: Some(false),
            position: Some(centre(bar.tab, knob_width, knob_height)),
            ..Change::default()
        },
    );
    out.by_hash.insert(
        names.fill,
        Change {
            hidden: Some(false),
            position: Some(centre(bar.fill, bar.fill_size, fill_height)),
            size: Some([bar.fill_size, fill_height]),
            ..Change::default()
        },
    );
    Some(out)
}

/// The Career page's meters (`0x4B1780`): a slot whose row is a fraction
/// shows its slider at the value; the rest stay as [`career_changes`] left
/// them, hidden.
pub fn career_meters(
    page: &crate::feng::Package,
    rows: &[Row],
    first: usize,
) -> crate::feng::Changes {
    let mut out = crate::feng::Changes::default();
    for slot in 0..VISIBLE {
        let Some(value) = rows.get(first + slot).and_then(|row| row.value?.meter()) else {
            continue;
        };
        if let Some(changes) = slider_changes(page, slider::career(slot), value) {
            out.by_hash.extend(changes.by_hash);
        }
    }
    out
}

/// A page's [`Write::Meter`] on the Region page's slider (`0x497040`).
pub fn writes_meter(page: &crate::feng::Package, writes: &[Write]) -> crate::feng::Changes {
    writes
        .iter()
        .find_map(|write| match write {
            Write::Meter(value) => slider_changes(page, slider::region(), *value),
            _ => None,
        })
        .unwrap_or_default()
}

fn rgba(argb: u32) -> [u8; 4] {
    [
        (argb >> 16) as u8,
        (argb >> 8) as u8,
        argb as u8,
        (argb >> 24) as u8,
    ]
}

/// The Master's changes (`0x4E1A30`, `0x4B1DF0`): the page's title, the
/// arrows hidden at the first and the last page.
pub fn master_changes(title: &str, page: usize, count: usize) -> crate::feng::Changes {
    let mut changes = crate::feng::Changes::default();
    changes.by_hash.entry(MASTER_TITLE).or_default().text = Some(title.to_string());
    changes.object("SCROLLBAR_ARROW_1").hidden = Some(page == 0);
    changes.object("SCROLLBAR_ARROW_2").hidden = Some(page + 1 >= count);
    changes
}

/// The Career page's changes (`0x4B1990`, `0x4B1780`): seven slots from
/// `first`, each its label and value, a heading's colours or a value's,
/// the slots past the rows hidden; every slot's slider hidden, as
/// `0x4EE8B0` leaves them (`0x512240(0)`), the fractions' shown by
/// [`career_meters`].
pub fn career_changes(
    rows: &[Row],
    first: usize,
    word: &dyn Fn(u32) -> String,
) -> crate::feng::Changes {
    let mut changes = crate::feng::Changes::default();
    for i in 0..VISIBLE {
        let label = slot::LABEL + i as u32;
        let value = slot::VALUE + i as u32;
        let backing = slot::BACKING + i as u32;
        match rows.get(first + i) {
            Some(row) => {
                let (argb, alpha) = if row.heading {
                    (HEADING_ARGB, HEADING_ALPHA)
                } else {
                    (VALUE_ARGB, VALUE_ALPHA)
                };
                let text = changes.by_hash.entry(label).or_default();
                text.text = Some(row_label(row, word));
                text.hidden = Some(false);
                if row.heading {
                    text.colour = Some(rgba(argb));
                }
                let shown = changes.by_hash.entry(value).or_default();
                shown.text = Some(row.value.map_or_else(String::new, Value::text));
                shown.colour = Some(rgba(argb));
                shown.hidden = Some(false);
                let back = changes.by_hash.entry(backing).or_default();
                back.alpha = Some(alpha);
                back.hidden = Some(false);
            }
            None => {
                for object in [label, value, backing] {
                    changes.by_hash.entry(object).or_default().hidden = Some(true);
                }
            }
        }
    }
    for piece in star_pieces() {
        changes.by_hash.entry(piece).or_default().hidden = Some(true);
    }
    for slot in 0..VISIBLE {
        for piece in slider::career(slot).all() {
            changes.by_hash.entry(piece).or_default().hidden = Some(true);
        }
    }
    // `0x496F50`: each arrow `Static` and shown, hidden at its own end.
    let most = rows.len().saturating_sub(VISIBLE);
    for (arrow, end) in [(ARROW_DOWN, first >= most), (ARROW_UP, first == 0)] {
        let change = changes.by_hash.entry(arrow).or_default();
        change.hidden = Some(end);
        if !end {
            change.script = Some((STATIC, 0.0));
        }
    }
    changes
}

/// The status screen for the front touch (`fe_touch`), as the PC's mouse:
/// a press on the Master's arrow its page (`0x4B1F20`'s `0x9803F6E2`, the
/// previous page and the next), on the Career page's its scroll
/// (`0x4B1B60`: `+0x104` up, `+0x100` down). A hidden arrow draws nothing
/// and takes no tap.
pub fn lay_out_touch(master: &crate::feng::Package, page: Option<&crate::feng::Package>) {
    use crate::feng::touch_layout::{self, Rows};
    use crate::pad_bindings::MenuAction;
    let keys: Vec<(u32, u32)> = PAGE_ARROWS
        .iter()
        .zip([MenuAction::Left, MenuAction::Right])
        .map(|(name, action)| (crate::feng::feng_hash(name), action.button()))
        .collect();
    touch_layout::set(
        master,
        Rows::Keys {
            keys: crate::fe_touch::hash_keys(master, &keys),
        },
    );
    if let Some(page) = page.filter(|page| page.name.eq_ignore_ascii_case(CAREER)) {
        let keys = [
            (ARROW_UP, MenuAction::Up.button()),
            (ARROW_DOWN, MenuAction::Down.button()),
        ];
        touch_layout::set(
            page,
            Rows::Keys {
                keys: crate::fe_touch::hash_keys(page, &keys),
            },
        );
    }
}

/// A page's writes as changes; the meter is [`writes_meter`]'s, which
/// needs the package.
pub fn writes_changes(writes: &[Write], word: &dyn Fn(u32) -> String) -> crate::feng::Changes {
    let mut changes = crate::feng::Changes::default();
    for write in writes {
        match write {
            Write::Text(object, text) => {
                changes.by_hash.entry(*object).or_default().text = Some(text.clone())
            }
            Write::Language(object, key) => {
                changes.by_hash.entry(*object).or_default().text = Some(word(*key))
            }
            Write::Visible(object, shown) => {
                changes.by_hash.entry(*object).or_default().hidden = Some(!shown)
            }
            Write::Texture(object, texture) => {
                changes.by_hash.entry(*object).or_default().texture = Some(*texture)
            }
            Write::Meter(_) => {}
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn english(key: u32) -> String {
        match key {
            field::STAGE => "Stage %d:",
            dvd::TITLE_TEXT => "DVD Cover #%d  %$.1f Star Car",
            dvd::GOAL_TEXT => "Achieve %$.1f star rating",
            _ => "",
        }
        .to_string()
    }

    #[test]
    fn stage_one_reads_stages_zero_and_one_together() {
        let s = Snapshot::of_career(&Career {
            bank: 0,
            entered: 0,
            events: &[],
            photos: &[],
            shops: &[],
            done: &|_| false,
            found: &|_| false,
            sponsors: &[0x11, 0, 0x22],
            stage: 2,
            blocks: &[(0, 0, 0, 10.0, 2), (3, 0, 0, 20.0, 3), (4, 1, 2, 9.0, 3)],
        });
        assert_eq!(s.reputation[1], 30.0);
        assert_eq!(s.average[1], 6.0);
        assert_eq!(s.average[2], 3.0);
        assert_eq!(s.sponsors, 2);
        assert_eq!(s.regular, (4, 10));
        assert_eq!(s.url_races, (1, 3));
        assert_eq!(s.sponsor_races, (2, 3));
        assert_eq!(s.stage_completion, 7.0 / 16.0);
    }

    /// Races Entered is the count kept (`+0x872C`) and the Win Percent the
    /// races won over it (`0x528A60`'s `+0x0C`), printed `%.1f` of its
    /// hundredfold; the Career page shows both with Total Spent On Car.
    #[test]
    fn races_entered_and_the_win_percent() {
        // Two circuits and a sprint won, a drift not; a category 4 event
        // and a type 3 one are no race won.
        let events = [
            (1, 1, 0),
            (2, 1, 0),
            (3, 3, 1),
            (4, 1, 5),
            (5, 4, 0),
            (6, 1, 3),
            (7, 2, 3),
        ];
        let done = |hash: u32| hash != 4;
        assert_eq!(wins(&events, &done), 4);
        let s = Snapshot::of_career(&Career {
            bank: 0,
            entered: 7,
            events: &events,
            photos: &[],
            shops: &[],
            done: &done,
            found: &|_| false,
            sponsors: &[],
            stage: 2,
            blocks: &[],
        });
        assert_eq!((s.entered, s.wins, s.url), (7, 4, 1));
        assert_eq!(s.win_fraction, 4.0 / 7.0);
        let rows = career_rows(&s, 0, 0, 99_075, &|_| String::new());
        let value = |key: u32| {
            rows.iter()
                .find(|row| row.key == key)
                .and_then(|row| row.value)
                .map(|value| value.text())
        };
        assert_eq!(value(field::ENTERED).as_deref(), Some("7"));
        assert_eq!(value(field::WINS).as_deref(), Some("4"));
        assert_eq!(value(field::WIN_PERCENT).as_deref(), Some("57.1"));
        assert_eq!(value(field::SPENT).as_deref(), Some("99075"));
    }

    #[test]
    fn the_values_print_as_the_original() {
        assert_eq!(Value::Fraction(0.999).text(), "99 %");
        assert_eq!(Value::Fraction(-0.25).text(), "-25 %");
        assert_eq!(Value::Float(1.25).text(), "1.2");
        assert_eq!(Value::Ratio(-12, 20).text(), "-12/20");
        assert_eq!(Value::Integer(-12).text(), "-12");
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// the Master, the Career page with its rows, the Region and DVD pages
    /// draw differently only where the rest moves or hides as the PC's and
    /// the code does not show.
    /// The sliders as the executable builds them: the Career page's seven
    /// named from 1 and hidden at once (`0x4EE8B0`), the Region page's
    /// (`0x497040`), both 0 to 1 with 46 each end; the knob and the fill
    /// placed on the package's own base.
    /// The stars' set-up and update in the executable: the full stars from
    /// `0x6EC2F0DE` and the halves hidden, the Career page's update with 1,
    /// which shows the bar and its base.
    #[test]
    fn the_stars_are_hidden_and_the_bar_kept() {
        let pieces = star_pieces();
        assert_eq!(pieces.len(), 30);
        assert!(pieces.contains(&0x6EC2_F0DE) && pieces.contains(&0x6EC2_F0E7));
        assert!(pieces.contains(&crate::feng::feng_hash("REP_Half_Star_20")));
        assert!(!pieces.contains(&crate::feng::feng_hash("vr_base")));
        let word = |_: u32| String::new();
        let changes = career_changes(&[], 0, &word);
        assert!(!changes
            .by_hash
            .contains_key(&crate::feng::feng_hash("vr_base")));
    }

    #[test]
    fn the_pages_draw_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let word = |key: u32| strings.get(key).unwrap_or("").to_string();
        let s = Snapshot::of_career(&Career {
            bank: 12_000,
            entered: 0,
            events: &[],
            photos: &[],
            shops: &[],
            done: &|_| false,
            found: &|_| false,
            sponsors: &[0x11, 0, 0x22],
            stage: 2,
            blocks: &[(0, 0, 0, 10.0, 2), (3, 0, 0, 20.0, 3), (4, 1, 2, 9.0, 3)],
        });
        let mut failures = Vec::new();
        let mut check = |name: &str, changes: crate::feng::Changes| {
            let package = package("GLOBAL/GLOBALB.BUN", name).expect(name);
            failures.extend(unexplained(&package, &changes, &fonts, &strings, &[]));
        };
        for page in [0, 1, 2] {
            check(MASTER, master_changes("Career", page, 3));
        }
        let rows = career_rows(&s, 0b11, 0b1, 0, &word);
        for first in [0, 3] {
            let career = package("GLOBAL/GLOBALB.BUN", CAREER).expect(CAREER);
            let mut changes = career_changes(&rows, first, &word);
            changes
                .by_hash
                .extend(career_meters(&career, &rows, first).by_hash);
            check(CAREER, changes);
        }
        let writes = region_writes(&s, 2, 0b11);
        let region = package("GLOBAL/GLOBALB.BUN", REGION).expect(REGION);
        let mut changes = writes_changes(&writes, &word);
        changes
            .by_hash
            .extend(writes_meter(&region, &writes).by_hash);
        check(REGION, changes);
        check(DVD, writes_changes(&dvd_writes(&s, 2, &word), &word));
        assert!(failures.is_empty(), "{failures:#?}");
    }
}
