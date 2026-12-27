//! The post-race pages (item 160, N4c; R3 in
//! `tools/research-races/RACES.md`): `UI_PostRaceResults.fng`, then
//! `UI_PostRaceReward.fng` for a career race that pays, then
//! `UI_PostRace.fng`'s menu, the queue `0x4F3EA0` builds, all three in
//! `GLOBAL/InGameRace.bun`.
//!
//! **Results** (`0x4EA490`, `0x4C0300`, `0x4C03A0`, `0x4D7400`): up to six
//! rows of `RANKING_DATA_n` (the rank), `PLAYER_DATA_n` (the name),
//! `Car_Data_n` (`CAR_NAME_%s`) and `Time_Data_n` (the finish time, `0x577240`
//! flags 0), the local racer's row highlighted. The `RESTART` text reads
//! "Race Stats" (`UI_SWITCH_TO_STATS`), its `GROUP_BUTTON1` shown, and the
//! online countdown is hidden (`0x4E9640`). ACCEPT advances (`0x4E9A20`).
//! A drag test run's results are N78's TEST RUN table
//! (`test_panel::drag_finish`) and its queue ends there: ACCEPT restarts
//! the run ([`Pages::test_run`]).
//!
//! **A tournament's round** (U.R.L., an event of more than one round:
//! `0x4F3EA0` with `0x863470` set and `0x85EF4C` over 1, `0x4C0050`,
//! `0x4C00C0`): the results give way to `UI_PostRace_TournResults.fng`,
//! the round's results with each racer's points for its place (`0x4EA490`,
//! the roster `0x4C0110` by rank, `0x4A4710`; `PLAYER_POINT_DATA_n` its
//! `+0x10`, `0x513E70`: 8, 6, 4, 3, 2, 1, 0), then
//! `UI_PostRace_TournStandings.fng`, the standings over the rounds run
//! (`0x4EA570`: `0x4C07A0` the roster by its points, most first, a tie in
//! roster order, `0x4A4730` through `0x43E650`; `0x4D77A0` the place in the
//! list, the name, the car and the points, `0x513EB0`), its `NEXT` "Next
//! Race" while a round follows (`0x503080`). ACCEPT goes on and BACK back
//! on both (`0x4F4370`, `0x4EA6A0`: `0x4BFF80`, `0x4C0020`); neither takes
//! Race Stats.
//!
//! **Reward** (`0x4A4240`): `PLAYER_NAME`, and the two numbers under
//! "Reputation Points Won:" and "Bank Won:". ACCEPT advances, BACK returns
//! (`0x4D7350`).
//!
//! **The menu** (`0x4BEE10`, N37): a row of icons in the pause screens'
//! scroller (`FENG.md` 3.1, `0x543A90`), `UI_PostRace.fng`'s `option_N`
//! slots retextured from `GLOBAL/InGameCommon.bun`'s seven `INGAME_ICON_*`,
//! the admitted rows in the builder's order ([`rows`]): Next Race, Return to
//! Explore Mode and Return to World Map (a career session's), then Restart,
//! Race Stats, Replay (only with a recorder) and Quit to Main Menu.

use crate::feng::{feng_hash, scroller, Changes, IconRow, Package};
use crate::language::Strings;

/// The pages in their order.
pub const RESULTS: &str = "UI_PostRaceResults.fng";
pub const REWARD: &str = "UI_PostRaceReward.fng";
pub const MENU: &str = "UI_PostRace.fng";
/// The menu's questions (`0x558790`, InGameCommon.bun), drawn over it.
pub const DIALOG: &str = "UI_InGameDialog.fng";
/// Their bundle.
pub const BUNDLE: &str = "GLOBAL/InGameRace.bun";
/// A tournament's two pages in the results' place (`0x7F4574`, `0x7F4578`).
pub const TOURN_RESULTS: &str = "UI_PostRace_TournResults.fng";
pub const TOURN_STANDINGS: &str = "UI_PostRace_TournStandings.fng";
/// "Next Race" (`0x23F359B8`), the standings' `NEXT` while a round follows.
pub const NEXT_RACE_KEY: u32 = 0x23F3_59B8;

/// The results' visible rows (`0x4A4770`'s maximum).
pub const ROWS: usize = 6;

/// "Race Stats" (`UI_SWITCH_TO_STATS`), the `RESTART` text's label.
pub const RACE_STATS_KEY: u32 = 0xF82D_F37E;
/// The reward's two numbers: "Reputation Points Won:" at y 35 and "Bank
/// Won:" at y 154, beside their captions (research note N4c's answer,
/// `n4c_reward_labels_spec.json`; R3 had them the other way round).
pub const REPUTATION_WON: u32 = 0x18D9_7A23;
pub const BANK_WON: u32 = 0x18D9_7A24;

/// One racer's row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub rank: u32,
    pub name: String,
    /// The car's `CAR_NAME_` key's text, a label (`0x4D746E`): nothing
    /// where a file lacks it.
    pub car: String,
    /// The finish time, race ticks, as the record keeps it (`R+0xC`); 0
    /// for none yet, and a Lap KO's knocked out (`0x516104`).
    pub ticks: i64,
    /// A drift's points, printed in the time's place (`0x4BF290`: `"%$d"`
    /// of the score of the participant's laps, `+0x198 + 4 laps`).
    pub points: Option<f64>,
    pub local: bool,
    /// The racer, 0 the player (the roster's order, `0x500D90`).
    pub racer: usize,
}

/// A drift's order (item 182; R5's list, `0x56DDD0` sorted by `0x43E650`
/// and `0x56DD90`'s place in it): the racers by their points, highest
/// first, ties as the original's merge leaves them; racer 0 the player.
pub fn drift_order(points: &[f64]) -> Vec<usize> {
    let mut entries: Vec<crate::race_board::Entry> = points
        .iter()
        .enumerate()
        .map(|(racer, &score)| crate::race_board::Entry {
            name: racer.to_string(),
            gap: 0,
            result: None,
            score: score as f32,
            live: true,
        })
        .collect();
    crate::race_board::sort_scores(&mut entries);
    entries
        .iter()
        .filter_map(|entry| entry.name.parse().ok())
        .collect()
}

/// The player's place in a drift, by points (R5; run 0160:
/// the winner is still by points): `0x56DD90(0)`, its position in the one
/// sorted list ([`drift_order`]), a tie where the merge leaves it, as the
/// results show it. Until the push's group 2 (`race_hurry::drift_place`)
/// the place counted only the racers with more points, a tie the
/// player's.
pub fn drift_place(points: &[f64]) -> u32 {
    drift_order(points)
        .iter()
        .position(|&racer| racer == 0)
        .map_or(points.len().max(1) as u32, |at| at as u32 + 1)
}

/// `HEADER_TEXT_3`, the results' time column's header; its two labels,
/// "Finish Time", the package's own, and "Time Behind" (`0x4BF0A0`,
/// [`TimeColumn`]); and a drift's "Score" in it (`0x4A3FF2`, offline and
/// online alike).
const TIME_HEADER: &str = "HEADER_TEXT_3";
pub const TIME_BEHIND_KEY: u32 = 0xE2F9_334D;
pub const SCORE_KEY: u32 = 0xC03F_9F19;

/// The results page's changes: each row written, the local row
/// highlighted, the rows past the roster hidden, a drift's column headed
/// "Score", the online parts left at their hidden rest and the Race Stats
/// prompt shown.
pub fn results_changes(rows: &[Row], strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    let ranked: Vec<(u32, &Row)> = rows.iter().map(|row| (row.rank, row)).collect();
    write_rows(&mut changes, &ranked, &[Column::Time]);
    if rows.iter().any(|row| row.points.is_some()) {
        changes.object(TIME_HEADER).text = Some(strings.resolve(SCORE_KEY).to_string());
    }
    // The online countdown and line rest hidden (their `INIT` chains to
    // `HIDE`); only an online race shows them.
    if let Some(label) = strings.get(RACE_STATS_KEY) {
        changes.object("RESTART").text = Some(label.to_string());
    }
    // `0x4E9640`'s offline branch runs `SHOW` (`0x78F614`) on
    // `GROUP_BUTTON1` (`0xAD685CB8`), the Race Stats prompt holding
    // `RESTART`, whose `INIT` chains to `HIDE`; only an online session's
    // `0x4E97E0` (message `0xC98356BA`) hides it again. On the PC the
    // group's flag `0x40` then hides it (`0x51C860`) for the help bar's
    // own prompt; until the help bar is drawn the prompt stays here (ours,
    // as the bank line's `FADE_IN`).
    changes.object("GROUP_BUTTON1").script = Some((feng_hash("SHOW"), 0.0));
    changes
}

/// The results' time column turning between the finish times and the times
/// behind the first (`0x4E9B5F..0x4E9BE2`): offline, but in a drift and the
/// tuning's test runs. A page opened starts at the finish times
/// (`0x4F3BE0`), 4.5 s, then 1.75 s of the times behind, round again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TimeColumn {
    /// `+0x68`.
    behind: bool,
    /// `+0x70`, seconds.
    elapsed: f32,
}

impl TimeColumn {
    /// `0x78DFF0` and `0x78DFEC`.
    pub const FINISH_SECONDS: f32 = 4.5;
    pub const BEHIND_SECONDS: f32 = 1.75;

    /// One frame of the page: past its hold the column turns, else the
    /// frame's `seconds` (`0x865154`) join.
    pub fn step(&mut self, seconds: f32) {
        let hold = if self.behind {
            Self::BEHIND_SECONDS
        } else {
            Self::FINISH_SECONDS
        };
        if self.elapsed > hold {
            self.behind = !self.behind;
            self.elapsed = 0.0;
        } else {
            self.elapsed += seconds;
        }
    }

    /// Whether the times behind show.
    pub fn behind(&self) -> bool {
        self.behind
    }
}

/// The times behind over [`results_changes`] (`0x4BF0A0`, `0x4A4110`): the
/// header "Time Behind", the first row the nil time and each other its
/// finish less the first's, signed (`0x577240` with flag 2).
pub fn behind_changes(changes: &mut Changes, rows: &[Row], strings: &Strings) {
    let Some(first) = rows.first() else {
        return;
    };
    if let Some(label) = strings.get(TIME_BEHIND_KEY) {
        changes.object(TIME_HEADER).text = Some(label.to_string());
    }
    for (i, row) in rows.iter().take(ROWS).enumerate() {
        changes.object(&format!("Time_Data_{}", i + 1)).text = Some(if i == 0 {
            strings.resolve(crate::race_hud::UNSET_TIME_KEY).to_string()
        } else {
            crate::race_hud::time_text(row.ticks - first.ticks, 2)
        });
    }
}

/// What a row writes besides its rank, name, car and highlight.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Column {
    /// The finish time, or a drift's points in its place.
    Time,
    /// `PLAYER_POINT_DATA_n`, `"%$d"` (`0x78F744`).
    Points,
}

/// Rows `1..=ROWS` from `rows` (the number shown and the row), each with
/// its rank, name and car, `columns` and its highlight, and the rows past
/// them hidden (`0x4A4770`). `points` gives the Points column's numbers by
/// row.
pub fn write_rows_with(
    changes: &mut Changes,
    rows: &[(u32, &Row)],
    columns: &[Column],
    points: &dyn Fn(usize) -> u32,
) {
    for (i, &(rank, row)) in rows.iter().take(ROWS).enumerate() {
        let n = i + 1;
        let mut set = |name: String, text: String| {
            let object = changes.object(&name);
            object.hidden = Some(false);
            object.text = Some(text);
        };
        set(format!("RANKING_DATA_{n}"), rank.to_string());
        set(format!("PLAYER_DATA_{n}"), row.name.clone());
        set(format!("Car_Data_{n}"), row.car.clone());
        if columns.contains(&Column::Time) {
            set(
                format!("Time_Data_{n}"),
                match row.points {
                    Some(points) => crate::feng::money(points.max(0.0) as u32),
                    None => crate::race_hud::time_text(row.ticks, 0),
                },
            );
        }
        if columns.contains(&Column::Points) {
            set(
                format!("PLAYER_POINT_DATA_{n}"),
                crate::feng::money(points(i)),
            );
        }
        let highlight = changes.object(&format!("High_Light_{n}"));
        highlight.hidden = Some(false);
        highlight.script = Some((
            feng_hash(if row.local {
                "HIGHLIGHT"
            } else {
                "UNHIGHLIGHT"
            }),
            1_000.0,
        ));
    }
    for n in rows.len().min(ROWS) + 1..=ROWS {
        for name in [
            format!("RANKING_DATA_{n}"),
            format!("PLAYER_DATA_{n}"),
            format!("Car_Data_{n}"),
            format!("Time_Data_{n}"),
            format!("PLAYER_POINT_DATA_{n}"),
            format!("High_Light_{n}"),
        ] {
            changes.object(&name).hidden = Some(true);
        }
    }
}

fn write_rows(changes: &mut Changes, rows: &[(u32, &Row)], columns: &[Column]) {
    write_rows_with(changes, rows, columns, &|_| 0);
}

/// `0x513E70`: the points a round's place earns (`0x7F7B88`, indexed by
/// the place: 8, 6, 4, 3, 2, 1 and 0 for first to seventh).
pub fn round_points(rank: u32) -> u32 {
    usize::try_from(rank)
        .ok()
        .and_then(|rank| rank.checked_sub(1))
        .and_then(|at| crate::career_tournament::RANK_POINTS.get(at).copied())
        .unwrap_or(0)
}

/// `UI_PostRace_TournResults.fng` (`0x4EA490`, `0x4D7400`'s career
/// branch): the round's rows by place as the results', each racer's
/// points for its place beside its time.
pub fn tourn_results_changes(rows: &[Row]) -> Changes {
    let mut changes = Changes::default();
    let ranked: Vec<(u32, &Row)> = rows.iter().map(|row| (row.rank, row)).collect();
    write_rows_with(
        &mut changes,
        &ranked,
        &[Column::Time, Column::Points],
        &|i| ranked.get(i).map_or(0, |(rank, _)| round_points(*rank)),
    );
    changes
}

/// `0x4C07A0`'s career branch: the racers (0 the player) by their points
/// over the rounds (`points`, by racer), most first, a tie in roster
/// order: `0x4A4730` (`second <= first`) through `0x43E650`'s list sort,
/// which keeps the earlier of two equal.
pub fn standings_order(points: &[u32]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..points.len()).collect();
    order.sort_by(|&a, &b| points[b].cmp(&points[a]));
    order
}

/// `UI_PostRace_TournStandings.fng` (`0x4EA570`, `0x4D77A0`): each racer
/// of `rows` in the standings' order, its place in the list (`0x4C0A00`
/// with -1), name, car and its points over the rounds; `NEXT` "Next Race"
/// while a round follows (`0x503080`), else the package's own text.
pub fn standings_changes(
    rows: &[Row],
    points: &[u32],
    next_round: bool,
    strings: &Strings,
) -> Changes {
    let mut changes = Changes::default();
    let listed: Vec<(u32, &Row)> = standings_order(points)
        .into_iter()
        .filter_map(|racer| rows.iter().find(|row| row.racer == racer))
        .enumerate()
        .map(|(at, row)| (at as u32 + 1, row))
        .collect();
    write_rows_with(&mut changes, &listed, &[Column::Points], &|i| {
        listed
            .get(i)
            .and_then(|(_, row)| points.get(row.racer))
            .copied()
            .unwrap_or(0)
    });
    if next_round {
        // `0x4EA67D`: `0x4FFA80`, the default string where a file lacks it.
        changes.object("NEXT").text = Some(strings.resolve(NEXT_RACE_KEY).to_string());
    }
    changes
}

/// `0x513FE0`'s score over a tournament's rounds (`career+0x34E8` over 1):
/// the most points (`A`) and the most below them, a second racer's equal
/// included (`B`), walked in roster order from 0 (`0x7D7D3C`); `100 (A / B
/// - 1)`, or 100 with `B` at 0 (`0x51412A`). `A` and `B` are spilled to
/// `f32`, the ratio less one too, and the product is the caller's
/// (`0x5330D0` spills it to `f32`).
pub fn spread_score(points: &[u32]) -> f32 {
    let (mut most, mut second) = (0.0f32, 0.0f32);
    for &p in points {
        let p = p as f32;
        if p > most {
            second = most;
            most = p;
        } else if p > second {
            second = p;
        }
    }
    if second <= 0.0 {
        return 100.0;
    }
    let ratio = (f64::from(most) / f64::from(second) - 1.0) as f32;
    (f64::from(ratio) * 100.0) as f32
}

/// The reputation a tournament's win shows (`0x5330D0` with `0x513FE0`'s
/// rounds' branch, [`spread_score`]) through the same tiers as a single
/// race's ([`reputation_of_score`]).
pub fn tournament_reputation(category: u8, suv: bool, race_type: u8, points: &[u32]) -> i64 {
    reputation_of_score(category, suv, race_type, spread_score(points))
}

/// The reputation a single race's win shows (`0x5330D0`; R3 in
/// `RACES.md`, `n4c_reward_labels_spec.json`): `0x513FE0`'s score through
/// `0x512B50`'s tiers, 100, 200 and 300.
///
/// The key (`0x512AE0`): a U.R.L. race's (`+0x34` 2) is 6; a sponsor's, an
/// ordinary one or an SUV race maps its type (`+0x0F`) circuit 1, sprint 3,
/// street X 5, drag 2, drift 4, anything else none. The bounds are 1, 2 and
/// 5 except key 4's 10, 20 and 30 (`.data` `0x7F7AC8`).
///
/// The score: a drift's `100 (winner / runner_up - 1)` over the points, any
/// other `100 (1 - winner / runner_up)` over the finish times; 100 where the
/// runner-up's is not positive. Spilled to `f32` before the tiers. A
/// tournament's rounds (`career+0x34E8` 2 or more) score the round points'
/// spread instead ([`tournament_reputation`]).
pub fn reputation(category: u8, suv: bool, race_type: u8, winner: f64, runner_up: f64) -> i64 {
    let score = if runner_up <= 0.0 {
        100.0
    } else if race_type == 5 {
        100.0 * (winner / runner_up - 1.0)
    } else {
        100.0 * (1.0 - winner / runner_up)
    } as f32;
    reputation_of_score(category, suv, race_type, score)
}

/// `0x512B50`: a score through the race's key's tiers (`0x512AE0`).
pub fn reputation_of_score(category: u8, suv: bool, race_type: u8, score: f32) -> i64 {
    let key = if category == 2 {
        6
    } else if category == 1 || category == 3 || suv {
        match race_type {
            0 => 1,
            1 => 3,
            2 => 5,
            4 => 2,
            5 => 4,
            _ => 0,
        }
    } else {
        0
    };
    if key == 0 {
        return 0;
    }
    let bounds: [f32; 3] = if key == 4 {
        [10.0, 20.0, 30.0]
    } else {
        [1.0, 2.0, 5.0]
    };
    match bounds.iter().filter(|&&bound| score >= bound).count() {
        0 => 0,
        n => 100 * n as i64,
    }
}

/// The reward page's changes: the player's name, the reputation and the
/// cash won.
pub fn reward_changes(name: &str, reputation: i64, bank: i64) -> Changes {
    let mut changes = Changes::default();
    changes.object("PLAYER_NAME").text = Some(name.to_string());
    changes.by_hash.entry(REPUTATION_WON).or_default().text = Some(reputation.to_string());
    changes.by_hash.entry(BANK_WON).or_default().text = Some(bank.to_string());
    changes
}

/// One of the menu's rows (`0x4BEE10`, `0x51F670`; N37's
/// `n37_postrace_spec.json`): what it does when chosen, in the builder's
/// order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// `0x4BEC90`: the next round of a tournament, admitted by `0x513FA0`
    /// (`career_tournament::Tournament::next`).
    NextRace,
    /// `0x4BEC20`: back to the free roam the race was engaged in.
    ReturnToExplore,
    /// `0x4BEDC0`.
    WorldMap,
    /// `0x4BECC0`.
    Restart,
    /// `0x4BED10`: Race Stats, N33's page.
    Stats,
    /// `0x4BED90`: the replay of a recorded race, admitted only with a
    /// recorder ([`Gate::recorder`]), which the port has none of.
    Replay,
    /// `0x4BED40`.
    Quit,
}

impl Choice {
    /// The row's icon, a 128 x 64 texture of `GLOBAL/InGameCommon.bun`
    /// (`INGAME_ICON_` + the name below; `RESTART_RAC` is clipped in the
    /// pack and its hash is the clipped name's).
    pub fn icon(self) -> u32 {
        match self {
            Choice::NextRace => 0x12BB_5EA2,
            Choice::ReturnToExplore => 0x62AA_0DF6,
            Choice::WorldMap => 0x3109_913C,
            Choice::Restart => 0xB295_A6B6,
            Choice::Stats => 0x70BB_9626,
            Choice::Replay => 0x84D1_D864,
            Choice::Quit => 0x4C9E_34E6,
        }
    }

    /// The row's label key in the language file.
    pub fn label(self) -> u32 {
        match self {
            Choice::NextRace => 0x23F3_59B8,
            Choice::ReturnToExplore => 0xC3E5_BCDC,
            Choice::WorldMap => 0x5E67_0A9E,
            Choice::Restart => 0x8083_3FC2,
            Choice::Stats => RACE_STATS_KEY,
            Choice::Replay => 0x7840_428A,
            Choice::Quit => 0xC7E1_420C,
        }
    }

    /// Every icon the menu can show, for the loader to ask the packs for.
    pub const ICONS: [u32; 7] = [
        0x12BB_5EA2,
        0x62AA_0DF6,
        0x3109_913C,
        0xB295_A6B6,
        0x70BB_9626,
        0x84D1_D864,
        0x4C9E_34E6,
    ];
}

/// `0x850078`: the session the career runs in.
pub const CAREER_SESSION: u32 = 1;
/// `0x850078` 4, the session that has no replay (`0x4BEE10`).
pub const NO_REPLAY_SESSION: u32 = 4;

/// What `0x4BEE10` reads to admit the rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gate {
    /// `0x850078`.
    pub session: u32,
    /// `0x513FA0`, [`next_round_available`].
    pub next_race: bool,
    /// `0x85BA67`.
    pub world_map: bool,
    /// The recorder's byte (`+0x50EC`), nonzero when there is one.
    pub recorder: bool,
    /// The recorder's signed count (`+0xBC`).
    pub recorded: i32,
}

impl Default for Gate {
    /// A career's race engaged in the world, with no tournament round to
    /// follow and nothing recorded.
    fn default() -> Gate {
        Gate {
            session: CAREER_SESSION,
            next_race: false,
            world_map: false,
            recorder: false,
            recorded: 0,
        }
    }
}

/// `0x513FA0`, the Next Race row's gate: a current round (`+0x34E4`, nonzero),
/// the round after it inside the tournament's `total` rounds
/// (`+0x34E8`, `current + 0xD24 < base + 0x54 + total * 0xD24`), and that
/// round's progress (`0x503320`, `+8`) reading 1. `current` is the round's
/// index, `None` for no round.
pub fn next_round_available(total: i32, current: Option<usize>, next_progress: i32) -> bool {
    let Some(current) = current else {
        return false;
    };
    let total = usize::try_from(total).unwrap_or(0);
    current + 1 < total && next_progress == 1
}

/// The admitted rows, at most seven.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Menu {
    rows: [Choice; 7],
    len: usize,
}

impl Default for Menu {
    fn default() -> Menu {
        rows(&Gate::default())
    }
}

impl Menu {
    /// No rows: a test run's queue has no `UI_PostRace.fng` (`0x4F3EA0`
    /// adds it only with `0x89E7E6` clear).
    pub const EMPTY: Menu = Menu {
        rows: [Choice::Quit; 7],
        len: 0,
    };

    pub fn as_slice(&self) -> &[Choice] {
        &self.rows[..self.len]
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Row `at`, the last one past the end.
    pub fn get(&self, at: usize) -> Choice {
        self.rows[at.min(self.len.saturating_sub(1))]
    }

    /// The menu without `choice`'s row (ours: a LAN race has no Restart
    /// of its own; the room's host restarts it, item 203).
    pub fn without(self, choice: Choice) -> Menu {
        let mut menu = Menu {
            rows: [Choice::Quit; 7],
            len: 0,
        };
        for &row in self.as_slice().iter().filter(|&&row| row != choice) {
            menu.rows[menu.len] = row;
            menu.len += 1;
        }
        menu
    }
}

/// `0x4BEE10`'s rows in its order. A career session (1) has Next Race when
/// `0x513FA0` passes, Return to Explore Mode always, and Return to World Map
/// when its flag is set; every session then has Restart and Race Stats, a
/// Replay only outside session 4 with a recorder holding records, and Quit to
/// Main Menu last. Nothing in the builder changes a row with the race's type,
/// and every admitted row is enabled.
pub fn rows(gate: &Gate) -> Menu {
    let mut menu = Menu {
        rows: [Choice::Quit; 7],
        len: 0,
    };
    let mut add = |choice: Choice| {
        menu.rows[menu.len] = choice;
        menu.len += 1;
    };
    if gate.session == CAREER_SESSION {
        if gate.next_race {
            add(Choice::NextRace);
        }
        add(Choice::ReturnToExplore);
        if gate.world_map {
            add(Choice::WorldMap);
        }
    }
    add(Choice::Restart);
    add(Choice::Stats);
    if gate.session != NO_REPLAY_SESSION && gate.recorder && gate.recorded > 0 {
        add(Choice::Replay);
    }
    add(Choice::Quit);
    menu
}

/// The menu page's changes (`0x4BEE10` into the pause screens' icon row,
/// `FENG.md` 3.1): the admitted rows' icons in `option_1..`, slid to the
/// selection, the unused slots and the template hidden, the selected row's
/// label under the row in `ICON_TITLE`, the highlight pulsing and the arrows
/// gone at the ends. The frame, the Back and Select foot and the header are
/// the package's own.
pub fn menu_changes(
    package: &Package,
    menu: &Menu,
    selected: usize,
    slide: f32,
    pulse_ms: f32,
    strings: &Strings,
) -> Changes {
    let rows = menu
        .as_slice()
        .iter()
        .map(|&choice| IconRow {
            icon: choice.icon(),
            // The icon option's label (`0x51F670`, `0x4BEE10`), drawn on
            // `ICON_TITLE` by its hash: the package's own where a file
            // lacks it, for which the row takes nothing.
            label: strings.get(choice.label()).unwrap_or_default().to_string(),
        })
        .collect::<Vec<_>>();
    crate::feng::icon_screen(
        package,
        &rows,
        selected.min(rows.len().saturating_sub(1)),
        slide,
        None,
        pulse_ms,
    )
}

/// The question's dialog (`0x54C3D0` with two buttons): the body its
/// text, Button1 OK and Button2 Cancel, Button3 hidden, the focused one
/// highlighted and pulsing. The title is left as the package has it.
pub fn dialog_changes(ask: Ask, ok: bool, pulse_ms: f32, strings: &Strings) -> Changes {
    use crate::photo_shoot::question;
    use crate::photo_shoot::script::{HIGHLIGHT, PULSE_MS, UNHIGHLIGHT};
    let mut changes = Changes::default();
    // The body through `0x558790`, the default string where a file lacks
    // it (`0x5587A3`); the buttons labels (`0x54C3D0`, `0x495460`,
    // `0x50C900`), the package's own text where a file lacks one.
    changes.by_hash.entry(question::BODY).or_default().text =
        Some(strings.resolve(ask.text()).to_string());
    changes.by_hash.entry(question::ONE).or_default().hidden = Some(true);
    changes.by_hash.entry(question::ONE_BOX).or_default().hidden = Some(true);
    for (text_hash, box_hash, key, focused) in [
        (question::YES, question::YES_BOX, OK_TEXT, ok),
        (question::NO, question::NO_BOX, CANCEL_TEXT, !ok),
    ] {
        let label = changes.by_hash.entry(text_hash).or_default();
        label.text = strings.get(key).map(str::to_string);
        label.script = Some(if focused {
            (HIGHLIGHT, pulse_ms.rem_euclid(PULSE_MS))
        } else {
            (UNHIGHLIGHT, 0.0)
        });
        changes.by_hash.entry(box_hash).or_default().script =
            Some((if focused { HIGHLIGHT } else { UNHIGHLIGHT }, 0.0));
    }
    changes
}

/// Where the row rests with row `at` selected, for the slide.
pub fn slide_target(package: &Package, at: usize) -> f32 {
    scroller::target(at, crate::feng::icon_master(package).1)
}

/// A question the menu asks before a row acts (`0x4BEC20`, `0x4BECC0`,
/// `0x4BED40`, `0x4BEDC0` through `0x558790`): OK sends the row's message, Cancel and
/// Back return to the menu (`0x54C050`, `0x4F39A0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// Return to Explore with a tournament's round left (`0x503080`).
    Tournament,
    /// Return to World Map, a race engaged from the crib's.
    WorldMap,
    Restart,
    Quit,
}

impl Ask {
    /// The question's text (LANGUAGES/English.bin).
    pub fn text(self) -> u32 {
        match self {
            Ask::Tournament => 0x6C32_8734,
            Ask::WorldMap => 0x33C4_2E03,
            Ask::Restart => 0xAA50_AA02,
            Ask::Quit => 0xE15B_558A,
        }
    }

    /// The row OK answers.
    pub fn choice(self) -> Choice {
        match self {
            Ask::Tournament => Choice::ReturnToExplore,
            Ask::WorldMap => Choice::WorldMap,
            Ask::Restart => Choice::Restart,
            Ask::Quit => Choice::Quit,
        }
    }
}

/// The dialog's buttons (`0x558680`): OK and Cancel.
pub const OK_TEXT: u32 = 0x0000_0639;
pub const CANCEL_TEXT: u32 = 0x5413_89E5;

/// Where the pages stand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Page {
    Results,
    /// A tournament's round: its results with their points, then the
    /// standings over the rounds, in the results' place.
    TournResults,
    TournStandings,
    Reward,
    /// The menu, its selected option.
    Menu(usize),
    /// Race Stats (N33, `race_stats`): the racer shown, by rank order.
    Stats(usize),
    /// The sponsor offer's intro (`UI_SponsorPopup.fng`, N37).
    SponsorIntro,
    /// The sponsor contract (`UI_Sponsorship_new.fng`), its selected row.
    Sponsor(usize),
    /// The contract's question (`0x4C14C0`) over that row, Yes or No
    /// focused (it opens on No, as [`Page::Ask`] on Cancel).
    Confirm {
        at: usize,
        yes: bool,
    },
    /// A menu row's question over the menu on row `at`, OK or Cancel
    /// focused (it opens on Cancel, `0x52CE40` on Button2).
    Ask {
        at: usize,
        ask: Ask,
        ok: bool,
    },
}

impl Page {
    /// The page as the runlog names it.
    pub fn log_name(self) -> String {
        match self {
            Page::Results => "Results".to_string(),
            Page::TournResults => "Tournament results".to_string(),
            Page::TournStandings => "Tournament standings".to_string(),
            Page::Reward => "Reward".to_string(),
            Page::Menu(at) => format!("Menu {at}"),
            Page::Stats(at) => format!("Stats {at}"),
            Page::SponsorIntro => "Sponsor intro".to_string(),
            Page::Sponsor(at) => format!("Sponsor {at}"),
            Page::Confirm { at, yes } => {
                format!("Sponsor confirm {at} {}", if yes { "Yes" } else { "No" })
            }
            Page::Ask { ask, ok, .. } => {
                format!("Ask {ask:?} {}", if ok { "OK" } else { "Cancel" })
            }
        }
    }
}

/// The queue (`0x4F3EA0`, `0x4BFF80`, `0x4C0020`): its pages, the reward's
/// only when the race pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pages {
    pub page: Page,
    pub reward: bool,
    /// The page Race Stats returns to (`0x7F45A1`: the menu's or the
    /// results'), the racers it walks and the local one it opens on.
    pub stats_back: Page,
    pub racers: usize,
    pub local: usize,
    /// The last walk's side, for the arrows' scripts.
    pub pressed_right: bool,
    /// The menu's admitted rows ([`rows`]).
    pub menu: Menu,
    /// The sponsor contract's rows, 0 when no offer stands (`0x4A4610`).
    pub sponsors: usize,
    /// The row Yes was answered on, for the caller to sign.
    pub signed: Option<usize>,
    /// A drag test run's results ([`Pages::test_run`]): ACCEPT restarts.
    pub test_run: bool,
    /// A career round with a next one (`0x503080`): Return to Explore asks
    /// first.
    pub tournament_left: bool,
    /// The questions can be drawn (ours: without [`DIALOG`] the rows act at
    /// once, so a page that cannot draw never holds the flow).
    pub asks: bool,
    /// The contract's terms: their first line shown (`0x544880`, from 0 at
    /// each new sponsor, `0x5446F0`), and the most it can be, which the
    /// page's draw sets from the terms' lines.
    pub terms_first: usize,
    pub terms_most: usize,
    /// A tournament's round: its two pages in the results' place.
    pub tournament: bool,
}

/// A button on a page.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Accept,
    Back,
    Up,
    Down,
    Left,
    Right,
    /// The results page's Race Stats (`UI_SWITCH_TO_STATS`).
    Stats,
}

impl Pages {
    pub fn new(reward: bool) -> Pages {
        Pages {
            page: Page::Results,
            reward,
            stats_back: Page::Results,
            racers: 1,
            local: 0,
            pressed_right: false,
            menu: Menu::default(),
            sponsors: 0,
            signed: None,
            test_run: false,
            tournament_left: false,
            asks: true,
            terms_first: 0,
            terms_most: 0,
            tournament: false,
        }
    }

    /// A tournament's round (`0x4C0050`, `0x4C00C0`): its results and
    /// standings in the results' place, the queue opening on the first.
    pub fn with_tournament(mut self, tournament: bool) -> Pages {
        self.tournament = tournament;
        if tournament {
            self.page = Page::TournResults;
            self.stats_back = Page::TournResults;
        }
        self
    }

    /// The last of the results' pages: the standings in a tournament.
    fn results_page(&self) -> Page {
        if self.tournament {
            Page::TournStandings
        } else {
            Page::Results
        }
    }

    /// A drag test run's queue (N78's TEST RUN table, the tuning's test run
    /// `0x89E7E6` with the drag `0x4018F0`). Entering state 7 (`0x603EB0`
    /// event 1, after `0x60AAA0` made the queue) shows the results, and the
    /// drag clears `+0x44`, so the run neither restarts at once, as every
    /// other test run does (`0x601020(10)`), nor plays a race-end scene
    /// (`+8 = 5` and event 4: the LOADING state of kind 5, `nis_ending`).
    /// The queue has no reward and no
    /// `UI_PostRace.fng` (`0x4F3EA0`, both gated on `0x89E7E6` clear), and
    /// its one racer is the player (item 179). On the results
    /// (`0x4E9A20`): ACCEPT restarts the run (`0x4E9A68`: `0x5100B0`, then
    /// controller event 9), so no page after them is reached; `PAD_BUTTON1`
    /// opens Race Stats with no button shown (`0x4E9ADC`; `GROUP_BUTTON1`
    /// stays at its `INIT`, which chains to `HIDE`); `PAD_BACK` has no case
    /// and does nothing.
    pub fn test_run() -> Pages {
        Pages {
            menu: Menu::EMPTY,
            test_run: true,
            ..Pages::new(false)
        }
    }

    /// An offer of `rows` sponsors stands: its two pages follow the reward
    /// and come before the menu (`0x4F3EA0`).
    pub fn with_sponsors(mut self, rows: usize) -> Pages {
        self.sponsors = rows;
        self
    }

    /// A tournament's round left (`0x503080`).
    pub fn with_tournament_left(mut self, left: bool) -> Pages {
        self.tournament_left = left;
        self
    }

    /// Whether the questions can be drawn.
    pub fn with_asks(mut self, asks: bool) -> Pages {
        self.asks = asks;
        self
    }

    /// The question a row asks before it acts, if any.
    fn ask_of(&self, choice: Choice) -> Option<Ask> {
        if !self.asks {
            return None;
        }
        match choice {
            Choice::ReturnToExplore if self.tournament_left => Some(Ask::Tournament),
            Choice::WorldMap => Some(Ask::WorldMap),
            Choice::Restart => Some(Ask::Restart),
            Choice::Quit => Some(Ask::Quit),
            _ => None,
        }
    }

    /// The page after the results and the reward.
    fn after_reward(&self) -> Page {
        if self.sponsors > 0 {
            Page::SponsorIntro
        } else {
            Page::Menu(0)
        }
    }

    /// The page the reward's and the results' next is Back from: the
    /// reward's, or the results' without one.
    fn before_offer(&self) -> Page {
        if self.reward {
            Page::Reward
        } else {
            self.results_page()
        }
    }

    /// The menu's rows, as `0x4BEE10` admits them for the race.
    pub fn with_menu(mut self, menu: Menu) -> Pages {
        self.menu = menu;
        self
    }

    /// The racers Race Stats walks and the local one's index among them
    /// (`0x4FBBC0`: the first record whose car is the local one's).
    pub fn with_racers(mut self, racers: usize, local: usize) -> Pages {
        self.racers = racers.max(1);
        self.local = local.min(self.racers - 1);
        self
    }

    /// The package the page draws.
    pub fn package(&self) -> &'static str {
        match self.page {
            Page::Results => RESULTS,
            Page::TournResults => TOURN_RESULTS,
            Page::TournStandings => TOURN_STANDINGS,
            Page::Reward => REWARD,
            Page::Menu(_) => MENU,
            Page::Ask { .. } => DIALOG,
            Page::Stats(_) => crate::race_stats::PACKAGE,
            Page::SponsorIntro => crate::sponsor_pages::INTRO,
            Page::Sponsor(_) | Page::Confirm { .. } => crate::sponsor_pages::CONTRACT,
        }
    }

    /// Race Stats opens on the local racer: `0x4FBBC0` walks right to it
    /// from the first (`0xB5971BF1` into `0x4A4480`), and at the first
    /// sets the arrows as for a press left.
    fn open_stats(&mut self) {
        self.pressed_right = self.local > 0;
        self.page = Page::Stats(self.local);
    }

    /// One press: ACCEPT advances (on the menu, chooses), BACK goes to the
    /// page before when there is one.
    /// The sound of `press` on the page `before` showed, the pages now
    /// `self` (item 38, `fe_screen_sounds`): the results, the reward, a
    /// tournament's two pages and the offer's intro none (`0x4E9A20`,
    /// `0x4D7350`, `0x4F4370`, `0x4EA6A0`, `0x4C12E0`); the menu and the
    /// contract the icon scroller's on their rows (`0x4F39A0`, `0x4C1340`
    /// over `0x543D40`), the contract's UP and DOWN on its terms none
    /// (`0x5448F0`); the questions the generic dialog's two buttons
    /// (`0x54C050`); Race Stats its own (`0x4FBE20`). Ours: the menu's UP
    /// and DOWN move its row as LEFT and RIGHT do, and sound as they do.
    pub fn sound(&self, before: &Pages, press: Press) -> Option<crate::fe_screen_sounds::Sound> {
        use crate::fe_screen_sounds::{self as screen, Press as P};
        let press = match press {
            Press::Accept => P::Accept,
            Press::Back => P::Back,
            Press::Up => P::Up,
            Press::Down => P::Down,
            Press::Left => P::Left,
            Press::Right => P::Right,
            Press::Stats => return None,
        };
        match before.page {
            Page::Menu(at) => {
                let press = match press {
                    P::Up => P::Left,
                    P::Down => P::Right,
                    press => press,
                };
                screen::icon_scroller(press, true, at == 0, at + 1 >= before.menu.len(), false)
            }
            Page::Sponsor(at) => {
                screen::icon_scroller(press, true, at == 0, at + 1 >= before.sponsors, false)
            }
            Page::Ask { .. } | Page::Confirm { .. } => screen::dialog(press, 2, true),
            Page::Stats(_) => screen::race_stats(press, self.page != before.page),
            _ => None,
        }
    }

    pub fn press(&mut self, press: Press) -> Option<Choice> {
        match (self.page, press) {
            // A drag test run's results: the run again (`0x4E9A68`).
            (Page::Results, Press::Accept) if self.test_run => return Some(Choice::Restart),
            (Page::Results, Press::Accept) => {
                self.page = if self.reward {
                    Page::Reward
                } else {
                    self.after_reward()
                };
            }
            (Page::Reward, Press::Accept) => self.page = self.after_reward(),
            // A tournament's two pages (`0x4F4370`, `0x4EA6A0`): ACCEPT on
            // (`0x4BFF80`), BACK to the page before (`0x4C0020`).
            (Page::TournResults, Press::Accept) => self.page = Page::TournStandings,
            (Page::TournStandings, Press::Accept) => {
                self.page = if self.reward {
                    Page::Reward
                } else {
                    self.after_reward()
                };
            }
            (Page::TournStandings, Press::Back) => self.page = Page::TournResults,
            // The offer's intro goes on to the contract (`0x4C12E0`: ACCEPT
            // or `0x406415E3`); Back is the page before.
            (Page::SponsorIntro, Press::Accept) => self.page = Page::Sponsor(0),
            (Page::SponsorIntro, Press::Back) => self.page = self.before_offer(),
            // LEFT and RIGHT along the logos, the terms back at their top
            // (`0x5446F0`); UP and DOWN scroll the terms a line, clamped
            // (`0x50DB40` binds `0x72619778` and `0x911C0A4B`; `0x5448F0`,
            // `0x544880`). Until 2026-11-08 UP and DOWN moved along the
            // logos too, and the terms past ten lines could not be read.
            (Page::Sponsor(at), Press::Left) => {
                self.page = Page::Sponsor(at.saturating_sub(1));
                self.terms_first = 0;
            }
            (Page::Sponsor(at), Press::Right) => {
                self.page = Page::Sponsor((at + 1).min(self.sponsors.saturating_sub(1)));
                self.terms_first = 0;
            }
            (Page::Sponsor(_), Press::Up) => self.terms_first = self.terms_first.saturating_sub(1),
            (Page::Sponsor(_), Press::Down) => {
                self.terms_first = (self.terms_first + 1).min(self.terms_most)
            }
            (Page::Sponsor(at), Press::Accept) => self.page = Page::Confirm { at, yes: false },
            (Page::Sponsor(_), Press::Back) => self.page = Page::SponsorIntro,
            // The question's two buttons (`0x54C050`), left and right with
            // no wrap: Yes signs and the queue moves on (`0x4C1340`); No or
            // Back leaves the contract as it was.
            (Page::Confirm { at, .. }, Press::Left) => {
                self.page = Page::Confirm { at, yes: true };
            }
            (Page::Confirm { at, .. }, Press::Right) => {
                self.page = Page::Confirm { at, yes: false };
            }
            (Page::Confirm { at, yes: true }, Press::Accept) => {
                self.signed = Some(at);
                self.page = Page::Menu(0);
            }
            (Page::Confirm { at, .. }, Press::Accept | Press::Back) => {
                self.page = Page::Sponsor(at);
            }
            (Page::Reward, Press::Back) => self.page = self.results_page(),
            (Page::Menu(_), Press::Back) => {
                self.page = if self.reward {
                    Page::Reward
                } else {
                    self.results_page()
                };
            }
            (Page::Menu(at), Press::Up | Press::Left) => {
                self.page = Page::Menu(at.saturating_sub(1));
            }
            (Page::Menu(at), Press::Down | Press::Right) => {
                self.page = Page::Menu((at + 1).min(self.menu.len().saturating_sub(1)));
            }
            // Race Stats is a page of its own, back to the menu on this row.
            (Page::Menu(at), Press::Accept) if self.menu.get(at) == Choice::Stats => {
                self.stats_back = Page::Menu(at);
                self.open_stats();
            }
            (Page::Menu(at), Press::Accept) => {
                let choice = self.menu.get(at);
                match self.ask_of(choice) {
                    Some(ask) => self.page = Page::Ask { at, ask, ok: false },
                    None => return Some(choice),
                }
            }
            // The question (`0x54C050`): left and right move between OK and
            // Cancel, no wrap; up and down act only with three buttons.
            (Page::Ask { at, ask, .. }, Press::Left) => {
                self.page = Page::Ask { at, ask, ok: true };
            }
            (Page::Ask { at, ask, .. }, Press::Right) => {
                self.page = Page::Ask { at, ask, ok: false };
            }
            (Page::Ask { at, ask, ok }, Press::Accept) => {
                self.page = Page::Menu(at);
                if ok {
                    return Some(ask.choice());
                }
            }
            (Page::Ask { at, .. }, Press::Back) => self.page = Page::Menu(at),
            // Race Stats from the results (`0x4E9ADC`), back to them.
            (Page::Results, Press::Stats) => {
                self.stats_back = Page::Results;
                self.open_stats();
            }
            (Page::Stats(at), Press::Left | Press::Right) => {
                let right = press == Press::Right;
                self.pressed_right = right;
                self.page = Page::Stats(crate::race_stats::navigate(self.racers, at, right));
            }
            // `0x4FBE20` answers left, right, back and the mouse only:
            // ACCEPT does nothing here.
            (Page::Stats(_), Press::Back) => self.page = self.stats_back,
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_lan_race_s_menu_has_no_restart() {
        let menu = super::rows(&super::Gate {
            session: crate::quick_race::SESSION,
            ..super::Gate::default()
        })
        .without(super::Choice::Restart);
        assert_eq!(
            menu.as_slice(),
            &[super::Choice::Stats, super::Choice::Quit]
        );
    }

    use super::*;

    /// The results say nothing; the menu's row sounds short of its ends,
    /// SELECT and BACK; a question's buttons every press.
    #[test]
    fn each_page_plays_its_handlers_sounds() {
        use crate::fe_screen_sounds::Sound;
        use crate::fe_sounds::{Action, Control};
        let scroller = |action| Some(Sound::Menu(action, Control::IconScroller));
        let mut pages = Pages::new(false);
        let step = |pages: &mut Pages, press| {
            let before = *pages;
            pages.press(press);
            pages.sound(&before, press)
        };
        pages.page = Page::Results;
        assert_eq!(step(&mut pages, Press::Accept), None);
        pages.page = Page::Menu(0);
        assert_eq!(step(&mut pages, Press::Left), None);
        assert_eq!(step(&mut pages, Press::Right), scroller(Action::Right));
        assert_eq!(step(&mut pages, Press::Up), scroller(Action::Left));
        let last = pages.menu.len() - 1;
        pages.page = Page::Menu(last);
        assert_eq!(step(&mut pages, Press::Right), None);
        assert_eq!(step(&mut pages, Press::Back), scroller(Action::Back));
        pages.page = Page::Ask {
            at: 0,
            ask: Ask::Quit,
            ok: false,
        };
        assert_eq!(
            step(&mut pages, Press::Right),
            Some(Sound::Menu(Action::Right, Control::Generic))
        );
    }

    /// A race engaged from the crib's World Map (`0x85BA67`) has Return to
    /// World Map under Return to Explore, which asks first and posts the
    /// race (`0x4BEDC0`, `0x4A3DC0`).
    #[test]
    fn a_race_from_the_cribs_map_goes_back_to_it() {
        let mut pages = Pages::new(false).with_menu(rows(&Gate {
            world_map: true,
            ..Gate::default()
        }));
        assert_eq!(
            pages.menu.as_slice(),
            [
                Choice::ReturnToExplore,
                Choice::WorldMap,
                Choice::Restart,
                Choice::Stats,
                Choice::Quit
            ]
        );
        pages.page = Page::Menu(1);
        assert_eq!(pages.press(Press::Accept), None);
        assert_eq!(
            pages.page,
            Page::Ask {
                at: 1,
                ask: Ask::WorldMap,
                ok: false
            }
        );
        pages.press(Press::Left);
        assert_eq!(pages.press(Press::Accept), Some(Choice::WorldMap));
    }

    /// Restart and Quit ask first, on Cancel; Cancel or Back is the menu
    /// again, Left then Accept the row; Return to Explore asks only with a
    /// tournament's round left; without the dialog nothing asks.
    #[test]
    fn the_menus_questions_open_on_cancel() {
        let row = |pages: &Pages, choice: Choice| {
            pages
                .menu
                .as_slice()
                .iter()
                .position(|&c| c == choice)
                .unwrap()
        };
        for (choice, ask) in [(Choice::Restart, Ask::Restart), (Choice::Quit, Ask::Quit)] {
            let mut pages = Pages::new(false);
            if !pages.menu.as_slice().contains(&choice) {
                continue;
            }
            let at = row(&pages, choice);
            pages.page = Page::Menu(at);
            assert_eq!(pages.press(Press::Accept), None);
            assert_eq!(pages.page, Page::Ask { at, ask, ok: false });
            assert_eq!(pages.package(), DIALOG);
            assert_eq!(pages.press(Press::Up), None);
            assert_eq!(pages.press(Press::Accept), None);
            assert_eq!(pages.page, Page::Menu(at));
            pages.press(Press::Accept);
            pages.press(Press::Left);
            assert_eq!(pages.page.log_name(), format!("Ask {ask:?} OK"));
            assert_eq!(pages.press(Press::Accept), Some(choice));
            pages.page = Page::Menu(at);
            pages.press(Press::Accept);
            pages.press(Press::Left);
            pages.press(Press::Back);
            assert_eq!(pages.page, Page::Menu(at));
            let mut plain = Pages::new(false).with_asks(false);
            plain.page = Page::Menu(at);
            assert_eq!(plain.press(Press::Accept), Some(choice));
        }
        let mut pages = Pages::new(false);
        let at = row(&pages, Choice::ReturnToExplore);
        pages.page = Page::Menu(at);
        assert_eq!(pages.press(Press::Accept), Some(Choice::ReturnToExplore));
        let mut pages = Pages::new(false).with_tournament_left(true);
        pages.page = Page::Menu(at);
        assert_eq!(pages.press(Press::Accept), None);
        assert_eq!(
            pages.page,
            Page::Ask {
                at,
                ask: Ask::Tournament,
                ok: false
            }
        );
        // The test run's results restart at once.
        assert_eq!(
            Pages::test_run().press(Press::Accept),
            Some(Choice::Restart)
        );
    }

    /// The dialog's body is the question, OK and Cancel its buttons, the
    /// third hidden, the focused box highlighted.
    #[test]
    fn the_dialog_shows_the_question() {
        use crate::photo_shoot::question;
        use crate::photo_shoot::script::{HIGHLIGHT, UNHIGHLIGHT};
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = Strings::parse(&english);
        for ask in [Ask::Tournament, Ask::WorldMap, Ask::Restart, Ask::Quit] {
            for ok in [false, true] {
                let changes = dialog_changes(ask, ok, 0.0, &strings);
                let at = |hash: u32| changes.by_hash.get(&hash).unwrap();
                assert_eq!(at(question::BODY).text.as_deref(), Some(english_ask(ask)));
                assert_eq!(at(question::YES).text.as_deref(), Some("OK"));
                assert_eq!(at(question::NO).text.as_deref(), Some("Cancel"));
                assert_eq!(at(question::ONE).hidden, Some(true));
                assert_eq!(at(question::ONE_BOX).hidden, Some(true));
                let (on, off) = if ok {
                    (question::YES_BOX, question::NO_BOX)
                } else {
                    (question::NO_BOX, question::YES_BOX)
                };
                assert_eq!(at(on).script, Some((HIGHLIGHT, 0.0)));
                assert_eq!(at(off).script, Some((UNHIGHLIGHT, 0.0)));
            }
        }
    }

    #[test]
    fn the_queue_runs_results_reward_menu_and_back() {
        let mut pages = Pages::new(true);
        assert_eq!(pages.package(), RESULTS);
        assert_eq!(pages.press(Press::Back), None);
        assert_eq!(
            pages.page,
            Page::Results,
            "back at the first page does nothing"
        );
        pages.press(Press::Accept);
        assert_eq!(pages.package(), REWARD);
        pages.press(Press::Back);
        assert_eq!(pages.page, Page::Results);
        pages.press(Press::Accept);
        pages.press(Press::Accept);
        assert_eq!(pages.page, Page::Menu(0));
        pages.press(Press::Down);
        // Restart asks first (`0x4BECC0`): LEFT, X restarts.
        assert_eq!(pages.press(Press::Accept), None);
        pages.press(Press::Left);
        assert_eq!(pages.press(Press::Accept), Some(Choice::Restart));
        assert_eq!(pages.page, Page::Menu(1));
        // Race Stats from the menu's row comes back to that row.
        pages.press(Press::Down);
        assert_eq!(pages.page, Page::Menu(2));
        assert_eq!(pages.press(Press::Accept), None);
        assert_eq!(pages.page, Page::Stats(0));
        pages.press(Press::Back);
        assert_eq!(pages.page, Page::Menu(2));
        // No wrap at either end.
        pages.press(Press::Right);
        pages.press(Press::Right);
        assert_eq!(pages.page, Page::Menu(3));
        assert_eq!(pages.press(Press::Accept), None);
        pages.press(Press::Left);
        assert_eq!(pages.press(Press::Accept), Some(Choice::Quit));
        let mut start = Pages::new(false);
        start.press(Press::Accept);
        start.press(Press::Left);
        assert_eq!(start.page, Page::Menu(0));
        let mut unpaid = Pages::new(false);
        unpaid.press(Press::Accept);
        assert_eq!(
            unpaid.page,
            Page::Menu(0),
            "no reward page when nothing pays"
        );
        assert_eq!(unpaid.press(Press::Accept), Some(Choice::ReturnToExplore));
    }

    /// The reputation's tiers: R3's vectors on key 1 (a circuit) and key 4
    /// (a drift), the packet's three margins, and the key's events.
    #[test]
    fn the_reputation_is_the_margins_tier() {
        // A score straight in: winner 100 - s against 100.
        let circuit = |score: f64| reputation(3, false, 0, 100.0 - score, 100.0);
        for (score, want) in [
            (0.5, 0),
            (0.99, 0),
            (1.0, 100),
            (1.99, 100),
            (2.0, 200),
            (4.99, 200),
            (5.0, 300),
            (10.0, 300),
        ] {
            assert_eq!(circuit(score), want, "score {score}");
        }
        let drift = |score: f64| reputation(3, false, 5, 100.0 + score, 100.0);
        for (score, want) in [(9.99, 0), (10.0, 100), (20.0, 200), (30.0, 300)] {
            assert_eq!(drift(score), want, "drift score {score}");
        }
        // No runner-up's time: the score is 100.
        assert_eq!(reputation(3, false, 1, 60.0, 0.0), 300);
        // A U.R.L. race keys 6, on the times.
        assert_eq!(reputation(2, false, 0, 98.0, 100.0), 200);
        // A category with no key and no SUV flag shows none.
        assert_eq!(reputation(0, false, 0, 50.0, 100.0), 0);
        assert_eq!(reputation(3, false, 3, 50.0, 100.0), 0);
    }

    /// An offer's two pages sit between the reward and the menu; Yes signs
    /// the row once and moves on, No and Back leave the contract up, and the
    /// menu's Back skips the offer (`0x4F3EA0`, `0x4C12E0`, `0x4C1340`).
    #[test]
    fn an_offer_adds_its_two_pages_before_the_menu() {
        let mut pages = Pages::new(true).with_sponsors(3);
        pages.press(Press::Accept);
        pages.press(Press::Accept);
        assert_eq!(pages.page, Page::SponsorIntro);
        assert_eq!(pages.package(), crate::sponsor_pages::INTRO);
        pages.press(Press::Back);
        assert_eq!(pages.page, Page::Reward);
        pages.press(Press::Accept);
        pages.press(Press::Accept);
        assert_eq!(pages.page, Page::Sponsor(0));
        assert_eq!(pages.package(), crate::sponsor_pages::CONTRACT);
        for _ in 0..4 {
            pages.press(Press::Right);
        }
        assert_eq!(pages.page, Page::Sponsor(2), "no wrap");
        pages.press(Press::Back);
        assert_eq!(pages.page, Page::SponsorIntro);
        pages.press(Press::Accept);
        // DOWN and UP scroll the terms, clamped, and leave the logo.
        pages.terms_most = 2;
        for _ in 0..3 {
            pages.press(Press::Down);
        }
        assert_eq!((pages.page, pages.terms_first), (Page::Sponsor(0), 2));
        pages.press(Press::Up);
        assert_eq!(pages.terms_first, 1);
        pages.press(Press::Right);
        assert_eq!((pages.page, pages.terms_first), (Page::Sponsor(1), 0));
        pages.press(Press::Accept);
        assert_eq!(pages.page, Page::Confirm { at: 1, yes: false });
        assert_eq!(pages.package(), crate::sponsor_pages::CONTRACT);
        pages.press(Press::Back);
        assert_eq!((pages.page, pages.signed), (Page::Sponsor(1), None));
        // It opens on No, which signs nothing; LEFT to Yes, which does.
        pages.press(Press::Accept);
        pages.press(Press::Accept);
        assert_eq!((pages.page, pages.signed), (Page::Sponsor(1), None));
        pages.press(Press::Accept);
        pages.press(Press::Left);
        pages.press(Press::Right);
        pages.press(Press::Left);
        assert_eq!(pages.page, Page::Confirm { at: 1, yes: true });
        pages.press(Press::Accept);
        assert_eq!((pages.page, pages.signed), (Page::Menu(0), Some(1)));
        pages.press(Press::Back);
        assert_eq!(pages.page, Page::Reward, "the menu's Back skips the offer");
        // Without a reward the results lead to the intro, and Back at the
        // head does nothing.
        let mut unpaid = Pages::new(false).with_sponsors(1);
        assert_eq!(unpaid.press(Press::Back), None);
        assert_eq!(unpaid.page, Page::Results);
        unpaid.press(Press::Accept);
        assert_eq!(unpaid.page, Page::SponsorIntro);
        unpaid.press(Press::Back);
        assert_eq!(unpaid.page, Page::Results);
    }

    /// A question's English, as the language file says it.
    fn english_ask(ask: Ask) -> &'static str {
        match ask {
            Ask::Tournament => {
                "Are you sure you want to return to explore mode?^Your tournament progress will be lost."
            }
            Ask::WorldMap => "Back to the World Map?",
            Ask::Restart => "Restart race?^All unsaved race progress will be lost.",
            Ask::Quit => "Quit to Main Menu?^All unsaved race progress will be lost.",
        }
    }

    /// Item 182: a drift ranks by points, highest first.
    #[test]
    fn a_drift_ranks_by_points() {
        assert_eq!(
            drift_order(&[1200.0, 3400.0, 0.0, 2100.0]),
            vec![1, 3, 0, 2]
        );
        assert_eq!(drift_order(&[500.0]), vec![0]);
    }

    /// A drift's place is the shown order's (`0x56DD90`): on equal points
    /// the player stands where the merge leaves it, the row the results
    /// draw.
    #[test]
    fn the_drift_place_is_the_shown_order() {
        for points in [
            vec![1200.0, 3400.0, 0.0, 2100.0],
            vec![2100.0, 2100.0, 900.0],
            vec![900.0, 2100.0, 2100.0, 900.0],
            vec![0.0, 0.0, 0.0, 0.0],
            vec![500.0],
        ] {
            let shown = drift_order(&points);
            let place = drift_place(&points);
            assert_eq!(shown[place as usize - 1], 0, "{points:?}");
        }
        assert_eq!(drift_place(&[1200.0, 3400.0, 0.0, 2100.0]), 3);
        assert_eq!(drift_place(&[500.0]), 1);
        // A tie: the merges take the right on equal points, so the player
        // level with the last racer stands second, not first as the count
        // of those above had it; level with the first, first.
        assert_eq!(drift_order(&[2100.0, 900.0, 2100.0]), vec![2, 0, 1]);
        assert_eq!(drift_place(&[2100.0, 900.0, 2100.0]), 2);
        assert_eq!(drift_place(&[2100.0, 2100.0, 900.0]), 1);
    }

    /// The profile's name on the Results and the reward (`profile_name`,
    /// `0x5F41B0`'s 15 characters): "Player", 15 characters and "No
    /// Profile" land in `PLAYER_DATA_1` and `PLAYER_NAME` as given, on the
    /// canvas; a Results name stays inside its column, the placeholder's 15
    /// `W`s and left of the car, and the reward's within its buffer of 27
    /// (`UI_PostRaceReward.fng`'s `PLAYER_NAME`, its placeholder "Little
    /// Timmy").
    #[test]
    fn the_profile_name_lands_on_the_results_and_reward() {
        use crate::feng::{fonts, packages, quads};
        use crate::profile_name::{race, shown};
        let read = |name: &str| -> Option<Vec<u8>> {
            let raw = std::fs::read(format!("../nfsu2/{name}")).ok()?;
            Some(if raw.starts_with(b"JDLZ") {
                gizmo_nfs::compression::decompress(&raw).ok()?
            } else {
                raw
            })
        };
        let (Some(race_bundle), Some(globala), Some(english)) = (
            read(BUNDLE),
            read("GLOBAL/GLOBALA.BUN"),
            read("LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = Strings::parse(&english);
        let mut fonts = fonts(&globala);
        for (hash, font) in crate::feng::fonts(&english) {
            fonts.entry(hash).or_insert(font);
        }
        let package = |name: &str| {
            packages(&race_bundle)
                .into_iter()
                .find(|(each, _)| each.eq_ignore_ascii_case(name))
                .map(|(_, body)| Package::parse(&body))
                .unwrap_or_else(|| panic!("{name}"))
        };
        let (results, reward) = (package(RESULTS), package(REWARD));
        let only = |package: &Package, name: &str| {
            let found = package.named(name);
            assert_eq!(found.len(), 1, "{name}");
            found[0]
        };
        let on_canvas = |quads: &[crate::feng::Quad], object: usize, label: &str| {
            let glyphs: Vec<_> = quads.iter().filter(|q| q.object == object).collect();
            assert!(!glyphs.is_empty(), "{label} drawn");
            for corner in glyphs.iter().flat_map(|q| q.corners) {
                assert!(
                    (0.0..=640.0).contains(&corner[0]) && (0.0..=480.0).contains(&corner[1]),
                    "{label} at {corner:?}"
                );
            }
            let xs = glyphs.iter().flat_map(|q| q.corners.map(|c| c[0]));
            xs.fold((f32::MAX, f32::MIN), |(lo, hi), x| (lo.min(x), hi.max(x)))
        };
        let player = only(&results, "PLAYER_DATA_1");
        let car = only(&results, "Car_Data_1");
        let row = |name: &str| Row {
            rank: 1,
            name: name.to_string(),
            car: "Mustang GT".into(),
            ticks: 4000 * 70,
            points: None,
            local: true,
            racer: 0,
        };
        let placeholder = results.objects[player].text.trim_end().to_string();
        assert_eq!(placeholder, "W".repeat(crate::profile_name::RACE_MAX));
        let (_, column) = on_canvas(
            &quads(
                &results,
                &results_changes(&[row(&placeholder)], &strings),
                &fonts,
                &strings,
            ),
            player,
            "the placeholder",
        );
        // The reward's name is printed (`0x4A4240`'s `0x537B80`, `%s`), so
        // cut at its buffer (`Sb`) less the NUL: 26 characters, a race
        // name's 15 whole.
        let name_object = &reward.objects[only(&reward, "PLAYER_NAME")];
        assert_eq!(name_object.buffer, 27);
        for name in [
            shown(Some("Player"), &strings),
            shown(Some("ABCDEFGHIJKLMNO"), &strings),
            shown(None, &strings),
        ] {
            let name = race(&name);
            let changes = results_changes(&[row(name)], &strings);
            assert_eq!(
                changes.by_hash[&feng_hash("PLAYER_DATA_1")].text.as_deref(),
                Some(name)
            );
            assert_eq!(
                crate::feng::printed(Some(&results.objects[player]), name),
                name
            );
            let drawn = quads(&results, &changes, &fonts, &strings);
            let (_, right) = on_canvas(&drawn, player, name);
            let (car_left, _) = on_canvas(&drawn, car, "the car");
            assert!(
                right <= column && right < car_left,
                "{name}: {right} {column} {car_left}"
            );
            let changes = reward_changes(name, 300, 200);
            assert_eq!(
                changes.by_hash[&feng_hash("PLAYER_NAME")].text.as_deref(),
                Some(name)
            );
            assert_eq!(crate::feng::printed(Some(name_object), name), name);
            on_canvas(
                &quads(&reward, &changes, &fonts, &strings),
                only(&reward, "PLAYER_NAME"),
                name,
            );
        }
        assert_eq!(
            reward.objects[only(&reward, "PLAYER_NAME")].text.trim_end(),
            "Little Timmy"
        );
    }

    #[test]
    fn the_times_behind_are_the_first_s() {
        let strings = Strings::from_pairs(&[
            (TIME_BEHIND_KEY, "Time Behind"),
            (crate::race_hud::UNSET_TIME_KEY, "--:--.--"),
        ]);
        let row = |rank, ticks, points| Row {
            rank,
            ticks,
            points,
            ..Row::default()
        };
        let rows = [
            row(1, 4_000 * 33, None),
            row(2, 4_000 * 33 + 640, None),
            row(3, 4_000 * 95, None),
            // A Lap KO's knocked out: no time, so less than the first's.
            row(4, 0, None),
        ];
        let mut changes = results_changes(&rows, &strings);
        let text = |changes: &Changes, name: &str| {
            changes
                .by_hash
                .get(&feng_hash(name))
                .and_then(|object| object.text.clone())
        };
        assert_eq!(text(&changes, "HEADER_TEXT_3"), None);
        assert_eq!(
            text(&changes, "Time_Data_1"),
            Some(crate::race_hud::time_text(4_000 * 33, 0))
        );
        behind_changes(&mut changes, &rows, &strings);
        assert_eq!(
            text(&changes, "HEADER_TEXT_3").as_deref(),
            Some("Time Behind")
        );
        assert_eq!(text(&changes, "Time_Data_1").as_deref(), Some("--:--.--"));
        let behind = |n: &str| text(&changes, n).unwrap();
        assert_eq!(behind("Time_Data_2"), crate::race_hud::time_text(640, 2));
        assert!(
            behind("Time_Data_2").starts_with('+'),
            "{:?}",
            behind("Time_Data_2")
        );
        assert!(
            behind("Time_Data_3").contains("1:02"),
            "{:?}",
            behind("Time_Data_3")
        );
        assert!(
            behind("Time_Data_4").starts_with('-'),
            "{:?}",
            behind("Time_Data_4")
        );
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// the results with the player highlighted among others, the reward
    /// and the post-race menu draw differently only where the rest moves
    /// or hides as the PC's and the code does not show. The online
    /// countdown and line rest hidden with no change of theirs; the Race
    /// Stats prompt draws by its `SHOW` and not without it.
    #[test]
    fn the_screens_draw_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let mut failures = Vec::new();
        let rows = (0..4)
            .map(|k| Row {
                rank: k + 1,
                name: format!("Racer {k}"),
                car: "Mustang GT".into(),
                ticks: 4_000 + i64::from(k) * 100,
                points: None,
                local: k == 1,
                racer: k as usize,
            })
            .collect::<Vec<_>>();
        let results = package(BUNDLE, RESULTS).expect(RESULTS);
        let changes = results_changes(&rows, &strings);
        failures.extend(unexplained(&results, &changes, &fonts, &strings, &[]));
        let drawn = crate::feng::quads(&results, &changes, &fonts, &strings);
        for name in ["OL_COUNTDOWN_TIMER", "ONLINE_DATA_01"] {
            let at = results.named(name)[0];
            assert!(!changes.by_hash.contains_key(&feng_hash(name)), "{name}");
            assert!(!drawn.iter().any(|quad| quad.object == at), "{name}");
        }
        // The Race Stats prompt, its `INIT` at `HIDE`, drawn by the `SHOW`
        // `0x4E9640` runs: "Race Stats" lit as it was before the rest.
        let restart = results.named("RESTART")[0];
        let lit = |drawn: &[crate::feng::Quad]| {
            drawn
                .iter()
                .filter(|quad| quad.object == restart && quad.colours[0][3] > 0)
                .count()
        };
        assert_eq!(
            changes.by_hash[&feng_hash("RESTART")].text.as_deref(),
            Some("Race Stats")
        );
        assert_eq!(lit(&drawn), "Race Stats".len());
        let mut unshown = changes.clone();
        unshown.object("GROUP_BUTTON1").script = None;
        assert_eq!(
            lit(&crate::feng::quads(&results, &unshown, &fonts, &strings)),
            0
        );
        // The check sees a text the code fills and the rest hides: the
        // prompt without its `SHOW`.
        let flagged = unexplained(&results, &unshown, &fonts, &strings, &[]);
        assert_eq!(flagged.len(), 1, "{flagged:#?}");
        assert!(flagged[0].ends_with("filled by the code"), "{flagged:#?}");
        // The player's row's box by its `HIGHLIGHT`; the others'
        // `UNHIGHLIGHT` is alpha 0.
        for n in 1..=4 {
            let at = results.named(&format!("High_Light_{n}"))[0];
            assert_eq!(
                drawn
                    .iter()
                    .any(|quad| results.objects[at].children.contains(&quad.object)),
                n == 2,
                "High_Light_{n}"
            );
        }
        let reward = package(BUNDLE, REWARD).expect(REWARD);
        failures.extend(unexplained(
            &reward,
            &reward_changes("Player", 300, 2_000),
            &fonts,
            &strings,
            &[],
        ));
        let menu = package(BUNDLE, MENU).expect(MENU);
        let full = rows_of_every_kind();
        for selected in [0, 2] {
            let changes = menu_changes(
                &menu,
                &full,
                selected,
                slide_target(&menu, selected),
                300.0,
                &strings,
            );
            failures.extend(unexplained(&menu, &changes, &fonts, &strings, &[]));
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    fn rows_of_every_kind() -> Menu {
        rows(&Gate {
            session: CAREER_SESSION,
            next_race: true,
            world_map: true,
            recorder: true,
            recorded: 1,
        })
    }

    /// A tournament's round (`0x4F3EA0`): its results and standings in the
    /// results' place, ACCEPT on and BACK back on both, then the reward or
    /// the menu, whose BACK is the standings again.
    #[test]
    fn the_tournament_pages_stand_in_for_the_results() {
        let mut pages = Pages::new(true).with_tournament(true);
        assert_eq!(pages.page, Page::TournResults);
        assert_eq!(pages.package(), TOURN_RESULTS);
        assert_eq!(pages.press(Press::Back), None);
        assert_eq!(pages.page, Page::TournResults);
        assert_eq!(pages.press(Press::Stats), None);
        assert_eq!(pages.page, Page::TournResults, "no Race Stats here");
        pages.press(Press::Accept);
        assert_eq!(pages.package(), TOURN_STANDINGS);
        pages.press(Press::Back);
        assert_eq!(pages.page, Page::TournResults);
        pages.press(Press::Accept);
        pages.press(Press::Accept);
        assert_eq!(pages.page, Page::Reward);
        pages.press(Press::Back);
        assert_eq!(pages.page, Page::TournStandings);
        let mut unpaid = Pages::new(false).with_tournament(true);
        unpaid.press(Press::Accept);
        unpaid.press(Press::Accept);
        assert_eq!(unpaid.page, Page::Menu(0));
        unpaid.press(Press::Back);
        assert_eq!(unpaid.page, Page::TournStandings);
        assert_eq!(Pages::new(false).with_tournament(false).page, Page::Results);
    }

    /// `0x4C07A0` with `0x4A4730`: most points first, a tie in roster order
    /// (the player first among equals).
    #[test]
    fn the_standings_are_by_points_a_tie_in_roster_order() {
        assert_eq!(standings_order(&[10, 14, 10, 8]), vec![1, 0, 2, 3]);
        assert_eq!(standings_order(&[6, 6, 6]), vec![0, 1, 2]);
        assert_eq!(round_points(1), 8);
        assert_eq!(round_points(6), 1);
        assert_eq!(round_points(7), 0);
        assert_eq!(round_points(0), 0);
    }

    /// `0x513FE0`'s rounds' branch (R3's `max_min` vector, 3 over 2 is 50):
    /// the most points over the next most, a second racer's equal counted;
    /// 100 with nothing below; through key 6's tiers for a U.R.L. event.
    #[test]
    fn a_tournaments_reputation_is_its_points_spread() {
        assert_eq!(spread_score(&[3, 2]), 50.0);
        assert_eq!(spread_score(&[2, 3]), 50.0);
        assert_eq!(spread_score(&[8, 8, 4]), 0.0);
        assert_eq!(spread_score(&[5, 0, 0]), 100.0);
        // 22 over 18: 22.2, past key 6's 5.
        assert_eq!(tournament_reputation(2, false, 0, &[22, 18, 14]), 300);
        // 21 over 20: 5 less a hair in f32 (`0x512B50` compares the spill).
        let score = spread_score(&[21, 20]);
        assert!((score - 5.0).abs() < 1e-4);
        assert_eq!(
            tournament_reputation(2, false, 0, &[21, 20]),
            if score >= 5.0 { 300 } else { 200 }
        );
        assert_eq!(tournament_reputation(2, false, 0, &[8, 8]), 0);
    }

    /// The two packages hold what the pages write; the standings' rows by
    /// points with their place in the list, the results' points by place.
    #[test]
    fn the_tournament_pages_fill_their_packages() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        let (Some(results), Some(standings), Some((_, strings))) = (
            package(BUNDLE, TOURN_RESULTS),
            package(BUNDLE, TOURN_STANDINGS),
            fonts_and_strings(),
        ) else {
            return;
        };
        let has = |p: &Package, name: &str| p.objects.iter().any(|o| o.hash == feng_hash(name));
        for n in 1..=ROWS {
            for name in [
                "RANKING_DATA_",
                "PLAYER_DATA_",
                "Car_Data_",
                "PLAYER_POINT_DATA_",
            ] {
                assert!(has(&results, &format!("{name}{n}")), "{name}{n}");
                assert!(has(&standings, &format!("{name}{n}")), "{name}{n}");
            }
            assert!(has(&results, &format!("Time_Data_{n}")));
            assert!(!has(&standings, &format!("Time_Data_{n}")));
        }
        assert!(has(&standings, "NEXT"));
        assert_eq!(strings.get(NEXT_RACE_KEY), Some("Next Race"));
        let rows: Vec<Row> = (0..3)
            .map(|k| Row {
                rank: k as u32 + 1,
                name: format!("Racer {k}"),
                car: "Mustang GT".into(),
                ticks: 4_000,
                points: None,
                local: k == 1,
                racer: [2, 0, 1][k],
            })
            .collect();
        let text = |changes: &Changes, name: &str| {
            changes
                .by_hash
                .get(&feng_hash(name))
                .and_then(|c| c.text.clone())
        };
        let round = tourn_results_changes(&rows);
        assert_eq!(text(&round, "PLAYER_POINT_DATA_1").as_deref(), Some("8"));
        assert_eq!(text(&round, "PLAYER_POINT_DATA_3").as_deref(), Some("4"));
        // Racer 0 on 14, racer 1 on 16, racer 2 on 14: 1, then 0 and 2.
        let table = standings_changes(&rows, &[14, 16, 14], true, &strings);
        assert_eq!(text(&table, "PLAYER_DATA_1").as_deref(), Some("Racer 2"));
        assert_eq!(text(&table, "PLAYER_DATA_2").as_deref(), Some("Racer 1"));
        assert_eq!(text(&table, "RANKING_DATA_2").as_deref(), Some("2"));
        assert_eq!(text(&table, "PLAYER_POINT_DATA_1").as_deref(), Some("16"));
        assert_eq!(text(&table, "PLAYER_POINT_DATA_3").as_deref(), Some("14"));
        assert_eq!(text(&table, "NEXT").as_deref(), Some("Next Race"));
        assert_eq!(
            table.by_hash[&feng_hash("High_Light_2")].script,
            Some((feng_hash("HIGHLIGHT"), 1_000.0))
        );
        let last = standings_changes(&rows, &[14, 16, 14], false, &strings);
        assert_eq!(text(&last, "NEXT"), None);
    }
}
