//! The unique parts' task (`tools/research-uniques/UNIQUES.md`): eight
//! generic rows, kind 2, pay a part for the stage's outruns won.
//!
//! **The original's**:
//! - **The offer**: an outrun's win counts (`0x541320`) and at the row's
//!   count exactly its `SMS_UNIQUE_*` is sent (`0x533A90`,
//!   `sms_dispatch`). The row's zone, a type-13 trigger of the free roam's
//!   path file, stands while the stage's outruns won reach the count and
//!   the row is not complete (`0x527970` kind 2); there
//!   `UI_EngageEventDialog` shows `ENGAGE_VISUAL_GENERIC_%d_BODY` (1 to 5)
//!   or `ENGAGE_PERF_GENERIC_%d_BODY` (1 to 3) with the row's time, under
//!   "Unique Parts" (`0x515160`, `0x515250`). Accept starts the timed task
//!   (`0x541120`, `0x533BE0`), as a magazine's.
//! - **The shop** (`0x54CAF0` from the shop door's Accept, `0x499470`): a
//!   task's row whose resource (`+0xC`) is the entered shop's hash (`+0x38`)
//!   sets the task's state 4, and `0x528560` then opens the dummy
//!   `THE_UNIQUES_SHOP`'s screen, `UI_ChooseUniquePart.fng`, in the entered
//!   shop's room. Nothing else is tested: an expired task's row turns its
//!   shop too.
//! - **The choice** (`0x561720`, `objective_task::choice_event`): a part
//!   fitted free (tier 4, `0x514280`) and owned (`0x503D50`), or a
//!   performance flag set (`0x521430`, `car_upgrades::unique_bonuses`), the
//!   row complete and kind 8 or 9 queued; a skip, confirmed, completes the
//!   row with nothing.

use crate::career_race::KeyZone;
use crate::objective_task::{state, Task};
use crate::sms_data::{GenericRow, MessageData};

/// `+6`: the count the unique rows wait on, the stage's outruns won.
pub const OUTRUN_COUNT: i8 = 2;

/// A unique row: kind 2, a visual (1) or performance (2) reward.
pub fn is_unique(row: &GenericRow) -> bool {
    row.kind == OUTRUN_COUNT && matches!(row.kind14, 1 | 2)
}

/// The row's offer stands (`0x527970` kind 2): its stage, the stage's
/// outruns won at its count or past it, not complete.
pub fn offered(row: &GenericRow, stage: i32, outruns: u32, done: &dyn Fn(u32) -> bool) -> bool {
    is_unique(row)
        && i32::from(row.stage) == stage
        && row.threshold >= 0
        && row.threshold as u32 <= outruns
        && !done(row.hash)
}

/// The unique row whose meeting zone holds `point`.
pub fn meeting<Z: KeyZone>(
    data: &MessageData,
    stage: i32,
    outruns: u32,
    done: &dyn Fn(u32) -> bool,
    zones: &[Z],
    point: [f32; 2],
) -> Option<usize> {
    data.generic
        .iter()
        .find(|row| {
            offered(row, stage, outruns, done)
                && zones
                    .iter()
                    .any(|zone| zone.name_hash() == row.zone_hash && zone.holds(point))
        })
        .map(|row| row.index)
}

/// The offer's body and subject (`0x515160`, `0x515250`): the body's `%s`
/// the row's time, as a magazine's (`0x577240`, flags 0).
pub fn offer_text(
    row: &GenericRow,
    draw: u32,
    strings: &crate::language::Strings,
) -> (String, String) {
    let draws = crate::reward_choices::generic_text_draws(row.kind14).max(1);
    let (body, subject) = crate::reward_choices::generic_text_keys(row.kind14, draw % draws);
    let fallback = strings.get(crate::magazine_task::FALLBACK).unwrap_or("");
    let time = crate::race_hud::time_text((f64::from(row.seconds) * 4000.0 + 0.5) as i64, 0);
    (
        strings
            .get(body)
            .unwrap_or(fallback)
            .replacen("%s", &time, 1),
        subject
            .and_then(|key| strings.get(key))
            .unwrap_or(fallback)
            .to_string(),
    )
}

/// `0x54CAF0`: a row held whose resource is the entered shop's hash sets
/// state 4 (the choice screen, `0x528560`).
pub fn shop_enter(task: &mut Task, row: &GenericRow, shop_hash: u32) -> bool {
    if task.row != Some(row.index) || row.resource_hash != shop_hash {
        return false;
    }
    task.state = state::REWARD;
    true
}

/// The car's bonus words as `0x533D20` reads them (`+0x2F4`): 1 for each
/// unique performance index fitted.
pub fn bonus_words(unique: &[u8]) -> [u32; 10] {
    let mut words = [0u32; 10];
    for &i in unique {
        if let Some(word) = words.get_mut(usize::from(i)) {
            *word = 1;
        }
    }
    words
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";
    const PATHS: &str = "../nfsu2/TRACKS/ROUTESL4RA/PathsFreeRoam.bin";

    fn data() -> Option<MessageData> {
        MessageData::parse(&std::fs::read(GLOBALB).ok()?)
    }

    fn row<'a>(data: &'a MessageData, name: &str) -> &'a GenericRow {
        data.generic.iter().find(|r| r.name == name).unwrap()
    }

    #[test]
    fn the_eight_rows_and_their_offer() {
        let Some(data) = data() else {
            return;
        };
        let unique: Vec<&str> = data
            .generic
            .iter()
            .filter(|r| is_unique(r))
            .map(|r| r.name.as_str())
            .collect();
        assert_eq!(unique.len(), 8, "{unique:?}");
        let perf = row(&data, "STAGE_3_PERF_1");
        assert_eq!(
            (perf.threshold, perf.resource_hash, perf.seconds),
            (3, 0x4E79_CD0A, 150)
        );
        let never = |_: u32| false;
        assert!(offered(perf, 3, 3, &never));
        assert!(offered(perf, 3, 5, &never));
        assert!(!offered(perf, 3, 2, &never));
        assert!(!offered(perf, 2, 3, &never));
        assert!(!offered(perf, 3, 3, &|hash| hash == perf.hash));
        // Its zone, a type-13 trigger at (-1055, 1878).
        let Ok(paths) = std::fs::read(PATHS) else {
            return;
        };
        let zones = crate::shops::parse_zones(&paths);
        let zone = zones
            .iter()
            .find(|z| z.name_hash == perf.zone_hash)
            .unwrap();
        let point = zone.centre;
        assert!((point[0] + 1055.0).abs() < 2.0 && (point[1] - 1878.0).abs() < 2.0);
        assert_eq!(
            meeting(&data, 3, 3, &never, &zones, point),
            Some(perf.index)
        );
        assert_eq!(meeting(&data, 3, 2, &never, &zones, point), None);
    }

    #[test]
    fn the_shop_turns_on_the_task_s_row_alone() {
        let Some(data) = data() else {
            return;
        };
        let perf = row(&data, "STAGE_3_PERF_1");
        let vinyls = row(&data, "STAGE_4_VISUAL_4");
        let mut task = Task {
            row: Some(perf.index),
            state: state::RUNNING,
            ..Task::default()
        };
        assert!(!shop_enter(&mut task, perf, 0x2033_AE7C), "the body shop");
        assert_eq!(task.state, state::RUNNING);
        assert!(shop_enter(&mut task, perf, 0x4E79_CD0A));
        assert_eq!(task.state, state::REWARD);
        // An expired task's row turns its shop all the same.
        let mut expired = Task {
            row: Some(vinyls.index),
            state: state::EXPIRED,
            failed: 1,
            ..Task::default()
        };
        assert!(shop_enter(&mut expired, vinyls, 0xCB1B_31D5));
        assert!(!shop_enter(&mut Task::default(), vinyls, 0xCB1B_31D5));
        // A performance index fitted is not offered again.
        assert_eq!(bonus_words(&[3, 12]), [0, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn the_offer_says_unique_parts() {
        let Some(data) = data() else {
            return;
        };
        let (body, subject) = crate::reward_choices::generic_text_keys(2, 0);
        assert_eq!(
            body,
            crate::car_parts_db::bstring_hash("ENGAGE_PERF_GENERIC_1_BODY")
        );
        assert_eq!(subject, Some(0xA517_FD7A));
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let (body, subject) = offer_text(row(&data, "STAGE_3_PERF_1"), 4, &strings);
        assert!(!body.is_empty() && !body.contains("%s"), "{body}");
        assert!(subject.contains("Unique"), "{subject}");
    }
}
