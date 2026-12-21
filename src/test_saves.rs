//! Test profiles (ours, a request of 2026-12-09): ready-made careers at
//! points a play test starts from, so a test needs no hours of play first.
//! Each is a profile of the Profile Manager's list (`profiles`), its
//! `career.txt` the save's own format (`savegame`), and passes the check a
//! career's load runs (`savegame::check`, item 207).
//!
//! Nothing here is authored: every profile is **played** to its point by
//! the career's own rules, out of `GLOBALB.BUN`'s career tables.
//!
//! - **The races**: D-Day's two events, then, stage by stage, a race the
//!   career's list offers at that moment (`career::rebuild`, the game's
//!   draw), won once each, until the stage has nothing left but its end
//!   race; then the stage's mandatory DVD shoots and covers, then the end
//!   race, and the stage advances as the replay of the races won says
//!   (`career_progress::Career::replay`). Stage 1 has no end race: its five
//!   races are its requirement.
//! - **The cash**: each race's purse, a sponsor's race its sponsor's sum
//!   (`career_race::purse`); each shoot's reward at the rating that opens it
//!   (`car_rating::reward`, as `career_start`); each sponsor's signing.
//! - **The reputation**: each first win by a 2% margin
//!   (`race_results::reputation_of_score`: 200 for a timed race, 0 for a
//!   drift, whose tiers start at 10%).
//! - **The sponsors**: after a stage's race, the first of the popup's rows
//!   (`career_sponsor::popup` and `rows`), signed at once. The stage
//!   block's sponsor is set from it, so the sponsor's races are listed
//!   (`career::quota`'s selectors 6 to 10), as the original's `+0xE8`.
//! - **The car**: one car in garage slot 0, a stock car of the lot as the
//!   career has unlocked it at that point (`career_dday::lot_cars`), not an
//!   SUV, on the card. Past stage 2 the DVD shoots' Visual Rating was met
//!   by an earlier car traded in at the lot for this one (a trade-in
//!   replaces the slot's car whole, `career_garage`).
//! - **The parts**: performance packages bought at a performance shop the
//!   career has reached (found and seen), in the package screen's way
//!   (`main.rs`'s `ShopAnswer::PerfPackage`): only those the shop offers at
//!   that point (`shop_access::CareerShops::package_offered`), each paid at
//!   its unowned parts' prices less the shop's 10% (`bank::package_cost`),
//!   its brands the brand screen's first (`car_upgrades::BrandStep`), every
//!   Street package first, then Pro, then Extreme, while the bank pays.
//! - **The tuning**: presses of LEFT and RIGHT on the dyno's sliders
//!   (`tuning_menu::Widgets::step` over `car_tuning::Tuner`), on the
//!   settings the fitted parts open; what the setup bytes hold is what the
//!   dyno wrote.
//!
//! The profiles are written by an ignored test (a probe):
//!
//! Usage: `TEST_SAVES_DIR=<a folder> cargo
//! +nightly test --release --bin pcdrive -- --ignored write_test_saves
//! --nocapture`, which writes `profiles/<name>/career.txt` and `README.txt`
//! under the folder. No Developer row writes them on the card yet.

use crate::car_tuning::{Setup, Tuner};
use crate::car_upgrades::{Category, Shop, PART_COUNT};
use crate::career::{Catalogue, Entry, Rng, State, FINAL_EVENT};
use crate::career_progress::Career;
use crate::career_shoots::Shoot;
use crate::savegame::{CarSave, SaveGame, TUNING_PROFILES};

/// What the profiles are played from, out of `GLOBALB.BUN` and the card's
/// `CARS` folder.
pub struct Data<'a> {
    globalb: &'a [u8],
    pub cat: Catalogue,
    shoots: Vec<Shoot>,
    factors: Vec<i16>,
    shop: Shop,
    rows: Vec<(u32, [(usize, crate::career_locks::Lane); 3])>,
    groups: Vec<crate::shop_access::Group>,
    cheats: Vec<crate::cheat_flow::Row>,
    unlocks: Vec<crate::career_dday::Unlock>,
    /// The stock cars the lot may list, on the card and not SUVs.
    stock: Vec<crate::career_dday::StockCar>,
}

impl<'a> Data<'a> {
    /// `on_card` says whether a car's folder is on the card.
    pub fn new(globalb: &'a [u8], on_card: &dyn Fn(&str) -> bool) -> Option<Self> {
        let shop = Shop::parse(globalb)?;
        let suv = crate::ai_opponent_car::roster_suv(globalb).unwrap_or_default();
        let stock = crate::car_suspension::player_car_names(globalb)
            .into_iter()
            .filter(|(model, name)| {
                !suv.get(*model as usize).copied().unwrap_or(false) && on_card(name)
            })
            .map(|(model, name)| crate::career_dday::StockCar {
                model,
                hash: crate::career::bstring_hash(&name),
                name,
            })
            .collect();
        Some(Data {
            globalb,
            cat: Catalogue::parse(globalb)?,
            shoots: crate::career_shoots::rows(globalb),
            factors: crate::car_rating::stage_factors(globalb)?,
            groups: crate::shop_access::groups(&shop),
            shop,
            rows: crate::career_locks::price_rows(globalb),
            cheats: crate::cheat_flow::rows(false),
            unlocks: crate::career_dday::unlocks(globalb),
            stock,
        })
    }
}

/// A 2% winning margin (ours: a close win), as `0x5330D0` scores it.
const MARGIN: f32 = 2.0;

/// A career played by the rules, step by step.
#[derive(Clone, Debug)]
pub struct Sim {
    pub won: Vec<u32>,
    pub bank: i64,
    /// By stage.
    pub reputation: Vec<f32>,
    /// The sponsor signed by stage, 0 for none.
    pub sponsors: Vec<u32>,
    /// The last list's events, carried into the next (`save+0x71C8`).
    listed: Vec<usize>,
    rng: Rng,
    /// Each step, for the README and the tests.
    pub log: Vec<String>,
    /// The replay of the races won, kept while they do not change (the
    /// races only ever grow).
    replayed: std::cell::RefCell<Option<(usize, Career, Vec<Entry>)>>,
}

impl Default for Sim {
    fn default() -> Self {
        Sim {
            won: Vec::new(),
            bank: i64::from(crate::career_start::START_BANK),
            reputation: Vec::new(),
            sponsors: Vec::new(),
            listed: Vec::new(),
            rng: Rng::default(),
            log: Vec::new(),
            replayed: Default::default(),
        }
    }
}

/// Where a profile's career stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Point {
    /// A new game: the opening movie next.
    DDay,
    /// The stage with this many of its own races won (not its U.R.L.
    /// races).
    Wins(i32, usize),
    /// The moment the career reached the stage (2 to 5).
    StageStart(i32),
    /// Stage 5 with the final race the one listed.
    Final,
}

impl Sim {
    /// The career the races won make, with the reputation kept.
    pub fn career(&self, data: &Data) -> (Career, Vec<Entry>) {
        let mut held = self.replayed.borrow_mut();
        let (career, entries) = match held.as_ref() {
            Some((count, career, entries)) if *count == self.won.len() => {
                (career.clone(), entries.clone())
            }
            _ => {
                let (career, entries) = Career::replay(&data.cat, &self.won);
                *held = Some((self.won.len(), career.clone(), entries.clone()));
                (career, entries)
            }
        };
        (career.with_reputation(&self.reputation), entries)
    }

    pub fn stage(&self, data: &Data) -> i32 {
        self.career(data).0.stage
    }

    /// The state the list is built from (`main.rs`'s `build_career_view`,
    /// with the stage blocks' sponsors, `+0xE8`).
    fn state(&self, data: &Data) -> State {
        let (career, entries) = self.career(data);
        let mut state = State {
            stage: career.stage,
            entries,
            listed: self.listed.clone(),
            ..State::default()
        };
        for (to, block) in state.progress.iter_mut().zip(&career.blocks) {
            *to = block.progress();
        }
        for (stage, &hash) in self.sponsors.iter().enumerate() {
            if let Some(progress) = state.progress.get_mut(stage) {
                progress.sponsor = data.cat.sponsors.iter().position(|s| s.hash == hash);
            }
        }
        state
    }

    /// The list now, kept as the last list.
    fn list(&mut self, data: &Data) -> Vec<usize> {
        let state = self.state(data);
        let mut rng = self.rng;
        let lists = crate::career::rebuild(&data.cat, &state, &mut |n| rng.draw(n));
        self.rng = rng;
        let mut listed: Vec<usize> = Vec::new();
        for index in lists.listed_events() {
            if !listed.contains(&index) {
                listed.push(index);
            }
        }
        self.listed = lists.listed_events().collect();
        listed
    }

    fn pay(&mut self, amount: i64) {
        self.bank = (self.bank + amount).clamp(0, i64::from(u32::MAX));
    }

    /// D-Day's two events, delivered at the lot and the crib; they pay
    /// nothing (`0x541420`).
    pub fn dday(&mut self) {
        for hash in crate::career_progress::DDAY {
            if !self.won.contains(&hash) {
                self.won.push(hash);
            }
        }
        self.log
            .push("D-Day: the lot's first car and the crib".into());
    }

    /// A race won for the first time: its purse, its reputation, the
    /// sponsor popup after it.
    fn win(&mut self, data: &Data, index: usize) {
        let event = &data.cat.events[index];
        let stage = self.stage(data);
        let signed = crate::career_race::signed_sponsor(&data.cat, &self.sponsors, stage);
        let purse = crate::career_race::purse(event.category, event.cash, signed).max(0);
        self.pay(i64::from(purse));
        let reputation = crate::race_results::reputation_of_score(
            event.category,
            event.suv == 1,
            event.race_type,
            MARGIN,
        );
        let authored = usize::try_from(event.stage).unwrap_or(0);
        if reputation > 0 && !crate::career_progress::DDAY.contains(&event.hash) {
            if self.reputation.len() <= authored {
                self.reputation.resize(authored + 1, 0.0);
            }
            self.reputation[authored] += reputation as f32;
        }
        self.won.push(event.hash);
        self.log.push(format!(
            "stage {stage}: won {} for {purse}, reputation {reputation}",
            event.name
        ));
        self.sponsor_offer(data);
    }

    /// The sponsor popup after a race (`0x4A4610`): its first row signed.
    fn sponsor_offer(&mut self, data: &Data) {
        let (career, _) = self.career(data);
        let stage = career.stage;
        let at = usize::try_from(stage).unwrap_or(0);
        let selected = self.sponsors.get(at).copied().unwrap_or(0);
        let Some(config) = data.cat.stage(stage) else {
            return;
        };
        let wins = career.block(stage).map_or(0, |b| b.progress().wins);
        let average = career
            .block(stage - 1)
            .map_or(0.0, |b| crate::career_sponsor::average(b.total, b.races));
        let flow = crate::career_sponsor::Flow {
            mode: 1,
            multi_round: false,
        };
        if !crate::career_sponsor::popup(
            Some(config),
            &data.cat.sponsors,
            stage,
            selected,
            wins,
            average,
            flow,
        ) {
            return;
        }
        let Some(sponsor) = crate::career_sponsor::rows(config, &data.cat.sponsors, wins, average)
            .first()
            .copied()
            .flatten()
            .and_then(|index| data.cat.sponsors.get(index))
        else {
            return;
        };
        if self.sponsors.len() <= at {
            self.sponsors.resize(at + 1, 0);
        }
        self.sponsors[at] = sponsor.hash;
        self.pay(i64::from(sponsor.signing.max(0)));
        self.log.push(format!(
            "stage {stage}: signed {} for {}",
            sponsor.name, sponsor.signing
        ));
    }

    /// The stage's mandatory DVD shoots and covers, each at the rating that
    /// opens it.
    fn shoots(&mut self, data: &Data, stage: i32) {
        for shoot in crate::career_shoots::mandatory(&data.shoots) {
            if i32::from(shoot.stage) != stage || self.won.contains(&shoot.hash) {
                continue;
            }
            let factor = data
                .factors
                .get(usize::from(shoot.stage))
                .copied()
                .unwrap_or(0);
            let reward =
                crate::car_rating::reward(shoot.threshold, factor, shoot.base_cash, 0).total;
            self.pay(i64::from(reward.max(0)));
            self.won.push(shoot.hash);
            self.log.push(format!(
                "stage {stage}: {} at rating {} for {reward}",
                shoot.name, shoot.threshold
            ));
        }
    }

    /// The stage's ordinary, sponsor and hidden races won (not U.R.L.).
    fn stage_wins(&self, data: &Data, stage: i32) -> usize {
        self.won
            .iter()
            .filter_map(|&hash| data.cat.event_by_hash(hash))
            .filter(|event| i32::from(event.stage) == stage && event.category != 2)
            .count()
    }

    /// One step: a listed race won, or the shoots done. `Ok(false)` once
    /// the list holds the final race alone.
    fn step(&mut self, data: &Data) -> Result<bool, String> {
        let stage = self.stage(data);
        let listed = self.list(data);
        let end = data.cat.stage(stage).map_or(0, |config| config.end_hash);
        let events = |index: &usize| &data.cat.events[*index];
        if listed.iter().all(|i| events(i).hash == FINAL_EVENT) && !listed.is_empty() {
            return Ok(false);
        }
        let pick = listed
            .iter()
            .find(|i| events(i).category != 2)
            .or_else(|| {
                listed
                    .iter()
                    .find(|i| events(i).hash != end && events(i).hash != FINAL_EVENT)
            })
            .copied();
        if let Some(index) = pick {
            self.win(data, index);
            return Ok(true);
        }
        let shoots_left = crate::career_shoots::mandatory(&data.shoots)
            .iter()
            .any(|shoot| i32::from(shoot.stage) == stage && !self.won.contains(&shoot.hash));
        if shoots_left {
            self.shoots(data, stage);
            return Ok(true);
        }
        if let Some(&index) = listed.iter().find(|i| events(i).hash == end) {
            self.win(data, index);
            return Ok(true);
        }
        Err(format!(
            "stuck at stage {stage}: nothing listed of {} races",
            data.cat
                .events
                .iter()
                .filter(|e| i32::from(e.stage) == stage)
                .count()
        ))
    }

    /// Whether the career stands at `point` now (a D-Day point only
    /// before D-Day is played, the Final only once the list holds the final
    /// race alone, which [`Self::step`] says).
    fn at(&self, data: &Data, point: Point) -> bool {
        let stage = self.stage(data);
        match point {
            Point::DDay | Point::Final => false,
            Point::Wins(at, n) => stage == at && self.stage_wins(data, at) == n,
            Point::StageStart(to) => stage == to,
        }
    }

    /// One career played from a new game to the final race, the career as
    /// it stood at each of `points` the first time it stood there.
    pub fn run(data: &Data, points: &[Point]) -> Result<Vec<Sim>, String> {
        let mut out: Vec<Option<Sim>> = vec![None; points.len()];
        let mut sim = Sim::default();
        for (at, point) in points.iter().enumerate() {
            if *point == Point::DDay {
                out[at] = Some(sim.clone());
            }
        }
        sim.dday();
        for _ in 0..4000 {
            for (at, &point) in points.iter().enumerate() {
                if out[at].is_none() && sim.at(data, point) {
                    out[at] = Some(sim.clone());
                }
            }
            if out.iter().all(Option::is_some) {
                break;
            }
            if !sim.step(data)? {
                for (at, point) in points.iter().enumerate() {
                    if *point == Point::Final {
                        out[at] = Some(sim.clone());
                    }
                }
                break;
            }
        }
        out.into_iter()
            .zip(points)
            .map(|(sim, point)| sim.ok_or_else(|| format!("{point:?} not reached")))
            .collect()
    }

    /// Played until `point`.
    pub fn play(data: &Data, point: Point) -> Result<Sim, String> {
        Ok(Self::run(data, &[point])?.remove(0))
    }
}

/// How far a profile's car is upgraded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Upgrade {
    Stock,
    /// Every package the shop offers up to this level, Street first.
    UpTo(usize),
}

/// One slider's presses on the dyno: the setting (`car_tuning`'s order),
/// the curve's point (0 for a scalar) and the presses, RIGHT positive.
pub type Press = (usize, usize, i32);

/// A tuning profile's presses (`savegame::TUNING_PROFILE_KEYS`' order).
pub type Tune = (usize, &'static [Press]);

/// A profile to make.
pub struct Spec {
    pub name: &'static str,
    pub point: Point,
    /// The models wanted, the first the lot offers taken; else the lot's
    /// last.
    pub cars: &'static [&'static str],
    pub upgrade: Upgrade,
    pub tunes: &'static [Tune],
    /// What it is for, in the README.
    pub purpose: &'static str,
}

// The settings by their index (`car_tuning::SETTING_NAMES`).
const FRONT_SPRINGS: usize = 0;
const FRONT_SWAY: usize = 2;
const REAR_SPRINGS: usize = 4;
const REAR_SWAY: usize = 6;
const STEERING: usize = 8;
const FINAL_DRIVE: usize = 9;
const GEAR_1: usize = 10;
const GEAR_2: usize = 11;
const GEAR_5: usize = 14;
const GEAR_6: usize = 15;
const NITROUS_TORQUE: usize = 17;
const BRAKE_BIAS: usize = 18;
const REAR_GRIP: usize = 20;
const ECU_CURVE: usize = 23;

/// The tuning profiles' indices.
const CIRCUIT: usize = 0;
const DRAG: usize = 1;
const DRIFT: usize = 2;

/// A drift setup: the rear's grip down, its sway bar up, quicker
/// steering, the brakes to the rear. The grips' sliders rest at their top.
const DRIFT_SETUP: &[Press] = &[
    (REAR_GRIP, 0, -8),
    (REAR_SWAY, 0, 6),
    (FRONT_SWAY, 0, -4),
    (STEERING, 0, 6),
    (BRAKE_BIAS, 0, -3),
];

/// A drag setup: short first gears and final drive, the nitrous's torque
/// up, the rear softer.
const DRAG_SETUP: &[Press] = &[
    (FINAL_DRIVE, 0, -6),
    (GEAR_1, 0, -4),
    (GEAR_2, 0, -2),
    (NITROUS_TORQUE, 0, 10),
    (REAR_SPRINGS, 0, -5),
];

/// A circuit setup: the gears' spread, stiffer springs and sway bars, the
/// ECU's top end.
const CIRCUIT_SETUP: &[Press] = &[
    (FINAL_DRIVE, 0, 3),
    (GEAR_5, 0, -3),
    (GEAR_6, 0, -4),
    (FRONT_SPRINGS, 0, 5),
    (REAR_SPRINGS, 0, 4),
    (FRONT_SWAY, 0, 4),
    (REAR_SWAY, 0, 3),
    (ECU_CURVE, 6, 2),
    (ECU_CURVE, 7, 2),
];

/// The profiles (names: letters and digits, `profile_name::from_file`).
pub const SPECS: &[Spec] = &[
    Spec {
        name: "TDDay",
        point: Point::DDay,
        cars: &[],
        upgrade: Upgrade::Stock,
        tunes: &[],
        purpose: "a new game: the opening movie, the lent 350Z, the first car from the lot",
    },
    Spec {
        name: "TS1Start",
        point: Point::Wins(1, 0),
        cars: &["240SX"],
        upgrade: Upgrade::Stock,
        tunes: &[],
        purpose: "D-Day done, stage 1's five races open, the first car stock",
    },
    Spec {
        name: "TS1Mid",
        point: Point::Wins(1, 2),
        cars: &["CIVIC"],
        upgrade: Upgrade::Stock,
        tunes: &[],
        purpose: "stage 1 half way: two of its five races won",
    },
    Spec {
        name: "TS1Parts",
        point: Point::Wins(1, 4),
        cars: &["COROLLA"],
        upgrade: Upgrade::UpTo(1),
        tunes: &[],
        purpose: "stage 1 near its end: four of its five races won, the cash spent on Street packages",
    },
    Spec {
        name: "TS2Stock",
        point: Point::StageStart(2),
        cars: &["MIATA"],
        upgrade: Upgrade::Stock,
        tunes: &[],
        purpose: "stage 2 reached: the U.R.L. races, the sponsors' offer, a stock car",
    },
    Spec {
        name: "TS3Street",
        point: Point::StageStart(3),
        cars: &["CELICA", "TIBURON", "SENTRA"],
        upgrade: Upgrade::UpTo(1),
        tunes: &[],
        purpose: "stage 3 reached: a car stage 2 unlocked, its Street packages",
    },
    Spec {
        name: "TS3Mid",
        point: Point::Wins(3, 18),
        cars: &["TIBURON", "SENTRA", "CELICA"],
        upgrade: Upgrade::UpTo(2),
        tunes: &[(CIRCUIT, CIRCUIT_SETUP)],
        purpose: "stage 3 part way (18 of its races won): the mid-level packages, Street and the Pro ones then offered, a circuit tune",
    },
    Spec {
        name: "TS4Drift",
        point: Point::StageStart(4),
        cars: &["RSX", "IS300", "ECLIPSE"],
        upgrade: Upgrade::UpTo(3),
        tunes: &[(DRIFT, DRIFT_SETUP)],
        purpose: "stage 4 reached: a car stage 3 unlocked, everything offered bought, a drift setup",
    },
    Spec {
        name: "TS4Drag",
        point: Point::Wins(4, 10),
        cars: &["SUPRA", "ECLIPSE", "IS300"],
        upgrade: Upgrade::UpTo(3),
        tunes: &[(DRAG, DRAG_SETUP)],
        purpose: "stage 4 part way (10 of its races won): everything then offered bought, a drag setup (final drive, nitrous); the gears' sliders open with the Extreme transmission, offered from stage 5",
    },
    Spec {
        name: "TS5Full",
        point: Point::StageStart(5),
        cars: &["350Z", "RX7", "LANCEREVO8"],
        upgrade: Upgrade::UpTo(3),
        tunes: &[
            (CIRCUIT, CIRCUIT_SETUP),
            (DRAG, DRAG_SETUP),
            (DRIFT, DRIFT_SETUP),
        ],
        purpose: "stage 5 reached: a car stage 4 unlocked, fully upgraded with nitrous, circuit, drag and drift tunes",
    },
    Spec {
        name: "TFinal",
        point: Point::Final,
        cars: &["SKYLINE", "IMPREZAWRX", "RX7"],
        upgrade: Upgrade::UpTo(3),
        tunes: &[(CIRCUIT, CIRCUIT_SETUP), (DRAG, DRAG_SETUP)],
        purpose: "stage 5 done but the final race, the one race listed; the best car fully upgraded",
    },
];

/// What a profile became.
pub struct Profile {
    pub name: &'static str,
    pub purpose: &'static str,
    pub point: Point,
    pub save: SaveGame,
    /// What the career paid in, and what the parts cost.
    pub earned: i64,
    pub spent: i64,
    /// For the README: the history's summary, the car, its parts and tunes.
    pub notes: Vec<String>,
}

/// The performance shop the parts were bought at: the first of the
/// career's own (not Megalow's, whose packages stop at Pro) reached by
/// the stage.
fn perf_shop(data: &Data, stage: i32) -> Option<u32> {
    data.cat
        .shops
        .iter()
        .filter(|shop| shop.kind == 3 && shop.hash != crate::bank::MEGALOW)
        .filter(|shop| i32::from(shop.stage) <= stage)
        .max_by_key(|shop| shop.stage)
        .map(|shop| shop.hash)
}

/// The lot the car was bought at: the newest the stage has reached.
fn car_lot(data: &Data, stage: i32) -> Option<u32> {
    data.cat
        .shops
        .iter()
        .filter(|shop| shop.kind == 4 && i32::from(shop.stage) <= stage)
        .max_by_key(|shop| shop.stage)
        .map(|shop| shop.hash)
}

/// The packages bought, as the shop sells them; the car's parts, what it
/// owns and its brands; the bank paid down.
fn buy_parts(
    data: &Data,
    sim: &Sim,
    found: &[u32],
    upgrade: Upgrade,
    car: &mut CarSave,
    parts: &mut [bool; PART_COUNT],
    bank: &mut i64,
    notes: &mut Vec<String>,
) -> i64 {
    let Upgrade::UpTo(top) = upgrade else {
        return 0;
    };
    let mut spent = 0;
    let (career, _) = sim.career(data);
    let stage = career.stage;
    // The order the test saves were bought in (the port's category screen
    // until 2026-12-10; `car_upgrades::SHOP_ORDER` is the original's).
    const ORDER: [Category; 9] = [
        Category::Engine,
        Category::Ecu,
        Category::Turbo,
        Category::Transmission,
        Category::Suspension,
        Category::Tires,
        Category::Brakes,
        Category::Nitrous,
        Category::Weight,
    ];
    let mut bought = Vec::new();
    let mut refused = Vec::new();
    for level in 1..=top.min(3) {
        for category in ORDER {
            if data.shop.level_of(parts, category).unwrap_or(0) >= level {
                continue;
            }
            let offers = crate::shop_access::CareerShops::new(
                crate::shop_access::MODE_SHOP,
                &data.rows,
                &data.groups,
                &data.cheats,
                &data.cat.shops,
                crate::shop_access::CareerShops::state(stage, &sim.won, found),
                Some(&career),
                true,
                &car.owned_perf,
                &car.owned,
                None,
            );
            if !offers.package_offered(category as usize, level) {
                continue;
            }
            // Bought in order: a level only over the one below it.
            if data.shop.level_of(parts, category).unwrap_or(0) + 1 != level {
                continue;
            }
            let Some(package) = data.shop.package(category, level) else {
                continue;
            };
            let unowned: Vec<u32> = package
                .parts
                .iter()
                .filter(|part| !parts[part.id] && !car.owned_perf.contains(&(part.id as u8)))
                .map(|part| part.price)
                .collect();
            let (cost, _) =
                crate::bank::package_cost(&unowned, crate::bank::package_discount(None));
            if i64::from(cost) > *bank {
                refused.push(format!(
                    "{} {} ({cost})",
                    category.log(),
                    crate::car_upgrades::LEVEL_NAMES[level]
                ));
                continue;
            }
            // The brand screen's first brand on each row, then Continue.
            if cost > 0 {
                let owned_before = car.owned_perf.clone();
                let owned = |id: usize| owned_before.contains(&(id as u8));
                let recorded = match data.shop.brand_step_for_package(category, level) {
                    Some(step) => step.recorded(&data.shop, &owned),
                    None => crate::car_upgrades::recorded_brands(
                        &data.shop,
                        crate::car_upgrades::BrandPurchase::Package(category, level),
                        &[],
                        &owned,
                    ),
                };
                crate::car_upgrades::record_brands(&mut car.brands, &recorded);
            }
            *bank -= i64::from(cost);
            spent += i64::from(cost);
            for part in &package.parts {
                let id = part.id as u8;
                if !car.owned_perf.contains(&id) {
                    car.owned_perf.push(id);
                }
            }
            data.shop.install(parts, category, level);
            bought.push(format!(
                "{} {} ({cost})",
                category.log(),
                crate::car_upgrades::LEVEL_NAMES[level]
            ));
        }
    }
    if !bought.is_empty() {
        notes.push(format!("Bought: {}", bought.join(", ")));
    }
    if !refused.is_empty() {
        notes.push(format!(
            "Offered but not affordable at that point: {}",
            refused.join(", ")
        ));
    }
    spent
}

/// The dyno's presses on one tuning profile, from its bytes as they are;
/// the settings changed, for the README.
fn tune(
    data: &Data,
    model: &str,
    parts: &[bool; PART_COUNT],
    bytes: &mut [u8; crate::savegame::TUNING_BYTES],
    presses: &[Press],
) -> Vec<String> {
    let fitted = data.shop.fit_parts(*parts).with_race(None);
    let Some(mut tuner) = Tuner::for_car(data.globalb, model, &fitted, Setup(*bytes)) else {
        return vec!["no tuning: the car's record did not read".into()];
    };
    let mut done = Vec::new();
    let mut ended = Vec::new();
    let mut skipped = Vec::new();
    for &(setting, point, presses) in presses {
        let name = crate::car_tuning::SETTING_NAMES[setting];
        if !tuner.available(setting) {
            skipped.push(name);
            continue;
        }
        // A page opened afresh for each slider.
        let mut widgets = crate::tuning_menu::Widgets::default();
        let direction = presses.signum();
        let mut moved = 0;
        for _ in 0..presses.unsigned_abs() {
            if widgets.step(&mut tuner, setting, point, direction) {
                moved += 1;
            }
        }
        let side = if direction > 0 { "RIGHT" } else { "LEFT" };
        let what = if setting >= ECU_CURVE {
            format!("{name} point {}", point + 1)
        } else {
            name.to_string()
        };
        if moved == 0 {
            ended.push(what);
        } else {
            done.push(format!("{what} {moved} x {side}"));
        }
    }
    *bytes = tuner.setup.0;
    if !ended.is_empty() {
        done.push(format!("(already at that end: {})", ended.join(", ")));
    }
    if !skipped.is_empty() {
        done.push(format!(
            "(not offered by the parts fitted: {})",
            skipped.join(", ")
        ));
    }
    done
}

/// One profile made from its spec.
pub fn make(data: &Data, spec: &Spec) -> Result<Profile, String> {
    make_from(data, spec, &Sim::play(data, spec.point)?)
}

/// One profile from its spec and the career played to its point.
fn make_from(data: &Data, spec: &Spec, sim: &Sim) -> Result<Profile, String> {
    let name = Some(spec.name.to_string());
    if spec.point == Point::DDay {
        let save = crate::career_start::new_career(
            &data.cat,
            &data.shoots,
            &data.factors,
            crate::career_start::Spot::DDay,
            "",
            name,
        );
        return Ok(Profile {
            name: spec.name,
            purpose: spec.purpose,
            point: spec.point,
            save,
            earned: 0,
            spent: 0,
            notes: vec!["Career: a new game, nothing done, bank 0".into()],
        });
    }
    let stage = sim.stage(data);
    let mut notes = Vec::new();
    // The car: the lot's as the career stands.
    let won = sim.won.clone();
    let lot: Vec<&crate::career_dday::StockCar> = crate::career_dday::lot_cars(
        &data.stock,
        &data.unlocks,
        crate::career_dday::REGION_SELECTOR,
        &data.cat,
        &|hash| won.contains(&hash),
    );
    let model = spec
        .cars
        .iter()
        .find_map(|want| lot.iter().find(|car| car.name == *want))
        .or(lot.last())
        .map(|car| car.name.clone())
        .ok_or("no car on the lot")?;
    // The shops: every earlier stage's found, the lot, the crib and the
    // shops this profile used found and seen.
    let mut found = crate::career_start::found_before(&data.cat, stage);
    let mut seen: Vec<u32> = crate::career_start::DDAY_SHOPS.to_vec();
    let mut used = vec![car_lot(data, stage)];
    if spec.upgrade != Upgrade::Stock {
        used.push(perf_shop(data, stage));
    }
    for hash in used.into_iter().flatten() {
        if !found.contains(&hash) {
            found.push(hash);
        }
        if !seen.contains(&hash) {
            seen.push(hash);
        }
    }
    let mut car = CarSave::stock(&model);
    let mut parts = [false; PART_COUNT];
    let mut bank = sim.bank;
    let earned = sim.bank;
    let spent = buy_parts(
        data,
        sim,
        &found,
        spec.upgrade,
        &mut car,
        &mut parts,
        &mut bank,
        &mut notes,
    );
    // As the file keeps them (`savegame`'s `owned_perf=` reads sorted).
    car.owned_perf.sort_unstable();
    let levels = data.shop.levels_of(&parts);
    car.performance = levels.0;
    let packaged = data.shop.fit(&levels).parts == parts;
    car.perf_parts = (!packaged).then(|| {
        (0..PART_COUNT)
            .filter(|&id| parts[id])
            .map(|id| id as u8)
            .collect()
    });
    for &(profile, presses) in spec.tunes {
        if profile >= TUNING_PROFILES {
            continue;
        }
        let mut bytes = car.tuning[profile];
        let done = tune(data, &model, &parts, &mut bytes, presses);
        car.tuning[profile] = bytes;
        notes.push(format!(
            "Tuning, {}: {}",
            crate::car_tuning::PROFILE_NAMES[profile],
            done.join(", ")
        ));
    }
    let mut reputation = sim.reputation.clone();
    while reputation.last() == Some(&0.0) {
        reputation.pop();
    }
    let mut sponsors = sim.sponsors.clone();
    while sponsors.last() == Some(&0) {
        sponsors.pop();
    }
    let signed: Vec<String> = sponsors
        .iter()
        .enumerate()
        .filter(|(_, &hash)| hash != 0)
        .filter_map(|(at, hash)| {
            let sponsor = data.cat.sponsors.iter().find(|s| s.hash == *hash)?;
            Some(format!("stage {at} {}", sponsor.name))
        })
        .collect();
    let races = sim
        .won
        .iter()
        .filter(|&&hash| data.cat.event_by_hash(hash).is_some())
        .count();
    notes.insert(
        0,
        format!(
            "Career: stage {stage}, {races} races won (D-Day's two included), {} shoots done, \
             earned {earned}, bank {bank}; sponsors {}",
            sim.won.len() - races,
            if signed.is_empty() {
                "none".to_string()
            } else {
                signed.join(", ")
            }
        ),
    );
    notes.insert(
        1,
        format!(
            "Car: {model}, garage slot 0; performance {}",
            levels.summary()
        ),
    );
    let save = SaveGame {
        bank: Some(u32::try_from(bank.max(0)).unwrap_or(0)),
        won: sim.won.clone(),
        reputation,
        sponsors,
        career_stage: Some(stage),
        started: Some(true),
        garage: vec![car],
        garage_car: Some(0),
        shops_seen: seen,
        shops_found: found,
        name,
        ..SaveGame::default()
    };
    Ok(Profile {
        name: spec.name,
        purpose: spec.purpose,
        point: spec.point,
        save,
        earned,
        spent,
        notes,
    })
}

/// Every profile of [`SPECS`].
pub fn make_all(data: &Data) -> Result<Vec<Profile>, String> {
    let points: Vec<Point> = SPECS.iter().map(|spec| spec.point).collect();
    let sims = Sim::run(data, &points)?;
    SPECS
        .iter()
        .zip(&sims)
        .map(|(spec, sim)| make_from(data, spec, sim))
        .collect()
}

/// Where to copy them on the card.
pub const CARD_FOLDER: &str = concat!(env!("NFSU2_DATA_ROOT"), "/save/");

/// The README beside the profiles.
pub fn readme(profiles: &[Profile]) -> String {
    let mut out = String::new();
    out.push_str(concat!(
        env!("NFSU2_APP_CAPS"),
        " - TEST PROFILES\n",
        env!("NFSU2_APP_RULE"),
        "================\n\n"
    ));
    out.push_str(
        "Ready-made careers to start a play test from. Each was played to its point by\n\
         the career's own rules out of GLOBALB.BUN (the races its list offered, won\n\
         once each, their purses, the sponsors' signing, the shoots, the parts the\n\
         shops offered at that point and the bank could pay); nothing is typed in.\n\
         Every file passes the save check the game runs when a career loads.\n\n\
         TO USE: copy the folder \"profiles\" into ux0:data/<the game's folder>/save/ (so each\n\
         lands at .../save/profiles/<name>/career.txt), then on the\n\
         main menu open Options > Profile Manager (or the list at boot) and Load one.\n\
         Career stage must be on Career (Developer > Streaming) for the career's own\n\
         save to be used. A profile played on is saved over: copy it again to start\n\
         the test afresh.\n\n\
         Each starts at the crib (no resume line). Past stage 2 the one car is a\n\
         stock car of the lot as the career had unlocked it, bought after the shoots\n\
         (their Visual Rating was another car's); its parts were bought after it.\n\
         The text messages and the speech queue start empty, as Developer > Start\n\
         new career's do.\n\n",
    );
    for profile in profiles {
        out.push_str(&format!("{}\n", profile.name));
        out.push_str(&format!("{}\n", "-".repeat(profile.name.len())));
        out.push_str(&format!("For: {}\n", profile.purpose));
        for note in &profile.notes {
            out.push_str(&format!("{note}\n"));
        }
        out.push('\n');
    }
    out
}

/// The profiles and the README under `root` (`profiles/<name>/career.txt`),
/// hashes named by `names`.
pub fn write(
    root: &std::path::Path,
    profiles: &[Profile],
    names: Option<&crate::save_names::Names>,
    with_readme: bool,
) -> std::io::Result<()> {
    for profile in profiles {
        let folder = root.join(crate::profiles::DIR).join(profile.name);
        std::fs::create_dir_all(&folder)?;
        std::fs::write(
            folder.join(crate::profiles::CAREER),
            crate::savegame::write_with(&profile.save, names),
        )?;
    }
    if with_readme {
        std::fs::write(root.join("README.txt"), readme(profiles))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const GAME: &str = "../nfsu2";

    fn on_card(model: &str) -> bool {
        std::path::Path::new(&format!("{GAME}/CARS/{model}/GEOMETRY.BIN")).exists()
    }

    fn globalb() -> Option<Vec<u8>> {
        std::fs::read(format!("{GAME}/GLOBAL/GLOBALB.BUN")).ok()
    }

    fn names(globalb: &[u8]) -> crate::save_names::Names {
        let cars: Vec<String> = std::fs::read_dir(format!("{GAME}/CARS"))
            .map(|dir| {
                dir.filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                    .collect()
            })
            .unwrap_or_default();
        crate::save_names::Names::from_globalb_with_cars(globalb, &cars)
    }

    /// Every profile is made, named as a profile may be, passes the load's
    /// check against the shipped game and reads back to itself.
    #[test]
    fn every_profile_passes_the_save_check() {
        let Some(bytes) = globalb() else {
            return;
        };
        let data = Data::new(&bytes, &on_card).unwrap();
        let names = names(&bytes);
        let profiles = make_all(&data).unwrap();
        assert_eq!(profiles.len(), SPECS.len());
        assert!((8..=12).contains(&profiles.len()));
        for profile in &profiles {
            assert_eq!(
                crate::profile_name::from_file(profile.name).as_deref(),
                Some(profile.name)
            );
            let text = crate::savegame::write_with(&profile.save, Some(&names));
            let problems = crate::savegame::check(
                &text,
                &crate::savegame::Known {
                    model: &on_card,
                    names: Some(&names),
                    records: Some(1..=300),
                },
            );
            assert_eq!(problems, vec![], "{}:\n{text}", profile.name);
            let (back, problems) = crate::savegame::parse_checked(&text);
            assert_eq!(problems, vec![], "{}", profile.name);
            assert_eq!(back, profile.save, "{}", profile.name);
        }
    }

    /// Each profile's races replay to its point's stage; the money adds up
    /// to what the history paid less what the parts cost.
    #[test]
    fn each_profile_stands_where_it_says() {
        let Some(bytes) = globalb() else {
            return;
        };
        let data = Data::new(&bytes, &on_card).unwrap();
        for spec in SPECS {
            let profile = make(&data, spec).unwrap();
            let (career, _) = Career::replay(&data.cat, &profile.save.won);
            let want = match spec.point {
                Point::DDay => 0,
                Point::Wins(stage, _) | Point::StageStart(stage) => stage,
                Point::Final => 5,
            };
            assert_eq!(career.stage, want, "{}", spec.name);
            assert_eq!(
                profile.save.career_stage,
                (spec.point != Point::DDay).then_some(want)
            );
            if let Point::Wins(stage, n) = spec.point {
                let wins = profile
                    .save
                    .won
                    .iter()
                    .filter_map(|&h| data.cat.event_by_hash(h))
                    .filter(|e| i32::from(e.stage) == stage && e.category != 2)
                    .count();
                assert_eq!(wins, n, "{}", spec.name);
            }
            assert!(profile.spent >= 0 && profile.spent <= profile.earned);
            assert_eq!(
                i64::from(profile.save.bank.unwrap_or(0)),
                profile.earned - profile.spent,
                "{}",
                spec.name
            );
            if spec.upgrade == Upgrade::Stock {
                assert_eq!(profile.spent, 0, "{}", spec.name);
            }
        }
    }

    /// The final race is the one race the career lists at the Final, and
    /// nothing past it was won.
    #[test]
    fn the_final_profile_lists_the_final_race() {
        let Some(bytes) = globalb() else {
            return;
        };
        let data = Data::new(&bytes, &on_card).unwrap();
        let mut sim = Sim::play(&data, Point::Final).unwrap();
        assert!(!sim.won.contains(&FINAL_EVENT));
        let listed = sim.list(&data);
        assert_eq!(
            listed
                .iter()
                .map(|&i| data.cat.events[i].hash)
                .collect::<Vec<_>>(),
            vec![FINAL_EVENT]
        );
    }

    /// The car's parts are what the shop offered: each package fitted is
    /// offered at the profile's point, the car is the lot's, the tuning
    /// touches only settings its parts open.
    #[test]
    fn the_car_is_what_the_career_offered() {
        let Some(bytes) = globalb() else {
            return;
        };
        let data = Data::new(&bytes, &on_card).unwrap();
        let table = crate::car_tuning::Table::parse(&bytes).unwrap();
        for spec in SPECS.iter().filter(|spec| spec.point != Point::DDay) {
            let profile = make(&data, spec).unwrap();
            let save = &profile.save;
            let car = &save.garage[0];
            let won = save.won.clone();
            let lot: Vec<String> = crate::career_dday::lot_cars(
                &data.stock,
                &data.unlocks,
                crate::career_dday::REGION_SELECTOR,
                &data.cat,
                &|hash| won.contains(&hash),
            )
            .into_iter()
            .map(|car| car.name.clone())
            .collect();
            assert!(lot.contains(&car.model), "{}: {}", spec.name, car.model);
            let (career, _) = Career::replay(&data.cat, &save.won);
            let offers = crate::shop_access::CareerShops::new(
                crate::shop_access::MODE_SHOP,
                &data.rows,
                &data.groups,
                &data.cheats,
                &data.cat.shops,
                crate::shop_access::CareerShops::state(career.stage, &save.won, &save.shops_found),
                Some(&career),
                true,
                &[],
                &[],
                None,
            );
            for category in Category::ALL {
                for level in 1..=car.performance[category as usize] {
                    assert!(
                        offers.package_offered(category as usize, usize::from(level)),
                        "{}: {category:?} {level}",
                        spec.name
                    );
                }
            }
            if spec.upgrade == Upgrade::Stock {
                assert_eq!(car.performance, [0; 9], "{}", spec.name);
            }
            let parts = data
                .shop
                .fit(&crate::car_upgrades::Levels(car.performance))
                .parts;
            for (profile_index, bytes) in car.tuning.iter().enumerate() {
                for (index, &byte) in bytes.iter().enumerate() {
                    if byte == 100 {
                        continue;
                    }
                    let setting = match index {
                        0..=22 => index,
                        23..=31 => 23,
                        _ => 24,
                    };
                    assert!(
                        table.best(&parts, setting).is_some(),
                        "{} profile {profile_index} setting {setting}",
                        spec.name
                    );
                }
            }
        }
    }

    /// A probe, not a test: the profiles and their README written under
    /// `$TEST_SAVES_DIR` (see the module's Usage), each checked again.
    #[test]
    #[ignore]
    fn write_test_saves() {
        let Ok(dir) = std::env::var("TEST_SAVES_DIR") else {
            return;
        };
        let bytes = globalb().expect("GLOBALB.BUN");
        let data = Data::new(&bytes, &on_card).unwrap();
        let names = names(&bytes);
        let profiles = make_all(&data).unwrap();
        let root = std::path::Path::new(&dir);
        write(root, &profiles, Some(&names), true).unwrap();
        for profile in &profiles {
            println!("{}: {}", profile.name, profile.purpose);
            for note in &profile.notes {
                println!("  {note}");
            }
        }
        let sim = Sim::play(&data, Point::Final).unwrap();
        for line in &sim.log {
            println!("  {line}");
        }
    }
}
