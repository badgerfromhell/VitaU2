//! D-Day, the career's first night (N45,
//! `tools/research-next/n45_handover_spec.json`): the opening movie, the
//! borrowed 350Z, the car lot's first car, the crib and stage 0's end.
//!
//! Two events carry it, both category 0, type 3 (free roam) and stage 0:
//! `DDAY_EVENT_A` (`0xDD60E402`), delivered at the car lot `CC_CAR_LOT_1`,
//! and `DDAY_EVENT_B` (`0xDD60E403`), delivered at the crib `CRIB_1`. Each
//! names its shop as its one requirement (`+0x38`, kind 4, `0x4FFDE0`);
//! A lends the player its preset (`+0x2C`, `DDAY_PLAYER_CAR`, a 350Z with
//! its own parts), B lends none, so the career's own car drives it.
//!
//! - **The career's entry** (`0x495A30`): B done goes to the crib; a career
//!   not started (`0x86347C`) plays `Scene01` (`0x53D710`); a started one
//!   selects A, or B once A is done (`0x5410E0`), and resumes in the world.
//! - **The movie's end** (`0x54AF80`, mode 6): the same selection, then the
//!   world (`0x5404A0`), then the flag.
//! - **A selection** (`0x5410E0`): the event's first progress record goes to
//!   state 2 and becomes the active event (`+0x8738`).
//! - **A shop entered** (`0x54CAF0`): with an active event, its requirement
//!   met completes it (`0x541420`, which pays D-Day nothing and registers it
//!   in no array, `0x513390`); B's completion clears the active event. Then,
//!   whatever the match, an active A selects B: the selection does not wait
//!   on the requirement.
//! - **The car** (`0x528600`): the pending or the active event's preset, when
//!   one has one; otherwise the career's own car.
//! - **The GPS** (`0x532D80`): to the active event's shop, its zone's own
//!   point (`+0x34`, not the quad's middle); A's is not asked again while
//!   the GPS already runs to it, B's is.
//! - **The first car** (`UI_CareerCarLot`, `0x4F9930`): the stock cars the
//!   career admits (`0x513C50`, `0x4AFF40`), less the region's two
//!   (`0x5022C0`); Accept asks "Do you want this stock %s?" (`0xDA8F3E96`),
//!   and Yes takes the first free career slot (`0x495FD0`) for the stock car
//!   (`0x541540`, `0x5348E0`): no price, nothing traded.
//! - **Stage 0's end**: B done is stage 0's one requirement (N21's gate,
//!   `0x532C60`), and the advance (`0x528320`) takes the career to stage 1;
//!   the three stage-0 races are optional.
//!
//! The first night's tutorial (`0x534290`), whose states 7 and 8 ask the
//! GPS for A, is `career_tutorial`'s.

use crate::career::{bstring_hash, career_container, chunk_in, Catalogue, Event, ShopRow};

/// `DDAY_EVENT_A`, delivered at the car lot.
pub const EVENT_A: u32 = 0xDD60_E402;
/// `DDAY_EVENT_B`, delivered at the crib; stage 0's end.
pub const EVENT_B: u32 = 0xDD60_E403;
/// A requirement's kind that names a shop (`0x4FFDE0`).
pub const SHOP_REQUIREMENT: u8 = 4;

/// Where the career's entry goes (`0x495A30`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// The opening movie, `Scene01` (`0x53D710`).
    Movie,
    /// The crib's screen (`0x537980`, `UI_CareerCrib`).
    Crib,
    /// Free roam, the event selected, resuming where the save left the car
    /// (`0x863484`).
    World { active: u32 },
}

/// `0x495A30`: B done, the crib; a career not started, the movie; else the
/// world with A, or B once A is done.
pub fn entry(started: bool, a_done: bool, b_done: bool) -> Route {
    if b_done {
        Route::Crib
    } else if !started {
        Route::Movie
    } else {
        Route::World {
            active: opening_event(a_done),
        }
    }
}

/// `0x54AF80` and `0x495A30`'s selection: `(A done) + A`.
pub fn opening_event(a_done: bool) -> u32 {
    EVENT_A + u32::from(a_done)
}

/// D-Day's records: each event's progress state (`+6`: 0 none, 1 done, 2
/// selected) and the active event (`+0x8738`), 0 for none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DDay {
    pub a: u8,
    pub b: u8,
    pub active: u32,
}

/// What entering a shop did (`0x54CAF0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Delivery {
    /// The active event's requirement named the shop.
    pub matched: bool,
    /// The event it completed (`0x541420`), if any.
    pub completed: Option<u32>,
    /// The event it selected after (`0x5410E0`), if any.
    pub selected: Option<u32>,
}

/// `0x4FFDE0`: one of the event's shop requirements names the shop.
pub fn requirement_met(event: &Event, shop: &ShopRow) -> bool {
    event
        .requirements
        .iter()
        .any(|req| req.kind == SHOP_REQUIREMENT && req.hash == shop.hash)
}

impl DDay {
    /// The records as a save leaves them: each done when its hash is among
    /// the completed, A or B selected after the opening has played.
    pub fn restore(started: bool, complete: &dyn Fn(u32) -> bool) -> DDay {
        let a_done = complete(EVENT_A);
        let b_done = complete(EVENT_B);
        let mut day = DDay {
            a: u8::from(a_done),
            b: u8::from(b_done),
            active: 0,
        };
        if let Route::World { active } = entry(started, a_done, b_done) {
            day.select(active);
        }
        day
    }

    /// The state of A or B, 0 for another hash.
    pub fn state(&self, hash: u32) -> u8 {
        match hash {
            EVENT_A => self.a,
            EVENT_B => self.b,
            _ => 0,
        }
    }

    fn set(&mut self, hash: u32, state: u8) {
        match hash {
            EVENT_A => self.a = state,
            EVENT_B => self.b = state,
            _ => {}
        }
    }

    /// `0x5410E0`: the event's record to 2 and the event active.
    pub fn select(&mut self, hash: u32) {
        self.active = hash;
        self.set(hash, 2);
    }

    /// `0x54CAF0` for D-Day's events: `shop` entered while `active` (the
    /// catalogue's row of [`Self::active`]) is the active event.
    pub fn deliver(&mut self, active: Option<&Event>, shop: &ShopRow) -> Delivery {
        let mut out = Delivery {
            matched: false,
            completed: None,
            selected: None,
        };
        let Some(event) = active.filter(|event| self.active != 0 && event.hash == self.active)
        else {
            return out;
        };
        if requirement_met(event, shop) {
            out.matched = true;
            out.completed = Some(event.hash);
            self.set(event.hash, 1);
            if event.hash == EVENT_B {
                self.active = 0;
            }
        }
        if self.active == EVENT_A {
            self.select(EVENT_B);
            out.selected = Some(EVENT_B);
        }
        out
    }
}

/// Which car the world builds (`0x528600`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarSource {
    /// An event's preset, by its name's hash (`0x637270`).
    Preset(u32),
    /// The career's own car (`0x503510`).
    Owned,
}

/// `0x528600`: the pending event's preset (`+0x8730`), else the active
/// one's (`+0x8738`), else the career's car.
pub fn car_source(pending: Option<&Event>, active: Option<&Event>) -> CarSource {
    [pending, active]
        .into_iter()
        .flatten()
        .map(|event| event.preset)
        .find(|&preset| preset != 0)
        .map_or(CarSource::Owned, CarSource::Preset)
}

/// `0x532D80`: whether the GPS is asked for `requested`'s shop: only while
/// it is the active event, and for A only when the GPS does not already
/// run to it (`0x529410`).
pub fn gps_request(active: u32, requested: u32, already: bool) -> bool {
    active != 0 && active == requested && (requested == EVENT_B || !already)
}

/// The shop an event's GPS goes to: its first shop requirement's
/// (`0x4FFE20`).
pub fn delivery_shop<'a>(cat: &'a Catalogue, event: &Event) -> Option<&'a ShopRow> {
    let req = event
        .requirements
        .iter()
        .find(|req| req.kind == SHOP_REQUIREMENT)?;
    cat.shops.iter().find(|shop| shop.hash == req.hash)
}

/// A career slot (`0x5162D0(4, ..)`'s records): `+0x7F4` (locked: set by
/// `0x516480`, the first cleared at the career's start and one more for
/// each stage's sponsor signed, `career_garage`) and `+0x7F5` (owned).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub excluded: bool,
    pub owned: bool,
}

/// `0x495FD0`: the first slot neither excluded nor owned, 0 when none is.
pub fn free_slot(slots: &[Slot]) -> usize {
    slots
        .iter()
        .position(|slot| !slot.excluded && !slot.owned)
        .unwrap_or(0)
}

/// `0x495F70`: the slots that count (`+0x78`) and those of them empty
/// (`+0x74`).
pub fn lot_counts(slots: &[Slot]) -> (i32, i32) {
    let counted = slots.iter().filter(|slot| !slot.excluded);
    let total = counted.clone().count() as i32;
    let empty = counted.filter(|slot| !slot.owned).count() as i32;
    (total, empty)
}

/// `0x495F00`: the lot's next mode. From 1, the first: 2 (a first car) while
/// a slot is empty, 3 with one car, 4 with more; 2, 3, 5 and 6 go to 6, the
/// exit, 4 to 5.
pub fn lot_mode(mode: u8, total: i32, empty: i32) -> u8 {
    match mode {
        1 if empty > 0 => 2,
        1 if total == 1 => 3,
        1 if total > 1 => 4,
        2 | 3 | 5 | 6 => 6,
        4 => 5,
        _ => 1,
    }
}

/// `CAREER_SLOT_%d`'s hash (`0x50B990`), the career car of slot `n`.
pub fn career_slot_hash(n: usize) -> u32 {
    bstring_hash(&format!("CAREER_SLOT_{n}"))
}

/// The lot's Accept actions (`0x406415E3`, `0x0C407210`).
pub const ACCEPT_ACTIONS: [u32; 2] = [0x4064_15E3, 0x0C40_7210];
/// "Do you want this stock %s?"
pub const CONFIRM_BODY: u32 = 0xDA8F_3E96;
/// The dialog's Yes and No actions.
pub const YES: u32 = 0xD05F_C3A3;
pub const NO: u32 = 0x34DC_1BCF;
/// Cancel: like No, the lot stays.
pub const CANCEL: u32 = 0x34DC_1BEC;

/// The question an Accept asks (`0x558790`): its body, Yes and No.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Confirm {
    pub body: u32,
    pub yes: u32,
    pub no: u32,
}

/// An Accept on the lot asks only when the screen is ready (`+0x1BC`),
/// which the lot's constructor sets to 1 and nothing clears (`0x4F9A14`,
/// N61b): every lot asks; BACK's `+0x1BF` is 1 too.
pub fn confirm(action: u32, ready: u8) -> Option<Confirm> {
    (ACCEPT_ACTIONS.contains(&action) && ready != 0).then_some(Confirm {
        body: CONFIRM_BODY,
        yes: YES,
        no: NO,
    })
}

/// What Yes leads to after the car is the career's (`0x4ED8A0`, mode 6).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LotExit {
    /// A changed save asks to be saved first (`0x4A3100`, action `0x141`).
    SavePrompt,
    /// The exit's callback, `0x9A3B571D`, to the world.
    World,
}

/// The exit's callback.
pub const WORLD_CALLBACK: u32 = 0x9A3B_571D;
/// The actions that leave the lot for the world (`0x4ED9E0`, `0x5404A0`).
pub const WORLD_EXITS: [u32; 3] = [0x461A_18EE, 0x8867_412D, WORLD_CALLBACK];

/// Yes on the first lot: the slot taken, the car's slot hash (`+0x8740`),
/// the mode after (6) and how it leaves.
pub fn lot_yes(slots: &[Slot], save_changed: bool) -> (usize, u32, u8, LotExit) {
    let slot = free_slot(slots);
    (
        slot,
        career_slot_hash(slot),
        lot_mode(2, 0, 0),
        if save_changed {
            LotExit::SavePrompt
        } else {
            LotExit::World
        },
    )
}

/// The region's two cars the lot never lists (`0x5022C0`), by model index:
/// selector 0's at `0x7F7C48` (the `CORSA` and the `PEUGOT106`), selector
/// 1's at `0x7F7C50` (the `CIVIC` and the `RSX`). Compiled `.data`, read
/// from `SPEED2.EXE` (a test reads them back).
pub const REGION_EXCLUDED: [[u32; 2]; 2] = [[7, 6], [5, 18]];
/// The region's selector: `0x570A30`'s flag (`0x864F24`), whose setter is
/// not read. This install ships neither `PEUGOT106` nor `CORSA`, the two
/// selector 0 leaves out, so it is selector 0's.
pub const REGION_SELECTOR: usize = 0;

/// The career's car unlocks (`0x34A1F`, twelve bytes a row): the car's
/// hash and, per region selector, the event that unlocks it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unlock {
    pub car: u32,
    pub by: [u32; 2],
}

const UNLOCKS_CHUNK: u32 = 0x0003_4A1F;

/// Every row of the first career container's `0x34A1F`.
pub fn unlocks(globalb: &[u8]) -> Vec<Unlock> {
    let Some(container) = career_container(globalb) else {
        return Vec::new();
    };
    let Some((at, size)) = chunk_in(globalb, container, UNLOCKS_CHUNK) else {
        return Vec::new();
    };
    let word = |o: usize| {
        globalb
            .get(o..o + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    };
    (0..size / 12)
        .filter_map(|i| {
            let row = at + 12 * i;
            Some(Unlock {
                car: word(row)?,
                by: [word(row + 4)?, word(row + 8)?],
            })
        })
        .collect()
}

/// `0x513C50`'s test of a car (O8's `car_unlock`): a car with no row is
/// unlocked; one with a row is when its selector's hash names no event, or
/// that event is done.
pub fn car_unlocked(
    unlocks: &[Unlock],
    car_hash: u32,
    selector: usize,
    cat: &Catalogue,
    complete: &dyn Fn(u32) -> bool,
) -> bool {
    let Some(row) = unlocks.iter().find(|row| row.car == car_hash) else {
        return true;
    };
    let hash = row.by[selector.min(1)];
    cat.event_by_hash(hash)
        .is_none_or(|event| complete(event.hash))
}

/// A stock car the lot may list: its table index (`+0x840`), its folder
/// name and its hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StockCar {
    pub model: u32,
    pub name: String,
    pub hash: u32,
}

/// The lot's cars (`0x4DFAAD`, `0x4AFF40`): of `stock`, in its order, those
/// the career has unlocked and the region has (`0x5022C0`).
pub fn lot_cars<'a>(
    stock: &'a [StockCar],
    unlocks: &[Unlock],
    selector: usize,
    cat: &Catalogue,
    complete: &dyn Fn(u32) -> bool,
) -> Vec<&'a StockCar> {
    let excluded = REGION_EXCLUDED[selector.min(1)];
    stock
        .iter()
        .filter(|car| car_unlocked(unlocks, car.hash, selector, cat, complete))
        .filter(|car| !excluded.contains(&car.model))
        .collect()
}

/// A car preset (`0x30220`, `0x338` bytes, `0x61C3C0`): the model's folder
/// name (`+0x08`), its own name (`+0x28`), the performance packages' level
/// (`+0x48`), a part hash per customisation slot (`+0x4C`, 170) and a byte
/// per performance part (`+0x2F4`, 68).
///
/// `0x637270` fits the level through `0x5A64A0(level, -1)`: every category
/// uninstalled, then each one's packages 1 to the level, aero's included.
/// Only a level of -1 takes the bytes instead (each -1 left, 0 taken off,
/// any other fitted). Every preset in GLOBALB has a level, 0 to 2, so the
/// bytes are never read: D-Day's 350Z, all bytes 0, is level 2, nitrous
/// included.
#[derive(Clone, Debug, PartialEq)]
pub struct Preset {
    pub model: String,
    pub name: String,
    pub hash: u32,
    pub performance_level: i32,
    pub parts: Vec<u32>,
    pub performance: Vec<i8>,
}

const PRESET_CHUNK: u32 = 0x0003_0220;
const PRESET_BYTES: usize = 0x338;
pub const PRESET_SLOTS: usize = 170;
pub const PRESET_PERFORMANCE: usize = 68;

fn c_string(bytes: &[u8]) -> String {
    let stop = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..stop]).into_owned()
}

/// GLOBALB's presets, in the chunk's order.
pub fn presets(globalb: &[u8]) -> Vec<Preset> {
    let Some((body, size)) = crate::ai_opponent_car::find_container(globalb, PRESET_CHUNK) else {
        return Vec::new();
    };
    (0..size / PRESET_BYTES)
        .filter_map(|index| {
            let r = globalb.get(body + index * PRESET_BYTES..body + (index + 1) * PRESET_BYTES)?;
            let name = c_string(&r[0x28..0x48]);
            Some(Preset {
                model: c_string(&r[0x08..0x28]),
                hash: bstring_hash(&name),
                name,
                performance_level: i32::from_le_bytes(r[0x48..0x4C].try_into().ok()?),
                parts: (0..PRESET_SLOTS)
                    .map(|k| u32::from_le_bytes(r[0x4C + 4 * k..0x50 + 4 * k].try_into().unwrap()))
                    .collect(),
                performance: r[0x2F4..0x2F4 + PRESET_PERFORMANCE]
                    .iter()
                    .map(|&b| b as i8)
                    .collect(),
            })
        })
        .collect()
}

/// The preset named by `hash` (`0x637270`).
pub fn preset(globalb: &[u8], hash: u32) -> Option<Preset> {
    presets(globalb)
        .into_iter()
        .find(|preset| preset.hash == hash)
}

/// A preset as the car loader takes a saved car: the Body shop's slots by
/// their car slot (`BodySlot::car_slot`), every other nonzero slot as a
/// customisation part, the performance packages at the preset's level
/// (`0x5A64A0`; aero is the body kit's, `0x6399D0`, after the setup), or its
/// bytes' parts at level -1. It is lent, not owned: the caller never stores
/// it in the save.
pub fn preset_car(preset: &Preset) -> crate::savegame::CarSave {
    use crate::car_body::BodySlot;
    let body_slots: Vec<u32> = BodySlot::ALL.iter().map(|slot| slot.car_slot()).collect();
    let parts = BodySlot::ALL
        .into_iter()
        .filter_map(|slot| {
            let hash = *preset.parts.get(slot.car_slot() as usize)?;
            (hash != 0).then_some((slot, hash))
        })
        .collect();
    let custom = preset
        .parts
        .iter()
        .enumerate()
        .filter(|&(slot, &hash)| hash != 0 && !body_slots.contains(&(slot as u32)))
        .map(|(slot, &hash)| (slot as u16, hash))
        .collect();
    let by_bytes = preset.performance_level == -1;
    let level = preset.performance_level.clamp(0, 3) as u8;
    let perf_parts: Vec<u8> = preset
        .performance
        .iter()
        .enumerate()
        .filter(|&(_, &flag)| by_bytes && flag != 0 && flag != -1)
        .map(|(id, _)| id as u8)
        .collect();
    crate::savegame::CarSave {
        model: preset.model.clone(),
        parts,
        performance: [if by_bytes { 0 } else { level }; crate::savegame::PERFORMANCE_COUNT],
        perf_parts: by_bytes.then_some(perf_parts),
        custom,
        owned: Vec::new(),
        owned_perf: Vec::new(),
        owned_custom: Vec::new(),
        unique_perf: Vec::new(),
        tuning: crate::savegame::NEUTRAL_TUNING,
        brands: Vec::new(),
        spent: 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::career::Entry;
    use crate::spec_json::Json;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read(GLOBALB).ok()
    }

    trait IntBool {
        fn bool_or_int(&self) -> bool;
    }

    impl IntBool for Json {
        fn bool_or_int(&self) -> bool {
            match self {
                Json::Bool(b) => *b,
                other => other.i64() != 0,
            }
        }
    }

    /// The two regions' unlock columns on this install (every region's
    /// cars asked for, 2026-12-03). Selector 1 keeps the CIVIC and
    /// the RSX off its lot and adds the CORSA and the PEUGOT106, which this
    /// install does not ship. Every other car selector 0 unlocks in the same
    /// stage or an earlier one: the MIATA from the start (selector 1 at
    /// S2_URL_2), the CELICA a stage sooner, and the GOLF, IS300, SUPRA and
    /// TIBURON by another U.R.L. event of the same stage. So selector 0 on
    /// this data already holds both regions' cars, each at the earlier
    /// stage; only those four could also come from the other event.
    #[test]
    fn selector_0_holds_both_regions_cars() {
        let Some(bytes) = globalb() else {
            return;
        };
        let cat = Catalogue::parse(&bytes).unwrap();
        let stock = crate::car_suspension::player_car_names(&bytes);
        let stage = |hash: u32| cat.event_by_hash(hash).map(|event| event.stage);
        let mut differ = Vec::new();
        for row in unlocks(&bytes) {
            let (model, name) = stock
                .iter()
                .find(|(_, name)| bstring_hash(name) == row.car)
                .unwrap();
            if row.by[0] != row.by[1] {
                differ.push(name.as_str());
            }
            if REGION_EXCLUDED[1].contains(model) {
                continue;
            }
            match (stage(row.by[0]), stage(row.by[1])) {
                (None, _) => {}
                (Some(na), Some(rest)) => assert!(na <= rest, "{name}"),
                (Some(_), None) => panic!("{name}: selector 1 has it sooner"),
            }
        }
        assert_eq!(
            differ,
            ["CELICA", "GOLF", "IS300", "MIATA", "RSX", "SUPRA", "TIBURON"]
        );
        // Selector 1's own two have their records and no files here.
        let cars = std::path::Path::new(GLOBALB)
            .parent()
            .unwrap()
            .join("../CARS");
        for model in REGION_EXCLUDED[0] {
            let (_, name) = stock.iter().find(|(m, _)| *m == model).unwrap();
            assert!(!cars.join(name).exists(), "{name}");
        }
    }

    /// The first night end to end, as the port runs it: the movie, A with
    /// the 350Z, the lot's first car, B to the crib and stage 1.
    #[test]
    fn the_first_night_runs_from_the_movie_to_stage_1() {
        let Some(bytes) = globalb() else {
            return;
        };
        let cat = Catalogue::parse(&bytes).unwrap();
        let mut won: Vec<u32> = Vec::new();
        // A new game: the movie, then A.
        assert_eq!(entry(false, false, false), Route::Movie);
        let mut day = DDay::default();
        day.select(opening_event(won.contains(&EVENT_A)));
        assert_eq!(day.active, EVENT_A);
        let a = cat.event_by_hash(EVENT_A).unwrap();
        let CarSource::Preset(hash) = car_source(None, Some(a)) else {
            panic!("A lends its preset");
        };
        assert_eq!(preset(&bytes, hash).unwrap().model, "350Z");
        assert!(gps_request(day.active, EVENT_A, false));
        // The lot: A done, B selected; the first lot's cars.
        let lot = delivery_shop(&cat, a).unwrap().clone();
        let delivered = day.deliver(Some(a), &lot);
        assert_eq!(delivered.completed, Some(EVENT_A));
        assert_eq!(day.active, EVENT_B);
        won.push(EVENT_A);
        let stock: Vec<StockCar> = crate::car_suspension::player_car_names(&bytes)
            .into_iter()
            .map(|(model, name)| StockCar {
                model,
                hash: bstring_hash(&name),
                name,
            })
            .collect();
        let starters: Vec<&str> = lot_cars(&stock, &unlocks(&bytes), REGION_SELECTOR, &cat, &|h| {
            won.contains(&h)
        })
        .into_iter()
        .map(|car| car.name.as_str())
        .collect();
        assert_eq!(
            starters,
            ["PEUGOT", "FOCUS", "COROLLA", "240SX", "MIATA", "CIVIC"]
        );
        // Yes on the first: slot 0, no price; B drives the career's car.
        let (slot, slot_hash, mode, exit) = lot_yes(&[Slot::default(); 5], false);
        assert_eq!((slot, mode, exit), (0, 6, LotExit::World));
        assert_eq!(slot_hash, career_slot_hash(0));
        let b = cat.event_by_hash(EVENT_B).unwrap();
        assert_eq!(car_source(None, Some(b)), CarSource::Owned);
        assert!(gps_request(day.active, EVENT_B, true));
        // Not the lot again: B waits on the crib.
        assert!(!day.deliver(Some(b), &lot).matched);
        let crib = delivery_shop(&cat, b).unwrap().clone();
        assert_eq!(crib.kind, 0);
        let delivered = day.deliver(Some(b), &crib);
        assert_eq!(delivered.completed, Some(EVENT_B));
        assert_eq!((day.a, day.b, day.active), (1, 1, 0));
        won.push(EVENT_B);
        let (career, _) = crate::career_progress::Career::replay(&cat, &won);
        assert_eq!(career.stage, 1);
        assert_eq!(career.notify, 1);
        // The next start goes to the crib.
        assert_eq!(entry(true, true, true), Route::Crib);
    }

    /// From a save: nothing done and started selects A; A done selects B;
    /// B done selects nothing.
    #[test]
    fn a_save_restores_the_selection() {
        let none = |_: u32| false;
        assert_eq!(DDay::restore(false, &none).active, 0);
        let day = DDay::restore(true, &none);
        assert_eq!((day.a, day.b, day.active), (2, 0, EVENT_A));
        let a = |hash: u32| hash == EVENT_A;
        let day = DDay::restore(true, &a);
        assert_eq!((day.a, day.b, day.active), (1, 2, EVENT_B));
        let both = |hash: u32| hash == EVENT_A || hash == EVENT_B;
        let day = DDay::restore(true, &both);
        assert_eq!((day.a, day.b, day.active), (1, 1, 0));
    }
}
