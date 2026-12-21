//! The photo shoots (N46, `tools/research-next/n46_handover_spec.json`;
//! `tools/research-rewards/MAGAZINE_SHOOTS.md`): the career's objectives
//! (`0x34A16`, `0x40` bytes), each a stage, a rating threshold, its own cash
//! and a zone where the photographer waits. By type (`+0x24`):
//!
//! | Type | Gallery | At the photographer (`0x498E70`, `0x5011A0`) | Opened by |
//! |---|---|---|---|
//! | 1 | magazine | the camera | its task's start (`0x533BE0`) |
//! | 2 | DVD | the camera | the Visual Rating (`0x5331C0`) |
//! | 3 | magazine | the cover at once | its task's start |
//! | 4 | DVD | the cover at once | the Visual Rating |
//!
//! The ten DVDs are mandatory (`+0x35` 1) and with each stage's end race end
//! stages 2 to 5; the twenty magazines are optional, offered by a stage's
//! win count (`magazine_task`). At the zone the engage dialog's Accept
//! (`0x495270`) goes on only with the career's engaged objective set.
//!
//! - **The reward** (`0x541930`, `0x541210`): the rating times the stage's
//!   factor, truncated, plus the row's cash, into the bank; the cover
//!   chosen (`0x837FD8`, the row's `+0x28`); then the row's hash into its
//!   stage's six words (`0x541090`: the first zero or equal) and the
//!   stage's gate (`0x532C60`), **before** the row is complete.
//! - **The completion** (`0x533680`): the first progress record of the
//!   hash becomes type 2, state 1; the keys and the minimap are rebuilt. No
//!   gate runs here, so a shoot that was the stage's last requirement waits
//!   for the next gate, a race won or another reward (`0x541420`,
//!   `0x541090`).
//! - **The cover at once** (types 3 and 4): the reward and the completion at
//!   once, then `UI_MagazineReward`.
//! - **The camera** (types 1 and 2): the camera screen (`UI_ShowCase_Preview`,
//!   `0x4CE770`) pays the reward on entry; its Accept (`0x406415E3`)
//!   completes the row before the save question ("Do you want to save this
//!   DVD?", `0xE9641A65`), whose No completes all the same.

use crate::career::{career_container, chunk_in, Catalogue, Entry};
use crate::career_progress::{Advance, Career};

/// A shoot's type (`+0x24`).
pub const MAGAZINE_CAMERA: u8 = 1;
pub const DVD_CAMERA: u8 = 2;
pub const MAGAZINE_COVER: u8 = 3;
pub const DVD_COVER: u8 = 4;

/// `0x5011A0`: the cover at once, types 3 and 4.
pub fn immediate(kind: u8) -> bool {
    matches!(kind, MAGAZINE_COVER | DVD_COVER)
}

/// The gallery (`0x510D50`, `0x510B80`): 1 the magazines, 2 the DVDs.
pub fn gallery_mode(kind: u8) -> u8 {
    if matches!(kind, MAGAZINE_CAMERA | MAGAZINE_COVER) {
        1
    } else {
        2
    }
}

/// A magazine, types 1 and 3: optional, opened by its task.
pub fn magazine_kind(kind: u8) -> bool {
    gallery_mode(kind) == 1
}

/// `0x501150`: a row's progress `+4` is 2 and `+6` not 1, `progress` the
/// row's (`+4`, `+6`) when it has a record.
pub fn open(hash: u32, progress: &dyn Fn(u32) -> Option<(u8, u8)>) -> bool {
    progress(hash).is_some_and(|(state, complete)| state == 2 && complete != 1)
}
/// The camera's Accept (`0x406415E3`).
pub const CAMERA_ACCEPT: u32 = 0x4064_15E3;
/// "Do you want to save this DVD?" and its Yes and No.
pub const SAVE_QUESTION: u32 = 0xE964_1A65;
pub const SAVE_YES: u32 = 0x1122_3344;
pub const SAVE_NO: u32 = 0x1122_3345;

/// One of the career's objectives (`0x34A16`) as N46 reads it.
#[derive(Clone, Debug, PartialEq)]
pub struct Shoot {
    pub index: usize,
    pub name: String,
    /// `+0x20`.
    pub hash: u32,
    /// `+0x24`: 1 to 4 (the module's table).
    pub kind: u8,
    /// `+0x25`.
    pub stage: u8,
    /// `+0x26`, signed.
    pub base_cash: i16,
    /// `+0x28`: the cover's key (`0x837FD8`) and its title's hash.
    pub cover: u32,
    /// `+0x2C`: the photographer's zone.
    pub zone_hash: u32,
    /// `+0x35`: nonzero when it must be done to leave its stage.
    pub mandatory: u8,
    /// `+0x3C`: the Visual Rating it needs.
    pub threshold: f32,
}

const OBJECTIVES_CHUNK: u32 = 0x0003_4A16;
const ROW_BYTES: usize = 0x40;

/// Every row of the first career container's `0x34A16`.
pub fn rows(globalb: &[u8]) -> Vec<Shoot> {
    let Some((at, size)) =
        career_container(globalb).and_then(|c| chunk_in(globalb, c, OBJECTIVES_CHUNK))
    else {
        return Vec::new();
    };
    let Some(table) = globalb.get(at..at + size) else {
        return Vec::new();
    };
    let u32_at = |row: &[u8], o: usize| u32::from_le_bytes(row[o..o + 4].try_into().unwrap());
    table
        .chunks_exact(ROW_BYTES)
        .enumerate()
        .map(|(index, row)| {
            let stop = row[..0x20].iter().position(|&b| b == 0).unwrap_or(0x20);
            Shoot {
                index,
                name: String::from_utf8_lossy(&row[..stop]).into_owned(),
                hash: u32_at(row, 0x20),
                kind: row[0x24],
                stage: row[0x25],
                base_cash: i16::from_le_bytes([row[0x26], row[0x27]]),
                cover: u32_at(row, 0x28),
                zone_hash: u32_at(row, 0x2C),
                mandatory: row[0x35],
                threshold: f32::from_bits(u32_at(row, 0x3C)),
            }
        })
        .collect()
}

/// The mandatory shoots and covers: the rows of type 2 or 4 a stage needs.
pub fn mandatory(rows: &[Shoot]) -> Vec<&Shoot> {
    rows.iter()
        .filter(|row| matches!(row.kind, DVD_CAMERA | DVD_COVER) && row.mandatory != 0)
        .collect()
}

/// `0x533680`: the first progress record of the hash becomes type 2, state
/// 1; with none, nothing is written. Returns whether one was.
pub fn complete(entries: &mut [Entry], hash: u32) -> bool {
    match entries.iter_mut().find(|entry| entry.hash == hash) {
        Some(entry) => {
            entry.kind = 2;
            entry.state = 1;
            true
        }
        None => false,
    }
}

/// What a shoot's reward did (`0x541930`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rewarded {
    pub reward: crate::car_rating::Reward,
    /// The cover chosen (`0x837FD8`).
    pub cover: u32,
    /// The six words' gate's advance, if it called one (`0x541090`).
    pub advance: Option<Advance>,
}

/// `0x541930`: the reward at `rating` with the career's current stage's
/// `factor`, the cover, and the row into the current stage's six words and
/// gate (`0x5412A6`).
pub fn reward(
    career: &mut Career,
    cat: &Catalogue,
    entries: &[Entry],
    shoot: &Shoot,
    rating: f32,
    factor: i16,
    bank: u32,
) -> Rewarded {
    let reward = crate::car_rating::reward(rating, factor, shoot.base_cash, bank);
    let advance = career.mission_done(cat, entries, shoot.hash);
    Rewarded {
        reward,
        cover: shoot.cover,
        advance,
    }
}

/// A cover taken at once (types 3 and 4, `0x541930` then `0x533680`): the
/// reward and its gate, then the row complete.
pub fn cover(
    career: &mut Career,
    cat: &Catalogue,
    entries: &mut Vec<Entry>,
    shoot: &Shoot,
    rating: f32,
    factor: i16,
    bank: u32,
) -> Rewarded {
    let rewarded = reward(career, cat, entries, shoot, rating, factor, bank);
    complete(entries, shoot.hash);
    rewarded
}

/// What the engage dialog's Accept opens (`0x498E70`): types 3 and 4 the
/// cover at once (`0x541930`, `0x533680`, `UI_MagazineReward`); types 1 and
/// 2 only the camera screen (`0x537980`, `UI_ShowCase_Preview`), which pays
/// on its entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engaged {
    Cover,
    Camera,
}

pub fn engaged(kind: u8) -> Option<Engaged> {
    match kind {
        MAGAZINE_COVER | DVD_COVER => Some(Engaged::Cover),
        MAGAZINE_CAMERA | DVD_CAMERA => Some(Engaged::Camera),
        _ => None,
    }
}

/// Accept on the engage dialog (`0x495270`): it goes on only when the row
/// is there and the career's engaged objective (`+0x8704`, `+0x8710`) is
/// set.
pub fn accept_admitted(present: bool, engaged: bool) -> bool {
    present && engaged
}

/// The shoot whose photographer's zone holds `point`, not yet done: a
/// mandatory DVD the rating's last pass opened (`opened`, its progress row
/// in state 2, `0x5331C0`), or a magazine opened by its task (`opened`,
/// `0x501150` for both); with a task running on `task` (the row's
/// resource, `+0xC`), only the objective it names (`0x532A50`'s task
/// branch, `+0x20`), a DVD as a magazine: a task for a shop leaves no
/// photographer's zone open (`engage_gate`).
///
/// No stage is read: the zone finds its objective by its hash alone
/// (`0x527800` -> `0x4FFFC0`, `+0x2C`) and `0x501150` reads only the
/// progress row, so a magazine opened at one stage and not shot is still
/// offered at a later one, after the final too (stage 6). A DVD's row is
/// opened only on its own stage (`0x5331C0`), and a stage ends only with
/// its DVDs done, so `opened` keeps them to it.
pub fn at_zone<'a, Z: crate::career_race::KeyZone>(
    rows: &'a [Shoot],
    done: &dyn Fn(u32) -> bool,
    opened: &dyn Fn(u32) -> bool,
    task: Option<u32>,
    zones: &[Z],
    point: [f32; 2],
) -> Option<&'a Shoot> {
    rows.iter().find(|row| {
        // A DVD with no task: its progress row in state 2 (`0x501150`), the
        // rating's last pass met (`0x5331C0`); with one, the task's target
        // alone, the row not asked (`0x532A50`'s second branch).
        let offered = if magazine_kind(row.kind) {
            opened(row.hash)
        } else {
            matches!(row.kind, DVD_CAMERA | DVD_COVER)
                && row.mandatory != 0
                && (opened(row.hash) || task == Some(row.hash))
        };
        offered
            && task.is_none_or(|hash| hash == row.hash)
            && !done(row.hash)
            && zones
                .iter()
                .any(|zone| zone.name_hash() == row.zone_hash && zone.holds(point))
    })
}

/// `0x5331C0`'s test of a row against the car's rating.
pub fn rating_opens(row: &Shoot, rating: f32) -> bool {
    rating >= row.threshold
}

/// The blocks a career keeps (`+0x72D8 + 0x104 x stage`): `0x541210`
/// reads none outside 0 to 7.
const STAGE_BLOCKS: usize = 8;

/// The reward's factor (`0x54122A` to `0x54125E`): the career's current
/// stage's block, its config (`+0x100`: the `0x34A18` row of the block's
/// stage, `0x500190` at the career's reset, `0x514400` at a load) `+4`,
/// signed; 0 for a block with no config (`0x54125E`). The table's six rows
/// are stages 0 to 5, so blocks 6 and 7 have none: a shoot paid after the
/// final pays its `+0x26` and nothing for the rating. `factors` are
/// `car_rating::stage_factors`, by row, each row's stage byte its index.
pub fn stage_factor(factors: &[i16], stage: i32) -> i16 {
    usize::try_from(stage)
        .ok()
        .filter(|&at| at < STAGE_BLOCKS)
        .and_then(|at| factors.get(at))
        .copied()
        .unwrap_or(0)
}

/// The camera screen's mode for a DVD (`0x4CE770`): 2.
pub const CAMERA_MODE: u8 = 2;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career_progress::{advance, gate, required};

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn setup() -> Option<(Catalogue, Vec<Shoot>)> {
        let bytes = std::fs::read(GLOBALB).ok()?;
        Some((Catalogue::parse(&bytes)?, rows(&bytes)))
    }

    /// The rows are what stages 2 to 5 require beside their end races (N21).
    #[test]
    fn the_rows_are_the_stages_requirements() {
        let Some((cat, rows)) = setup() else {
            return;
        };
        for stage in 2..=5 {
            let need = required(&cat, stage);
            let shoots: Vec<u32> = mandatory(&rows)
                .iter()
                .filter(|row| i32::from(row.stage) == stage)
                .map(|row| row.hash)
                .collect();
            assert!(!shoots.is_empty());
            for hash in &shoots {
                assert!(need.contains(hash), "stage {stage} {hash:08X}");
            }
            assert_eq!(need.len(), shoots.len() + 1, "stage {stage}");
        }
    }

    /// The photographer's zone of a stage's shoot finds it, and not
    /// another stage's or a done one; the rating opens it at its threshold.
    #[test]
    fn a_shoot_is_found_at_its_zone() {
        let Some((_, rows)) = setup() else {
            return;
        };
        let Ok(paths) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin") else {
            return;
        };
        let zones = crate::shops::parse_zones(&paths);
        let row = rows.iter().find(|row| row.name == "STAGE_2_DVD_1").unwrap();
        let zone = zones
            .iter()
            .find(|zone| zone.name_hash == row.zone_hash)
            .unwrap();
        assert_eq!(zone.kind, 13);
        let point = zone.centre;
        let none = |_: u32| false;
        let met = |hash: u32| hash == row.hash;
        // The rating's pass not met (no row in state 2, `0x501150`): no zone.
        assert!(at_zone(&rows, &none, &none, None, &zones, point).is_none());
        assert_eq!(
            at_zone(&rows, &none, &met, None, &zones, point).map(|r| r.hash),
            Some(row.hash)
        );
        let done = |hash: u32| hash == row.hash;
        assert!(at_zone(&rows, &done, &met, None, &zones, point).is_none());
        // A task naming something else (a shop's resource) closes the DVD's
        // zone too (`0x532A50`); one naming the DVD leaves it, met or not.
        assert!(at_zone(&rows, &none, &met, Some(1), &zones, point).is_none());
        assert_eq!(
            at_zone(&rows, &none, &none, Some(row.hash), &zones, point).map(|r| r.hash),
            Some(row.hash)
        );
        assert!(at_zone(
            &rows,
            &none,
            &met,
            None,
            &zones,
            [point[0] + 50.0, point[1]]
        )
        .is_none());
        // A magazine: found once opened, and with a task only its own.
        let magazine = rows
            .iter()
            .find(|row| row.kind == MAGAZINE_CAMERA && row.stage == 2)
            .unwrap();
        let there = zones
            .iter()
            .find(|zone| zone.name_hash == magazine.zone_hash)
            .unwrap()
            .centre;
        assert!(at_zone(&rows, &none, &none, None, &zones, there)
            .is_none_or(|r| r.hash != magazine.hash));
        let opened = |hash: u32| hash == magazine.hash;
        assert_eq!(
            at_zone(&rows, &none, &opened, Some(magazine.hash), &zones, there).map(|r| r.hash),
            Some(magazine.hash)
        );
        assert!(at_zone(&rows, &none, &opened, Some(1), &zones, there)
            .is_none_or(|r| r.hash != magazine.hash));
        assert!(!rating_opens(row, 0.99));
        assert!(rating_opens(row, 1.0));
    }

    /// The types: 9 of 1, 5 of 2, 11 of 3, 5 of 4; the galleries, the cover
    /// at once and the engage by type; `0x501150`'s opening.
    #[test]
    fn the_types_are_the_tables() {
        let Some((_, rows)) = setup() else {
            return;
        };
        let count = |kind: u8| rows.iter().filter(|row| row.kind == kind).count();
        assert_eq!([count(1), count(2), count(3), count(4)], [9, 5, 11, 5]);
        for row in &rows {
            let show = row.name.contains("SHOW");
            assert_eq!(
                gallery_mode(row.kind),
                if show { 1 } else { 2 },
                "{}",
                row.name
            );
            assert_eq!(magazine_kind(row.kind), row.mandatory == 0, "{}", row.name);
        }
        assert!(immediate(3) && immediate(4) && !immediate(1) && !immediate(2));
        assert_eq!(engaged(1), Some(Engaged::Camera));
        assert_eq!(engaged(2), Some(Engaged::Camera));
        assert_eq!(engaged(3), Some(Engaged::Cover));
        assert_eq!(engaged(4), Some(Engaged::Cover));
        assert!(open(7, &|_| Some((2, 0))));
        assert!(!open(7, &|_| Some((2, 1))));
        assert!(!open(7, &|_| None));
    }

    /// A magazine rewarded on a stage whose mandatory rows are not done
    /// advances nothing and takes a free word; with six other hashes there,
    /// it takes none and the gate still runs (`0x541090`).
    #[test]
    fn a_magazine_takes_a_word_and_never_advances() {
        let Some((cat, rows)) = setup() else {
            return;
        };
        let magazine = rows
            .iter()
            .find(|row| magazine_kind(row.kind) && row.stage == 3)
            .unwrap();
        let mut career = Career::default();
        career.stage = 3;
        assert!(career.mission_done(&cat, &[], magazine.hash).is_none());
        assert!(career.blocks[3].aux.contains(&magazine.hash));
        let mut full = Career::default();
        full.stage = 3;
        full.blocks[3].aux = [1, 2, 3, 4, 5, 6];
        assert!(full.mission_done(&cat, &[], magazine.hash).is_none());
        assert_eq!(full.blocks[3].aux, [1, 2, 3, 4, 5, 6]);
    }

    /// A magazine of an earlier stage rewarded later: `0x541210` hands
    /// `0x541090` the current stage's block (`0x5412A6`), so the hash goes
    /// into stage 3's words, not stage 2's, and stage 3's gate runs: with
    /// every requirement of stage 3 done and its gate not yet called (a
    /// last shoot waiting, N46), the reward advances the career to 4.
    #[test]
    fn an_earlier_magazine_rewarded_runs_the_current_stages_gate() {
        let Some((cat, rows)) = setup() else {
            return;
        };
        let magazine = rows
            .iter()
            .find(|row| magazine_kind(row.kind) && row.stage == 2)
            .unwrap();
        let entries: Vec<Entry> = required(&cat, 3)
            .iter()
            .map(|&hash| Entry {
                hash,
                kind: 0,
                state: 1,
            })
            .collect();
        let mut career = Career {
            stage: 3,
            ..Career::default()
        };
        career.blocks[2].flag = 1;
        let got = reward(&mut career, &cat, &entries, magazine, 1.0, 100, 0);
        assert!(career.blocks[3].aux.contains(&magazine.hash));
        assert!(!career.blocks[2].aux.contains(&magazine.hash));
        assert_eq!(career.blocks[3].flag, 1);
        assert_eq!(got.advance.map(|a| a.stage), Some(4));
        assert_eq!(career.stage, 4);
    }

    /// The rating's pass (`0x5331C0`) at every stage and rating: the
    /// stage's DVDs (types 2 and 4, `+0x25` the career's stage) alone, each
    /// met at its threshold (`+0x3C <= rating`) making its entry once with
    /// the message of its threshold truncated (`0x75BED4`, `0x5299B0`:
    /// trigger 14, `+8` the threshold), never a magazine: the twenty
    /// magazines' thresholds are 0 and nothing reads them. The data: the
    /// DVDs' thresholds 1 to 10 by stage, each one message,
    /// `SMS_DVD_COVER_<n>`.
    #[test]
    fn the_rating_pass_reads_the_stages_dvds_alone() {
        let Ok(bytes) = std::fs::read(GLOBALB) else {
            return;
        };
        let (Some(objectives), Some(data)) = (
            crate::car_rating::Objective::parse(&bytes),
            crate::sms_data::MessageData::parse(&bytes),
        ) else {
            return;
        };
        let rows = rows(&bytes);
        for row in rows.iter().filter(|row| magazine_kind(row.kind)) {
            assert_eq!(row.threshold, 0.0, "{}", row.name);
        }
        let by_stage: Vec<Vec<f32>> = (0..=7u8)
            .map(|stage| {
                mandatory(&rows)
                    .iter()
                    .filter(|row| row.stage == stage)
                    .map(|row| row.threshold)
                    .collect()
            })
            .collect();
        assert_eq!(
            by_stage,
            [
                vec![],
                vec![],
                vec![1.0],
                vec![2.0, 3.0],
                vec![4.0, 5.0, 6.0],
                vec![7.0, 8.0, 9.0, 10.0],
                vec![],
                vec![],
            ]
        );
        for row in mandatory(&rows) {
            let n = row.threshold as i32 as u32;
            let sent: Vec<&str> = data
                .messages
                .iter()
                .filter(|d| d.trigger == 14 && d.parameters[0] == n)
                .map(|d| d.name.as_str())
                .collect();
            assert_eq!(sent, [format!("SMS_DVD_COVER_{n}")], "{}", row.name);
        }
        assert_eq!(data.messages.iter().filter(|d| d.trigger == 14).count(), 10);
        for stage in 0..=7u8 {
            let dvds: Vec<&crate::car_rating::Objective> = objectives
                .iter()
                .filter(|o| matches!(o.kind, DVD_CAMERA | DVD_COVER) && o.stage == stage)
                .collect();
            for tenth in 0..=110 {
                let rating = tenth as f32 / 10.0;
                let pass = crate::car_rating::refresh(&objectives, rating, stage, &[]);
                let gated: Vec<usize> = pass.gates.iter().map(|g| g.index).collect();
                let want: Vec<usize> = dvds.iter().map(|o| o.index).collect();
                assert_eq!(gated, want, "stage {stage} rating {rating}");
                let new: Vec<i32> = pass.gates.iter().filter_map(|g| g.new_entry).collect();
                let met: Vec<i32> = dvds
                    .iter()
                    .filter(|o| o.threshold <= rating)
                    .map(|o| o.threshold as i32)
                    .collect();
                assert_eq!(new, met, "stage {stage} rating {rating}");
                // Its entries made, a pass again sends nothing.
                let again = crate::car_rating::refresh(&objectives, rating, stage, &pass.progress);
                assert!(again.gates.iter().all(|g| g.new_entry.is_none()));
            }
        }
    }

    /// A magazine opened at stage 5 (its task's start, `0x533BE0`) and shot
    /// after the final: its zone found at stage 6 (`0x501150` reads no
    /// stage); paid by block 6, which has no config (`0x500190(6)` finds no
    /// `0x34A18` row), so the factor is 0 (`0x54125E`) and only its `+0x26`
    /// is paid; its hash into block 6's words (`0x541090` stores before its
    /// gate). The gate there reads the null config's `+0x28` (`0x532C74`):
    /// the port runs none (ours), so the career stays at 6.
    #[test]
    fn a_magazine_opened_at_stage_5_is_shot_after_the_final() {
        let Some((cat, rows)) = setup() else {
            return;
        };
        let Ok(bytes) = std::fs::read(GLOBALB) else {
            return;
        };
        let factors = crate::car_rating::stage_factors(&bytes).unwrap();
        assert_eq!(factors.len(), 6);
        assert!((0..=5).all(|stage| cat
            .stage(stage)
            .is_some_and(|c| i32::from(c.stage) == stage)));
        assert!(cat.stage(6).is_none() && cat.stage(7).is_none());
        let by_stage: Vec<i16> = (-1..=8)
            .map(|stage| stage_factor(&factors, stage))
            .collect();
        assert_eq!(by_stage, [0, 0, 0, 100, 100, 100, 100, 0, 0, 0]);
        let magazine = rows
            .iter()
            .rfind(|row| magazine_kind(row.kind) && row.stage == 5)
            .unwrap();
        if let Ok(paths) = std::fs::read("../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin") {
            let zones = crate::shops::parse_zones(&paths);
            let there = zones
                .iter()
                .find(|zone| zone.name_hash == magazine.zone_hash)
                .unwrap()
                .centre;
            let opened = |hash: u32| hash == magazine.hash;
            let none = |_: u32| false;
            assert_eq!(
                at_zone(&rows, &none, &opened, None, &zones, there).map(|r| r.hash),
                Some(magazine.hash)
            );
        }
        let entries = vec![Entry {
            hash: magazine.hash,
            kind: 0,
            state: 2,
        }];
        let mut career = Career {
            stage: 6,
            ..Career::default()
        };
        let got = reward(
            &mut career,
            &cat,
            &entries,
            magazine,
            7.5,
            stage_factor(&factors, 6),
            1000,
        );
        assert_eq!(got.reward.bonus, 0);
        assert_eq!(got.reward.bank, 1500);
        assert!(career.blocks[6].aux.contains(&magazine.hash));
        assert_eq!(career.blocks[6].flag, 0);
        assert_eq!((career.stage, got.advance), (6, None));
        // At stage 5 the same car is paid its rating.
        let mut five = Career {
            stage: 5,
            ..Career::default()
        };
        let got = reward(
            &mut five,
            &cat,
            &entries,
            magazine,
            7.5,
            stage_factor(&factors, 5),
            1000,
        );
        assert_eq!(got.reward.bank, 1000 + 750 + 500);
    }
}
