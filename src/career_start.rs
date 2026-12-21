//! A new career from a chosen spot (a design ruling of 2026-10-10;
//! ours, for testing): D-Day, the original's new game, or the start of a
//! later stage, the career as if everything before it had been played.
//!
//! A spot past D-Day is the history the replay already takes
//! (`career_progress::Career::replay`): D-Day's two events, then each
//! earlier stage's requirements (`career_progress::required`: stage 1's
//! five races, then each stage's end race and its mandatory shoots and
//! covers). What the original's data pays for that history is in the bank;
//! the rest of a stage's races were not run, so no reputation is counted.
//!
//! - **The bank**: the original's start (`0x532830` stores `0x576090`, the
//!   two words `0x86512C` and `0x865130`: `.bss`, set only by `0x5760A0`
//!   from `0x579CB0`'s unlock rewards, 0 otherwise), each race's win
//!   (`+0x30`, `0x541420`), each shoot's reward at the rating that opens it
//!   (its threshold, `0x541210`) and each sponsor's signing (`+0x0C`,
//!   `0x532CF0`).
//! - **The sponsors**: each earlier stage from 2, the first the stage
//!   offers (`+0x08`), the one whose cutoff any average reaches (0 in the
//!   shipped data). Each opens a garage slot (`career_garage`).
//! - **The reputation**: none (0 at each stage), so a stage's sponsor
//!   offers are those of cutoff 0.
//! - **The garage**: one stock car, the one in use; D-Day has none, its
//!   first comes from the lot.
//! - **The shops seen**: the car lot and the crib D-Day delivers to, whose
//!   first-visit movies D-Day played; none for D-Day.
//! - **The Finale**: stage 5 with its shoots and covers done, its sponsor
//!   signed and the final race's prerequisite won, so the list holds the
//!   final race alone (`career::rebuild`).

use crate::career::{Catalogue, FINAL_EVENT};
use crate::career_progress::required;
use crate::career_shoots::Shoot;
use crate::savegame::{CarSave, SaveGame};

/// Where a new career starts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    DDay,
    /// The start of stage 1 to 5.
    Stage(i32),
    /// Stage 5 before the final race.
    Finale,
}

/// The Developer's choices, in order (`pause_menu::Key::CareerStart`).
pub const LABELS: [&str; 7] = [
    "D-Day", "Stage 1", "Stage 2", "Stage 3", "Stage 4", "Stage 5", "Finale",
];

/// The career's bank at its start: `0x576090`'s two words, zero but for
/// `0x5760A0`'s unlock rewards.
pub const START_BANK: u32 = 0;

/// D-Day's delivery shops (N45): `CC_CAR_LOT_1` and `CRIB_1`.
pub const DDAY_SHOPS: [u32; 2] = [0xEC17_E618, 0x5544_6B8F];

impl Spot {
    /// The choice's spot, D-Day for anything out of range.
    pub fn from_choice(value: f32) -> Spot {
        match value.round() as i32 {
            stage @ 1..=5 => Spot::Stage(stage),
            6 => Spot::Finale,
            _ => Spot::DDay,
        }
    }

    /// The career's stage there.
    pub fn stage(self) -> i32 {
        match self {
            Spot::DDay => 0,
            Spot::Stage(stage) => stage,
            Spot::Finale => 5,
        }
    }

    pub fn label(self) -> &'static str {
        LABELS[match self {
            Spot::DDay => 0,
            Spot::Stage(stage) => stage.clamp(1, 5) as usize,
            Spot::Finale => 6,
        }]
    }
}

/// What the history before a spot did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct History {
    /// The races won and the shoots done, in the order played.
    pub won: Vec<u32>,
    /// The sponsor signed by stage, 0 for none.
    pub sponsors: Vec<u32>,
    /// What it paid, the start included.
    pub bank: u32,
}

/// The first sponsor a stage offers whose cutoff an average of 0 reaches
/// (`0x500670`'s comparison), 0 for none.
fn first_sponsor(cat: &Catalogue, stage: i32) -> (u32, i32) {
    let Some(config) = cat.stage(stage) else {
        return (0, 0);
    };
    let count = usize::try_from(config.offers.max(0)).unwrap_or(0).min(5);
    config.sponsors[..count]
        .iter()
        .filter_map(|&hash| cat.sponsors.iter().find(|sponsor| sponsor.hash == hash))
        .find(|sponsor| crate::career_sponsor::cutoff_passes(sponsor.cutoff, 0.0))
        .map_or((0, 0), |sponsor| (sponsor.hash, i32::from(sponsor.signing)))
}

/// The history before `spot`: what was won and done, the sponsors and the
/// bank. `factors` are the stages' reward factors
/// (`car_rating::stage_factors`).
pub fn history(cat: &Catalogue, shoots: &[Shoot], factors: &[i16], spot: Spot) -> History {
    let mut out = History {
        bank: START_BANK,
        ..History::default()
    };
    if spot == Spot::DDay {
        return out;
    }
    let mut cash: i64 = i64::from(START_BANK);
    let mut take = |hash: u32, out: &mut History| {
        if out.won.contains(&hash) {
            return;
        }
        out.won.push(hash);
        if let Some(event) = cat.event_by_hash(hash) {
            cash += i64::from(event.cash.max(0));
        } else if let Some(shoot) = shoots.iter().find(|shoot| shoot.hash == hash) {
            let factor = factors.get(usize::from(shoot.stage)).copied().unwrap_or(0);
            let reward =
                crate::car_rating::reward(shoot.threshold, factor, shoot.base_cash, 0).total;
            cash += i64::from(reward.max(0));
        }
    };
    for hash in crate::career_progress::DDAY {
        take(hash, &mut out);
    }
    let stage = spot.stage();
    for played in 1..stage {
        for hash in required(cat, played) {
            take(hash, &mut out);
        }
    }
    if spot == Spot::Finale {
        // Stage 5's requirements but the final race, and its way in.
        for hash in required(cat, 5) {
            if hash != FINAL_EVENT {
                take(hash, &mut out);
            }
        }
        if let Some(way_in) = cat
            .event_by_hash(FINAL_EVENT)
            .map(|event| event.packed)
            .filter(|&hash| cat.event_by_hash(hash).is_some())
        {
            take(way_in, &mut out);
        }
    }
    let signed_to = if spot == Spot::Finale { 5 } else { stage - 1 };
    out.sponsors = vec![0; usize::try_from(signed_to + 1).unwrap_or(0)];
    for at in 2..=signed_to {
        let (hash, signing) = first_sponsor(cat, at);
        out.sponsors[at as usize] = hash;
        cash += i64::from(signing.max(0));
    }
    if out.sponsors.iter().all(|&hash| hash == 0) {
        out.sponsors.clear();
    }
    out.bank = u32::try_from(cash.clamp(0, i64::from(u32::MAX))).unwrap_or(0);
    out
}

/// The shops a career arriving at `stage` has found (ours: the original
/// keeps what was driven past in the save, `0x512FF0`): every shop of an
/// earlier stage; the stage's own are still to find.
pub fn found_before(cat: &Catalogue, stage: i32) -> Vec<u32> {
    cat.shops
        .iter()
        .filter(|shop| i32::from(shop.stage) < stage)
        .map(|shop| shop.hash)
        .collect()
}

/// The career's save at `spot`, `model` its one stock car past D-Day, the
/// profile named `name` (`SaveGame::name`). The Developer's start passes
/// the existing name (ours: canon's Start New Career over a started career
/// makes a new profile and asks again, `0x4AF090`).
pub fn new_career(
    cat: &Catalogue,
    shoots: &[Shoot],
    factors: &[i16],
    spot: Spot,
    model: &str,
    name: Option<String>,
) -> SaveGame {
    let history = history(cat, shoots, factors, spot);
    let dday = spot == Spot::DDay;
    SaveGame {
        bank: Some(history.bank),
        won: history.won,
        sponsors: history.sponsors,
        career_stage: (!dday).then_some(spot.stage()),
        started: Some(!dday),
        garage: if dday {
            Vec::new()
        } else {
            vec![CarSave::stock(model)]
        },
        garage_car: (!dday).then_some(0),
        shops_seen: if dday {
            Vec::new()
        } else {
            DDAY_SHOPS.to_vec()
        },
        shops_found: found_before(cat, spot.stage()),
        name,
        ..SaveGame::default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career_progress::Career;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn setup() -> Option<(Catalogue, Vec<Shoot>, Vec<i16>)> {
        let bytes = std::fs::read(GLOBALB).ok()?;
        Some((
            Catalogue::parse(&bytes)?,
            crate::career_shoots::rows(&bytes),
            crate::car_rating::stage_factors(&bytes)?,
        ))
    }

    /// Each spot's history replays to its stage: D-Day 0, a stage that
    /// stage, the Finale 5; and no further, so the stage's gate still waits.
    #[test]
    fn each_spot_replays_to_its_stage() {
        let Some((cat, shoots, factors)) = setup() else {
            return;
        };
        for (value, stage) in [(0, 0), (1, 1), (2, 2), (3, 3), (4, 4), (5, 5), (6, 5)] {
            let spot = Spot::from_choice(value as f32);
            assert_eq!(spot.stage(), stage);
            assert_eq!(spot.label(), LABELS[value]);
            let history = history(&cat, &shoots, &factors, spot);
            let (career, entries) = Career::replay(&cat, &history.won);
            assert_eq!(career.stage, stage, "{spot:?}");
            assert_eq!(career.held_at(Some(stage)).stage, stage);
            // Every requirement of the stages before it is done.
            for before in 1..stage {
                for hash in required(&cat, before) {
                    assert!(
                        entries.iter().any(|e| e.hash == hash && e.state == 1),
                        "{spot:?} stage {before} {hash:08X}"
                    );
                }
            }
        }
        assert_eq!(Spot::from_choice(9.0), Spot::DDay);
    }

    /// What the history paid, from the original's data: stage 1's five
    /// races at 250, the U.R.L. end races, the shoots at the rating that
    /// opens them (100 a point and 500) and the first sponsor of each stage
    /// signed (STREETGLOW 1275, BRIDE 1775, KENWOOD 5200, KONIG 13000).
    #[test]
    fn the_bank_is_what_the_history_paid() {
        let Some((cat, shoots, factors)) = setup() else {
            return;
        };
        let bank = |value: f32| history(&cat, &shoots, &factors, Spot::from_choice(value)).bank;
        assert_eq!(bank(0.0), START_BANK);
        assert_eq!(bank(1.0), 0);
        assert_eq!(bank(2.0), 1250);
        assert_eq!(bank(3.0), 1250 + 1100 + 600 + 1275);
        assert_eq!(bank(4.0), 8900);
        assert_eq!(bank(5.0), 22100);
        assert_eq!(bank(6.0), 47500);
    }

    /// The sponsors signed before each spot, the first each stage offers,
    /// and the garage slots they open.
    #[test]
    fn the_sponsors_open_the_garage() {
        let Some((cat, shoots, factors)) = setup() else {
            return;
        };
        let signed =
            |value: f32| history(&cat, &shoots, &factors, Spot::from_choice(value)).sponsors;
        let name = |hash: u32| {
            cat.sponsors
                .iter()
                .find(|sponsor| sponsor.hash == hash)
                .map_or("", |sponsor| sponsor.name.as_str())
        };
        assert!(signed(2.0).is_empty());
        let finale = signed(6.0);
        assert_eq!(
            finale.iter().map(|&hash| name(hash)).collect::<Vec<_>>(),
            ["", "", "STREETGLOW", "BRIDE", "KENWOOD", "KONIG"]
        );
        for (value, open) in [(0.0, 1), (2.0, 1), (3.0, 2), (4.0, 3), (5.0, 4), (6.0, 5)] {
            assert_eq!(crate::career_garage::open_slots(&signed(value)), open);
        }
    }

    /// At the Finale the career's list holds the final race alone.
    #[test]
    fn the_finale_lists_the_final_race() {
        let Some((cat, shoots, factors)) = setup() else {
            return;
        };
        let history = history(&cat, &shoots, &factors, Spot::Finale);
        let (career, entries) = Career::replay(&cat, &history.won);
        let mut state = crate::career::State {
            stage: career.stage,
            entries,
            ..crate::career::State::default()
        };
        for (to, block) in state.progress.iter_mut().zip(&career.blocks) {
            *to = block.progress();
        }
        let lists = crate::career::rebuild(&cat, &state, &mut |_| 0);
        let listed: Vec<u32> = lists
            .listed_events()
            .map(|index| cat.events[index].hash)
            .collect();
        assert_eq!(listed, vec![FINAL_EVENT]);
    }

    /// The save a spot writes: D-Day a new game (nothing won, no garage,
    /// the opening to play, the bank 0); a stage its history, one stock car
    /// in use, D-Day's shops seen; either survives the file.
    #[test]
    fn a_spot_writes_its_save() {
        let Some((cat, shoots, factors)) = setup() else {
            return;
        };
        let dday = new_career(&cat, &shoots, &factors, Spot::DDay, "MIATA", None);
        assert_eq!(dday.started, Some(false));
        assert_eq!(dday.name, None);
        assert_eq!(dday.bank, Some(START_BANK));
        assert!(dday.won.is_empty() && dday.garage.is_empty() && dday.career_stage.is_none());
        assert!(dday.cars.is_empty() && dday.current.is_none());
        let stage = new_career(
            &cat,
            &shoots,
            &factors,
            Spot::Stage(3),
            "MIATA",
            Some("Player".to_string()),
        );
        assert_eq!(stage.started, Some(true));
        // The name carried, and written on the line after the version.
        assert_eq!(stage.name.as_deref(), Some("Player"));
        assert!(crate::savegame::write(&stage).contains("version=2\nname=Player\n"));
        assert_eq!(stage.career_stage, Some(3));
        assert_eq!(stage.garage, vec![CarSave::stock("MIATA")]);
        assert_eq!(stage.garage_in_use().map(|(slot, _)| slot), Some(0));
        assert_eq!(stage.shops_seen, DDAY_SHOPS.to_vec());
        // Found: stages 0 to 2's shops (the lot and the crib, City Core's
        // six, the UC shops), none of stage 3's; D-Day none.
        assert!(dday.shops_found.is_empty());
        let found: Vec<&str> = cat
            .shops
            .iter()
            .filter(|shop| stage.shops_found.contains(&shop.hash))
            .map(|shop| shop.name.as_str())
            .collect();
        assert!(found.contains(&"CC_PERF_SHOP") && found.contains(&"UC_PERF_SHOP"));
        assert!(!found.contains(&"SH_BODYSHOP"), "{found:?}");
        assert_eq!(found.len(), 13, "{found:?}");
        for save in [dday, stage] {
            let (back, refused) = crate::savegame::parse(&crate::savegame::write(&save));
            assert_eq!(refused, 0);
            assert_eq!(back, save);
        }
        // D-Day's shops are the lot and the crib by name.
        assert_eq!(DDAY_SHOPS[0], crate::career::bstring_hash("CC_CAR_LOT_1"));
        assert_eq!(DDAY_SHOPS[1], crate::career::bstring_hash("CRIB_1"));
    }
}
