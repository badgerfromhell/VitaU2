//! A career race's field of opponents (item 160, N4 and S9 of
//! `tools/research-opponents/OPPONENTS.md`): the cars an event's opponent
//! slots bring, each on its own grid slot, and each one's race.
//!
//! - **The slots** (`0x5260B0`): an event holds up to five 12-byte slots
//!   (`career::OpponentSlot`): the driver's name, how its car is chosen (a
//!   selector, 1 to match the player's car, 3 by the career's stage), a skill
//!   byte (selector 0's, never used), the car's hash and three difficulty
//!   bytes. 672 of the 679 slots in the catalogue carry the hash of `RANDOM`
//!   and get a drawn car (`0x4FEAF0`); seven name one of the 32 car presets
//!   (`0x30220`, `0x637270`), a Mustang GT, a G35, an RX-8, a 3000GT, a
//!   Celica, a TT and a GTO.
//! - **The skill** (`0x610510`, the descriptor's byte `+0x901`): the
//!   difficulty byte the race's difficulty (`0x89E7F4`) picks, which the
//!   driver takes as its skill row, 0 to 9: a career race's the profile's
//!   Career Difficulty ([`difficulty`]).
//! - **The pace** (`0x425AB0`, `0x783A28`): the shared driver's multiplier
//!   by the event's driver table (`+0x7D`, `0x89E804`): 0.93, 0.97, 1, 1.
//! - **The grid**: each car takes the track's slot of its role, which
//!   `race_grid` orders by the race as `0x5264A0` does (the player on a
//!   slot drawn, last, or where it finished a tournament's round before);
//!   every race the port holds has eight slots, the original's own grid
//!   six.
//!
//! The cars: each `RANDOM` car is drawn on its own (`0x4FEAF0`, `allowSame`
//! set, so a model may come again, the player's too) against the career's
//! stage (selector 3, `0x5132E0`) or the player's car's current score
//! (selector 1), its performance fitted to the same target (`0x5B7570`,
//! `opponent_parts`); a preset's car is its model. Their looks are
//! `racer_dress`'s (`0x6374B0`, a preset's `0x637270`).
//!
//! Each opponent's race is an [`Entrant`]: its mover and racer
//! (`ai_test_race::Opponent`), its place on the race's route, its progress,
//! laps and finish.

use std::sync::Arc;

use crate::ai_mellow::Ground;
use crate::ai_nitrous;
use crate::ai_route::RouteFile;
use crate::ai_test_race::{self, laps_done, strip_progress, Opponent, Role, Standings};
use crate::career::{bstring_hash, OpponentSlot};
use crate::career_race::Race;
use crate::race_route::{Checkpoints, Place, Progress, RaceRoute};
use crate::test_track::{Mode, Setup, Track};
use crate::vita_vehicle::VehicleConfig;

/// The shared driver's pace by the event's driver table (`0x783A28`, read
/// from the executable's `.rdata`).
pub const PACE: [f32; 4] = [0.93, 0.97, 1.0, 1.0];

/// The profile's Career Difficulty (`0x83AC30`, profile `+0x250`: 0 easy,
/// 1 medium, 2 hard), which a career race (`0x5322E0` at `0x532306`) and
/// career free roam (`0x5404A0`, `0x540780`) copy into the race's
/// difficulty `0x89E7F4`: the option of Options > Gameplay
/// (`pause_menu::Key::CareerDifficulty`), set once a frame and at the
/// boot by `main.rs`.
static CAREER_DIFFICULTY: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// The option's value now, 0 to 2.
pub fn difficulty() -> usize {
    CAREER_DIFFICULTY.load(std::sync::atomic::Ordering::Relaxed)
}

pub fn set_difficulty(value: usize) {
    CAREER_DIFFICULTY.store(value.min(2), std::sync::atomic::Ordering::Relaxed);
}

/// The most opponents the Developer setting allows a career race.
pub const MOST: usize = 3;

/// The new progress rate's share of a participant's smoothed rate
/// (`0x7A568C`).
const RATE_SHARE: f32 = 0.667;

/// `0x5F7E74`: a participant's rate (`+0x18`) smoothed over the frame's
/// time, two thirds the new rate from `progress` (`0x7A568C`); `rated` the
/// progress it was last taken from.
fn smooth_rate(rate: &mut f32, rated: &mut Option<f32>, progress: f32, dt: f32) {
    if dt > 0.0 {
        if let Some(before) = *rated {
            let new = (f64::from(progress) - f64::from(before)) / f64::from(dt);
            *rate = ((1.0 - f64::from(RATE_SHARE)) * f64::from(*rate) + f64::from(RATE_SHARE) * new)
                as f32;
        }
        *rated = Some(progress);
    }
}

/// Every racer of a field as the others' controllers read them (item 180),
/// with `player`, when given, first.
pub fn others(
    entrants: &[Entrant],
    player: Option<crate::ai_controller::Other>,
    tick: u32,
) -> Vec<crate::ai_controller::Other> {
    player
        .into_iter()
        .chain(
            entrants
                .iter()
                .filter_map(|entrant| entrant.drive.as_ref().map(|drive| drive.as_other(tick))),
        )
        .collect()
}

/// The pace of an event's racers (`0x425AB0`).
pub fn pace(driver_table: i8) -> f32 {
    PACE[usize::try_from(driver_table)
        .unwrap_or(0)
        .min(PACE.len() - 1)]
}

/// A slot's driver's skill row (`0x610510`, `0x402580`): its byte for the
/// race's difficulty (`0x5261E6`), the controller taking at least 0.
pub fn skill(slot: &OpponentSlot, difficulty: usize) -> i32 {
    i32::from(slot.skills[difficulty.min(2)].max(0))
}

/// A gear as `C+0x434` counts it (0 reverse, 1 neutral, 2 first), as the
/// run log writes it: R, N, then 1 up.
pub fn gear_label(gear: i32) -> String {
    match gear {
        i32::MIN..=0 => "R".to_string(),
        1 => "N".to_string(),
        n => (n - 1).to_string(),
    }
}

/// An opponent's seed (ours): the race's, mixed with its slot, so the cars
/// and the drivers' draws differ from one to the next.
pub fn slot_seed(seed: u32, slot: usize) -> u32 {
    seed.wrapping_add((slot as u32 + 1).wrapping_mul(0x9E37_79B9)) | 1
}

/// One opponent the field has chosen.
#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    /// The event's opponent slot it is for.
    pub slot: usize,
    /// The driver's name.
    pub driver: String,
    /// The car's `CarTypeInfo` index and collection name.
    pub model: usize,
    pub car: String,
    /// The driver's skill row.
    pub skill: i32,
    /// Its seed.
    pub seed: u32,
    /// The generator's state after its model's draw (`ModelPick::state`),
    /// which its look's draws continue (`racer_dress`; ours: the original
    /// draws the whole field from one generator). A preset's draws none.
    pub look_seed: u32,
    /// A preset's car, which the slot names, rather than a drawn one.
    pub preset: bool,
    /// The slot's selector (1 the player's car, 3 the stage's skill) and
    /// the score its car was drawn against, 0 to 10 (`0x5260B0`); a test
    /// run's opponent selector 0 and the player's model's own score.
    pub selector: u8,
    pub wanted: f64,
}

/// `0x5132E0`: the opponents' skill on the career's stage (selector 3): the
/// stage's first value (`+0x44`) to its last (`+0x48`) by the races done in
/// it (its 35 races `0x5004D0`, its ten `0x500520` and its sponsor's four
/// `+0x8C`) over its `+0x42`; the last past that count or when it is 0.
pub fn stage_skill(stage: &crate::career::StageConfig, done: u32) -> f32 {
    let [first, last] = stage.skill;
    let total = f32::from(stage.skill_races);
    let count = done as f32;
    if count <= total && total != 0.0 {
        ((f64::from(last) - f64::from(first)) * (f64::from(count) / f64::from(total))
            + f64::from(first)) as f32
    } else {
        last
    }
}

/// The player's car as an event's opponents are fitted to it (`0x5B4DC0`,
/// `0x5B5490`): its rating sum, handling and nitrous tier, and its model.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlayerRating {
    pub model: usize,
    pub rating: f32,
    pub handling: f32,
    pub nitrous_tier: usize,
}

/// An event opponent's performance parts (R4's constructor, `0x5260B0`
/// from `0x5261F0`; `r4_opponent_constructor_vectors.py`): selector 1 fits
/// its model's rating rows to the player's car's rating and handling
/// (`0x5B6AD0`; no handling on a drag) and its nitrous to the player's tier
/// (`0x5A6450`); selector 0 or 3 to the skill on the player's model's rows
/// (`0x5B7570`), its nitrous fitted again to a third of the level the rows
/// gave it (`0x5A6880`). `resolve` gives the handling of the car with a
/// first pass's parts (`0x5B5490`), which moves the second pass's target.
/// None for a selector that keeps its preset's or stock's (2).
#[allow(clippy::too_many_arguments)]
pub fn opponent_parts(
    tables: &crate::ai_opponent_car::RatingTables,
    shop: &crate::car_upgrades::Shop,
    model: usize,
    selector: u8,
    player: &PlayerRating,
    skill: f32,
    drag: bool,
    resolve: &dyn Fn(&[u32]) -> f64,
) -> Option<Vec<usize>> {
    opponent_fit(tables, shop, model, selector, player, skill, drag, resolve)
        .map(|state| state.parts.into_iter().collect())
}

/// [`opponent_parts`] with each category's level as the fit leaves it,
/// which the racer's aero fit and look read (`racer_dress`).
#[allow(clippy::too_many_arguments)]
pub fn opponent_fit(
    tables: &crate::ai_opponent_car::RatingTables,
    shop: &crate::car_upgrades::Shop,
    model: usize,
    selector: u8,
    player: &PlayerRating,
    skill: f32,
    drag: bool,
    resolve: &dyn Fn(&[u32]) -> f64,
) -> Option<crate::ai_opponent_car::FitState> {
    use crate::ai_opponent_car::{fit_rating, skill_target};
    let (rating, handling) = match selector {
        1 => (player.rating, if drag { -1.0 } else { player.handling }),
        0 | 3 => {
            let (rating, handling, _) = skill_target(tables, player.model, skill, drag);
            (rating, handling)
        }
        _ => return None,
    };
    // Every part but 33 and 34 is a performance part the rows replace.
    let performance = |part: u32| part != 33 && part != 34;
    let model = i32::try_from(model).ok()?;
    let first = fit_rating(tables, model, rating, -1.0, 0.0, false, &[], &performance);
    let passes = if handling < 0.0 {
        first
    } else {
        let resolved = resolve(&first.last()?.parts);
        fit_rating(
            tables,
            model,
            rating,
            handling,
            resolved,
            false,
            &[],
            &performance,
        )
    };
    let parts = &passes.last()?.parts;
    Some(fit_tail(
        shop,
        parts.iter().map(|&part| part as usize),
        selector,
        player.nitrous_tier,
    ))
}

/// The fit's tail from the rows' parts (`r4_opponent_constructor_vectors.py`):
/// each category's level summed, then selector 1's nitrous to the player's
/// tier (`0x5A6450`) and the levels summed again (the common refresh), any
/// other's nitrous to a third of its level (`0x5A6880`).
pub fn fit_tail(
    shop: &crate::car_upgrades::Shop,
    parts: impl IntoIterator<Item = usize>,
    selector: u8,
    nitrous_tier: usize,
) -> crate::ai_opponent_car::FitState {
    use crate::ai_opponent_car::{amount, fit_category, install_tier, FitState};
    let mut state = FitState::new(parts, 0.0);
    for category in 0..10 {
        amount(shop, &mut state, category);
    }
    if selector == 1 {
        install_tier(shop, &mut state, nitrous_tier, 2);
        for category in 0..10 {
            amount(shop, &mut state, category);
        }
    } else {
        let target =
            (f64::from(state.levels[2]) * f64::from(crate::ai_planner_tables::THIRD)) as f32;
        fit_category(shop, &mut state, target, 2);
    }
    state
}

/// `GLOBALB.BUN`'s car presets (`0x30220`, `0x61C3C0`): 32 records of
/// `0x338` bytes, the model's name at `+0x08` and the preset's own at
/// `+0x28`, which the event's slots name by hash (`0x61C460`).
const PRESET_CHUNK: u32 = 0x0003_0220;
const PRESET_BYTES: usize = 0x338;

fn c_string(bytes: &[u8]) -> &str {
    let stop = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::str::from_utf8(&bytes[..stop]).unwrap_or("")
}

/// The model a preset named by `hash` builds, its `CarTypeInfo` index and
/// name.
pub fn preset_model(globalb: &[u8], hash: u32) -> Option<(usize, String)> {
    let (body, size) = crate::ai_opponent_car::find_container(globalb, PRESET_CHUNK)?;
    (0..size / PRESET_BYTES).find_map(|index| {
        let record = globalb.get(body + index * PRESET_BYTES..body + (index + 1) * PRESET_BYTES)?;
        (bstring_hash(c_string(&record[0x28..0x48])) == hash).then(|| {
            let name = c_string(&record[0x08..0x28]).to_string();
            let model = crate::car_suspension::car_index(globalb, &name)?;
            Some((model as usize, name))
        })?
    })
}

/// The cars of the field a race brings: up to `most` of the event's opponent
/// slots in order, each a preset's car where the slot names one, else a car
/// drawn on its own (`0x4FEAF0`), against the score the
/// slot's selector wants (`0x5260B0`): the player's car's (`player_score`,
/// selectors 1 and 2) or the stage's skill (`stage_skill`, selector 3; 0
/// its own byte). `seed` is the race's; `exists` says whether a car's files
/// are on the card. A slot whose car cannot be had is left out.
#[allow(clippy::too_many_arguments)]
pub fn choose(
    globalb: &[u8],
    race: &Race,
    player_model: usize,
    player_score: f64,
    stage_skill: f32,
    seed: u32,
    most: usize,
    exists: &dyn Fn(&str) -> bool,
) -> Vec<Pick> {
    let random = bstring_hash("RANDOM");
    let mut picks = Vec::new();
    for (index, slot) in race.slots.iter().enumerate().take(most) {
        let seed = slot_seed(seed, index);
        let preset = (slot.car != random)
            .then(|| preset_model(globalb, slot.car))
            .flatten()
            .filter(|(_, name)| exists(name));
        let wanted = match slot.selector {
            0 => f64::from(slot.skill),
            3 => f64::from(stage_skill),
            _ => player_score,
        };
        let found = match preset {
            Some((model, car)) => Some((model, car, seed, true)),
            None => ai_test_race::pick_among_state(
                globalb,
                player_model,
                seed,
                race.suv,
                wanted,
                exists,
            )
            .map(|(model, car, state)| (model, car, state, false)),
        };
        let Some((model, car, look_seed, preset)) = found else {
            continue;
        };
        picks.push(Pick {
            slot: index,
            driver: slot.name.clone(),
            model,
            car,
            skill: skill(slot, race.difficulty),
            seed,
            look_seed,
            preset,
            selector: slot.selector,
            wanted,
        });
    }
    picks
}

/// A test run's one opponent, as `ai_test_race::pick` draws it.
pub fn single(
    globalb: &[u8],
    player_model: usize,
    seed: u32,
    exists: &dyn Fn(&str) -> bool,
) -> Option<Pick> {
    let (model, car, look_seed) =
        ai_test_race::pick_among_state(globalb, player_model, seed, false, -1.0, exists)?;
    Some(Pick {
        slot: 0,
        driver: String::new(),
        model,
        car,
        skill: ai_test_race::SKILL,
        seed,
        look_seed,
        preset: false,
        selector: 0,
        wanted: -1.0,
    })
}

/// The car an opponent's mover is made from.
pub struct Car<'a> {
    pub model: usize,
    pub name: &'a str,
    /// Its `CarTypeInfo` record as the race builds it (`0x5B4DC0`).
    pub record: &'a [u8],
    /// Its half width and length.
    pub half: [f32; 2],
    /// Its full-physics config and ground offset, for the races that run it.
    pub full: Option<(VehicleConfig, f32)>,
}

/// One opponent's race: its mover and racer, and what the race reads of it.
#[derive(Clone)]
pub struct Entrant {
    /// A LAN race's other player (item 203): what its console sent, set by
    /// the caller before each step and moved on it (`Opponent::
    /// remote_frame`), its controller not run; its progress and laps read as
    /// any racer's, its finish its own console's to say (DRIVERFINISH), never
    /// judged here.
    pub remote: Option<ai_test_race::RemoteInput>,
    /// Its slot on the track's grid, from 0 the pole: its role less one
    /// (`race_grid`).
    pub grid: usize,
    pub driver: String,
    pub car: String,
    /// Its driver's skill row and its seed (`Pick`).
    pub skill: i32,
    pub seed: u32,
    /// Its mover and racer, made on the first frame the ground under its
    /// slot answers.
    pub drive: Option<Opponent>,
    /// Seconds since its race began, the countdown's included: its own
    /// ticks (the refill's, the contacts'), not the race's clock, which
    /// counts from the go ([`Frame::elapsed`]).
    pub clock: f32,
    /// Its place on the race's route (`race_route`, as the player's) and its
    /// laps and progress there.
    pub place: Place,
    pub progress: Progress,
    /// Its progress at the go: a car on the grid behind a circuit's line
    /// makes its first crossing into the race (`ai_test_race::laps_done`).
    pub at_go: Option<f32>,
    /// Where it was a frame ago, for a drag's finish line.
    pub previous: Option<[f32; 2]>,
    /// The laps it has made since the go.
    pub laps: i32,
    /// The progress the standings read it on: a drag's share of the strip,
    /// else its progress on the route.
    pub standing: f32,
    /// Its participant's progress rate (`+0x18`, laps a second): each
    /// frame two thirds of the new rate over a third of the old
    /// (`0x5F7E74`, `0x7A568C`), and the progress it was taken from.
    pub rate: f32,
    rated: Option<f32>,
    /// Its nitrous refill's last tick and route percent (`racer+0x28`,
    /// `+0x2C`, `0x6016A0`; ours: first stamped at the go).
    refill_at: u32,
    refill_percent: f32,
    /// Its wheels' spinners (`0x5ECAC0`, stepped for every car from
    /// `0x6012B0`), each lagging its own wheel's spin. Kept on the entrant:
    /// a free roam recycle or a reset leaves their turn (`0x5F52C0` writes
    /// only the wheel's).
    pub spinners: [crate::car_rims::Spinner; 4],
}

/// What a frame of the race tells an entrant.
pub struct Frame<'a> {
    pub dt: f32,
    /// The countdown holds the cars (stage 3).
    pub holding: bool,
    /// The countdown's seconds left (`0x5EF2E0`); `None` once it is gone,
    /// the race's clock then counting since the go.
    pub countdown: Option<f32>,
    /// The race's clock, ticks since the go (`now - race+0x10`,
    /// `test_track::Race::now`), 0 before it: every racer's finish is
    /// stamped on it, as the player's (`0x606F7B`, `0x606CF2`). Until
    /// 2026-10-20 a racer's finish was its own clock, which ran through the
    /// countdown, against the player's from its first crossing (run 0196:
    /// Mark first at 49.0 s, the player second at 49.07 s, 4 s behind).
    pub elapsed: u32,
    pub setup: &'a Setup,
    pub track: &'a Track,
    /// The race's route and its checkpoints, where it has one: a drag's has
    /// none.
    pub route: Option<(&'a RaceRoute, &'a Checkpoints)>,
    /// A drag's route (research note N84, `Paths4709.bin`): each racer's order
    /// its share from the start line to the finish (`0x5EE9B0`); without
    /// one, the strip's straight share.
    pub drag_route: Option<(&'a RaceRoute, &'a Checkpoints)>,
    /// The race's catch-up option (`0x89E7F8`), its traffic setting
    /// (`0x89E7A8`) and the reference human (item 180, `0x4172D0`); the
    /// racer's own progress and place are filled per entrant.
    pub catchup: crate::ai_controller::CatchUp,
}

/// What an entrant's frame came to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Step {
    /// Its clock crossed another five seconds (the runlog's cadence).
    pub five_seconds: bool,
    /// It finished the race this frame: its ordinal and its finish, race
    /// ticks from the go rounded to 0.01 s (`+0x198`,
    /// `race_board::hundredths`).
    pub finished: Option<(u8, u32)>,
    /// That finish while its ordinal waits on the racers before it
    /// ([`Entrant::advance`], [`Step::settle`]).
    pub crossed: Option<u32>,
    /// Its nitrous began or let go this frame (item 89).
    pub nitrous: Option<ai_nitrous::Event>,
    /// Its controller took a new action this frame: its type and target.
    pub action: Option<(i32, Option<i32>)>,
}

impl Step {
    /// The finish racer `racer`'s step came to given its ordinal.
    pub fn settle(&mut self, racer: usize, standings: &mut Standings) {
        self.finished = self
            .crossed
            .take()
            .map(|stamped| (standings.finished(racer), stamped));
    }
}

impl Entrant {
    /// The opponent `pick` at grid slot `grid`, its mover not made yet.
    pub fn new(grid: usize, pick: &Pick) -> Entrant {
        Entrant {
            remote: None,
            grid,
            driver: pick.driver.clone(),
            car: pick.car.clone(),
            skill: pick.skill,
            seed: pick.seed,
            drive: None,
            clock: 0.0,
            place: Place::default(),
            progress: Progress::default(),
            at_go: None,
            previous: None,
            laps: 0,
            standing: 0.0,
            rate: 0.0,
            rated: None,
            refill_at: 0,
            refill_percent: 0.0,
            spinners: [crate::car_rims::Spinner::default(); 4],
        }
    }

    /// Its spinners a frame of `dt` on its wheels' spins (none without a
    /// mover).
    pub fn turn_spinners(&mut self, dt: f32) {
        if let Some(drive) = self.drive.as_ref() {
            for (k, spinner) in self.spinners.iter_mut().enumerate() {
                spinner.step(drive.wheel_spin(k), dt);
            }
        }
    }

    /// Its role as racer `racer` of `cars` (the player racer 0): the frame it
    /// plans on, its skill row and the field's pace; `route` whether the
    /// race has a race route (`0x88F2BE`).
    pub fn role(&self, racer: usize, cars: usize, pace: f32, route: bool) -> Role {
        Role {
            slot: racer,
            cars,
            skill: self.skill,
            pace,
            route,
        }
    }

    /// Makes its mover and racer on its slot (`ai_test_race::Opponent::new`);
    /// whether it could be made.
    #[allow(clippy::too_many_arguments)]
    pub fn make(
        &mut self,
        globalb: &[u8],
        normalisers: &crate::car_ratings::Normalisers,
        car: Car,
        mode: Mode,
        file: Arc<RouteFile>,
        grid: ([f32; 3], f32),
        seed: u32,
        role: Role,
        ground: &dyn Ground,
    ) -> bool {
        self.drive = Opponent::new(
            globalb,
            car.record,
            car.model,
            car.name,
            mode,
            file,
            grid,
            car.half,
            normalisers,
            car.full,
            seed,
            role,
            ground,
        );
        self.drive.is_some()
    }

    /// Its progress in the race's own laps (`0x5F7EC0`'s progress, which
    /// the race's close projects a finish from): its route progress less
    /// the laps its grid stood behind the line, as [`laps_done`] counts
    /// them. Until 2026-10-11 the close took the route progress, a lap high
    /// on a circuit whose grid stands behind its line, and projected a
    /// racer still running a time under the winner's (run 0178).
    pub fn race_progress(&self) -> f32 {
        let behind = self.at_go.map_or(0, |at_go| {
            self.progress.lap - laps_done(at_go, self.progress.lap)
        });
        self.standing - behind as f32
    }

    /// `0x604932` after the world's contact, beside `0x604740`'s own test
    /// (`no_ground::route_check`): its place on the race's route more than
    /// 5000 m from the route's point asks its reset; more than 300 m, on the
    /// world's 60th frame (`frame`, `0x7FB724`), the place's point is
    /// forgotten, so the next projection seeks over every route
    /// (`0x5DA3D0`). With no route, or off every route, the point is where
    /// it was asked and nothing is done. Whether it asked the reset.
    pub fn route_check(&mut self, frame: i64) -> bool {
        let Some(drive) = self.drive.as_mut() else {
            return false;
        };
        match crate::no_ground::route_check(
            frame,
            drive.mover() != 0,
            self.place.query(),
            self.place.point,
        ) {
            crate::no_ground::RouteCheck::Reset => {
                drive
                    .racer
                    .recovery
                    .ask(crate::ai_controller::ResetCause::LostRoute);
                true
            }
            crate::no_ground::RouteCheck::Seek => {
                self.place.forget();
                false
            }
            crate::no_ground::RouteCheck::Keep => false,
        }
    }

    /// Back on its slot with its race to run again (`0x603EB0` case 1).
    pub fn reset(&mut self, ground: &dyn Ground) {
        if let Some(drive) = self.drive.as_mut() {
            drive.reset(ground);
        }
        self.clock = 0.0;
        self.place = Place::default();
        self.progress = Progress::default();
        self.at_go = None;
        self.previous = None;
        self.laps = 0;
        self.standing = 0.0;
        self.rate = 0.0;
        self.rated = None;
        self.refill_at = 0;
        self.refill_percent = 0.0;
    }

    /// One frame in free roam, an ambient racer's (S13): the racer and its
    /// mover move with no race about them, its race type `race_type` (0 free
    /// roam, 7 an outrun, `0x89E7B0`), in an outrun its rank `place`
    /// (`+0x0A`) and the career's stage (the outrun's road speed). Its
    /// controller is live: the racer update plans only while the race's
    /// status is (`0x5EEEF0` at `0x42C2E9`), and free roam's racers drive,
    /// so its stage is 4. No route, laps, refill or finish; its race over
    /// once its outrun has a result (`finished`, `+0x998`), and parked
    /// (`parked`) from that result (the Park goal, `0x60710C`) until the
    /// outrun's end puts it back on the road goal (`0x42CD60`).
    #[allow(clippy::too_many_arguments)]
    pub fn roam(
        &mut self,
        dt: f32,
        race_type: i32,
        place: i32,
        career_stage: Option<i32>,
        finished: bool,
        parked: bool,
        ground: &dyn Ground,
    ) -> Step {
        let Some(drive) = self.drive.as_mut() else {
            return Step::default();
        };
        let logged = (self.clock / 5.0) as i32;
        self.clock += dt;
        let mut step = Step {
            five_seconds: (self.clock / 5.0) as i32 > logged,
            ..Step::default()
        };
        drive.parked = parked;
        drive.standing = ai_test_race::RaceStanding {
            race_type,
            finished,
            catchup: crate::ai_controller::CatchUp {
                place,
                ..crate::ai_controller::CatchUp::default()
            },
            career_stage,
            ..ai_test_race::RaceStanding::default()
        };
        let before = drive.racer.action.as_ref().map(|a| (a.kind, a.start));
        drive.frame(dt, self.clock, 4, -self.clock, ground);
        step.nitrous = drive.nitrous_event.take();
        step.action = drive
            .racer
            .action
            .as_ref()
            .filter(|a| Some((a.kind, a.start)) != before)
            .map(|a| (a.kind, a.target));
        self.turn_spinners(dt);
        step
    }

    /// One frame as racer `racer` of the standings: the racer and its mover
    /// move, its place on the route and its laps follow, and it finishes on
    /// crossing a drag's finish line forward (`0x42FC60`'s checkpoint) or on
    /// making the run's laps (`0x606CB0`'s code 1, `0x5EEF70`'s ordinal). A
    /// drift's racers finish their laps too (N32: the first starts the
    /// countdown), though a drift's place is its points' (`0x56DD90`). Once
    /// it has a result it parks (N30). The standings are the
    /// caller's to sort once every entrant has stepped, on [`Self::standing`].
    pub fn step(
        &mut self,
        frame: &Frame,
        racer: usize,
        standings: &mut Standings,
        ground: &dyn Ground,
    ) -> Step {
        let mut step = self.advance(frame, racer, standings, ground);
        step.settle(racer, standings);
        step
    }

    /// [`Self::step`] but its finish's ordinal, [`Step::settle`]'s to give
    /// (ours, item 62: the racers' steps on the spare cores). It reads the
    /// standings for its own place and result alone, and another racer's
    /// finish changes neither before the sort, so the racers of a frame come
    /// to the same whatever order, and on whatever threads, they are
    /// advanced, once they are settled in their order.
    pub fn advance(
        &mut self,
        frame: &Frame,
        racer: usize,
        standings: &Standings,
        ground: &dyn Ground,
    ) -> Step {
        let Some(drive) = self.drive.as_mut() else {
            return Step::default();
        };
        let logged = (self.clock / 5.0) as i32;
        self.clock += frame.dt;
        let mut step = Step {
            five_seconds: (self.clock / 5.0) as i32 > logged,
            ..Step::default()
        };
        // `0x5EF2E0`: the countdown's seconds left, or since the go, negated
        // (N76 T03: since the go, not since the clock began, which counts
        // the countdown too).
        let countdown = frame
            .countdown
            .unwrap_or(-crate::race_board::tick_seconds(frame.elapsed));
        // Its finish on the race's clock (`0x606F7B`: its finish
        // checkpoint's stamp less `race+0x10`, each rounded to 0.01 s).
        let stamped = crate::race_board::hundredths(frame.elapsed);
        // A racer with a result parks (N30): over the line, or finished at
        // the race's close.
        drive.parked = standings.has_finished(racer);
        // What its controller reads of the race (item 180): a race, its
        // coordinate on the race's route and the route's length on a loop,
        // its progress's speed along it, and its result.
        drive.standing = ai_test_race::RaceStanding {
            race_type: 1,
            route: self.place.coordinate,
            looped: frame
                .route
                .filter(|(route, _)| route.looped)
                .map(|(route, _)| route.total),
            // A drag's on its own race route (`0x57A6CB`): its participant's
            // rate is kept there as on any (`0x5F7C30`), where the port read
            // none and so 0, and the slow window reset its racers at speed.
            progress_speed: frame
                .route
                .or(frame.drag_route)
                .map(|(route, _)| (f64::from(self.rate).abs() * f64::from(route.total)) as f32),
            finished: standings.has_finished(racer),
            catchup: crate::ai_controller::CatchUp {
                laps: i32::from(frame.setup.laps),
                sprint: frame.setup.sprint(),
                length: frame.route.map_or(0.0, |(route, _)| route.total),
                progress: self.progress.value,
                place: standings.place(racer) as i32,
                ..frame.catchup
            },
            career_stage: None,
            track: frame.setup.track as i32,
            backward: frame.setup.backward,
        };
        let before = drive.racer.action.as_ref().map(|a| (a.kind, a.start));
        match self.remote.as_ref() {
            Some(input) => {
                drive.remote_frame(frame.dt, self.clock, !frame.holding, input, ground);
            }
            None => drive.frame(
                frame.dt,
                self.clock,
                if frame.holding { 3 } else { 4 },
                countdown,
                ground,
            ),
        }
        // Whether this console judges its finish.
        let judged = self.remote.is_none();
        for (k, spinner) in self.spinners.iter_mut().enumerate() {
            spinner.step(drive.wheel_spin(k), frame.dt);
        }
        step.nitrous = drive.nitrous_event.take();
        step.action = drive
            .racer
            .action
            .as_ref()
            .filter(|a| Some((a.kind, a.start)) != before)
            .map(|a| (a.kind, a.target));
        let p = drive.position();
        let at = [p[0], p[1]];
        let setup = frame.setup;
        // A drag's finish and its progress, its share on the drag's route
        // between the lines (N84: `0x5EE9B0` over `+0x8F8`), or the
        // strip's (`strip_progress`) with none.
        if setup.mode == Mode::Drag {
            self.standing = match frame.drag_route {
                Some((route, checkpoints)) => {
                    route.project(&mut self.place, at);
                    // Its finish the route's progress over the finish's
                    // checkpoint (`0x5F7C30`, `0x5EE150`), as any sprint's:
                    // a drag is race kind 1 with the sprint flag
                    // (`0x4FEFF0`), its checkpoints the lines projected
                    // (`0x5EE620`), and it finishes at the race's laps
                    // (`0x6076D0`'s last branch). Until 2026-12-10 the
                    // finish marker's facing: the backward drags' finish is
                    // their forward start's marker, facing back up the
                    // strip, and their racers never finished.
                    self.progress.update(route, checkpoints, &self.place);
                    if judged
                        && !standings.has_finished(racer)
                        && self.progress.most >= i32::from(setup.laps.max(1))
                    {
                        step.crossed = Some(stamped);
                    }
                    let share = crate::race_route::Progress::fraction(
                        route,
                        checkpoints,
                        self.place.percent(),
                    );
                    // Its rate on the drag's route (`0x5F7E74`): the share
                    // is the progress's part past its lap count, which
                    // changes only at the finish, where it has its result.
                    smooth_rate(&mut self.rate, &mut self.rated, share, frame.dt);
                    share
                }
                None => {
                    // No drag route: the finish line, forward (ours).
                    if let (Some(before), Some(finish)) =
                        (self.previous, frame.track.finish.as_ref())
                    {
                        if judged
                            && !standings.has_finished(racer)
                            && finish.crossing(before, at) == Some(true)
                        {
                            step.crossed = Some(stamped);
                        }
                    }
                    strip_progress(frame.track, at)
                }
            };
        }
        self.previous = Some(at);
        // Its laps on the race's route (`0x5F7C30`).
        if let Some((route, checkpoints)) = frame.route {
            route.project(&mut self.place, at);
            self.progress.update(route, checkpoints, &self.place);
            smooth_rate(
                &mut self.rate,
                &mut self.rated,
                self.progress.value,
                frame.dt,
            );
            if !frame.holding && self.at_go.is_none() {
                self.at_go = Some(self.progress.value);
            }
            self.laps = self
                .at_go
                .map_or(0, |at_go| laps_done(at_go, self.progress.lap));
            // The shared racer update's refill (`0x6016A0`, N57b B12): its
            // progress along the route a second at a time, half a bottle a
            // lap's percent (none in a drag), the refill on as the
            // player's (`0x89E7E7`).
            let tick = (self.clock * 4000.0) as u32;
            let percent = self.place.percent();
            if !frame.holding {
                if self.refill_at == 0 {
                    self.refill_at = tick.max(1);
                    self.refill_percent = percent;
                } else if let Some(share) = ai_nitrous::refill(
                    true,
                    2,
                    self.refill_at,
                    tick,
                    route.percent_delta(percent, self.refill_percent),
                    setup.mode == Mode::Drag,
                ) {
                    drive.nitrous.bottle.refill_by(share);
                    self.refill_percent = percent;
                    self.refill_at = tick;
                }
            }
            // What its nitrous reads of the finish (`0x416F70`): the last
            // lap (ours: the laps made, one short of the race's) and the
            // route percent past the start checkpoint (`0x5D5D10`).
            drive.finish = ai_nitrous::Finish {
                last_lap: self.laps + 1 == i32::from(setup.laps),
                delta: route.percent_delta(self.place.percent(), checkpoints.start),
            };
            if setup.mode != Mode::Drag {
                self.standing = self.progress.value;
            }
            // A drift's racers finish their laps too: the first to finish
            // starts the countdown (N32, `0x606FA4`); the place is the
            // points'.
            if judged && !standings.has_finished(racer) && self.laps >= i32::from(setup.laps) {
                step.crossed = Some(stamped);
            }
        }
        step
    }

    /// The runlog's line for its nitrous beginning or letting go (item 89).
    pub fn nitrous_line(&self, event: ai_nitrous::Event) -> String {
        let Some(drive) = self.drive.as_ref() else {
            return format!("{} not on the grid", self.car);
        };
        let bottle = &drive.nitrous.bottle;
        format!(
            "{} nitrous {} at {:.1} s: fill {:.2} ({:.1} s of {:.1} left), stage {}, gear {}, {:.0} rpm, {:.0} km/h, lane {}, lap {}, progress {:.3}",
            self.car,
            match event {
                ai_nitrous::Event::Started => "on",
                ai_nitrous::Event::Stopped => "off",
            },
            self.clock,
            bottle.fill(),
            bottle.charge(),
            bottle.setup().capacity,
            bottle.stage(),
            drive.nitrous_gear(),
            drive.rpm(),
            drive.speed() * 3.6,
            drive.racer.request.lane,
            self.laps,
            self.progress.value,
        )
    }

    /// The runlog's line about it, as the race stands.
    /// Its line for the run log. The gear is `C+0x434`'s on every mover
    /// ([`gear_label`]: the mellow and belt movers count reverse 0 and
    /// neutral 1, the full car -1 and 0, which runs 0265 to 0284 read as
    /// "neutral" when a racer reversed); the target is the action's, so
    /// Get Unstuck's -15 m/s (`0x7836D8`, `0x420940`) on its take.
    pub fn status(&self) -> String {
        let Some(drive) = self.drive.as_ref() else {
            return format!("{} not on the grid", self.car);
        };
        let p = drive.position();
        format!(
            "{} {:.0} s: {:.1} {:.1} {:.1}, {:.0} km/h, mover {}, gear {}, {:.0} rpm, node {:?}, lane {}, wheels down {}, target {:.0} km/h, handbrake {:.2}, lap {}, progress {:.3}",
            self.car,
            self.clock,
            p[0],
            p[1],
            p[2],
            drive.speed() * 3.6,
            drive.mover(),
            gear_label(drive.nitrous_gear()),
            drive.rpm(),
            drive.racer.route.node,
            drive.racer.request.lane,
            drive.wheels_down(),
            drive.racer.target_speed * 3.6,
            drive.handbrake,
            self.laps,
            self.progress.value,
        )
    }

    /// What its planning did this frame, for a slow step's line; nothing on
    /// a frame it only drove.
    pub fn plan_note(&self) -> String {
        let Some(racer) = self.drive.as_ref().map(|drive| &drive.racer) else {
            return String::new();
        };
        if !racer.full_plan {
            return String::new();
        }
        format!(
            ", planned: action {}, {} paths, {} states searched",
            racer.action.as_ref().map_or(0, |action| action.kind),
            racer.work.paths,
            racer.work.states
        )
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::career::Catalogue;

    fn game_file(path: &str) -> Option<Vec<u8>> {
        std::fs::read(format!("../{path}")).ok()
    }

    fn exists(name: &str) -> bool {
        game_file(&format!("nfsu2/CARS/{name}/GEOMETRY.BIN")).is_some()
    }

    fn data() -> Option<(Vec<u8>, Catalogue)> {
        let globalb = game_file("nfsu2/GLOBAL/GLOBALB.BUN")?;
        let catalogue = Catalogue::parse(&globalb)?;
        Some((globalb, catalogue))
    }

    /// `0x5132E0` over the stages' own values (`0x34A18`: 0 to 1 over 5
    /// races at stage 1, 4 to 8 over 40 at stage 4, 8 to 10 over 47 at 5).
    #[test]
    fn the_stage_skill_runs_over_its_races() {
        let Some((_, catalogue)) = data() else {
            return;
        };
        let stage = |n: usize| &catalogue.stages[n];
        assert_eq!(stage(1).skill, [0.0, 1.0]);
        assert_eq!(stage(4).skill_races, 40);
        assert_eq!(stage_skill(stage(1), 0), 0.0);
        assert!((stage_skill(stage(1), 2) - 0.4).abs() < 1e-6);
        assert_eq!(stage_skill(stage(4), 10), 5.0);
        assert_eq!(stage_skill(stage(4), 40), 8.0);
        // Past the count, the last value.
        assert_eq!(stage_skill(stage(4), 41), 8.0);
        assert_eq!(stage_skill(stage(5), 0), 8.0);
        assert_eq!(stage_skill(stage(5), 47), 10.0);
    }

    /// R4's constructor on its own tables: a selector-3 opponent at skill 0
    /// gets the player's model's first row's rating and at 10 its last; a
    /// selector-1 opponent fitted to a fully built player's car carries more
    /// performance parts than to a stock one, and the player's nitrous tier.
    #[test]
    fn an_opponents_parts_follow_its_selector() {
        let Some((globalb, _)) = data() else {
            return;
        };
        let tables = crate::ai_opponent_car::RatingTables::from_globalb(&globalb).unwrap();
        let shop = crate::car_upgrades::Shop::parse(&globalb).unwrap();
        let (player_model, model) = (3usize, 14usize);
        let rows = &tables.tables[player_model];
        let resolve = |_: &[u32]| 0.5;
        let fit = |selector: u8, rating: f32, skill: f32, nitrous_tier: usize| {
            let player = PlayerRating {
                model: player_model,
                rating,
                handling: 0.5,
                nitrous_tier,
            };
            opponent_parts(
                &tables, &shop, model, selector, &player, skill, false, &resolve,
            )
            .expect("parts")
        };
        let low = fit(3, 0.0, 0.0, 0);
        let high = fit(3, 0.0, 10.0, 0);
        assert!(high.len() > low.len(), "{low:?} {high:?}");
        let stock = fit(1, rows[0].rating, 0.0, 0);
        let built = fit(1, rows[rows.len() - 1].rating, 0.0, 3);
        assert!(built.len() > stock.len(), "{stock:?} {built:?}");
        // The keep-your-preset selector fits nothing.
        let player = PlayerRating {
            model: player_model,
            rating: 0.0,
            handling: 0.5,
            nitrous_tier: 0,
        };
        assert!(opponent_parts(&tables, &shop, model, 2, &player, 5.0, false, &resolve).is_none());
    }

    /// A racer's progress in the race's laps (run 0178): a circuit's grid
    /// behind its line (the route's 0.9743) counts its first crossing into
    /// the race, a sprint's grid (a share under 0) nothing.
    #[test]
    fn a_racers_progress_is_counted_in_the_races_laps() {
        let pick = Pick {
            slot: 0,
            driver: String::new(),
            model: 0,
            car: String::new(),
            skill: 4,
            seed: 1,
            look_seed: 1,
            preset: false,
            selector: 3,
            wanted: 4.0,
        };
        let mut entrant = Entrant::new(1, &pick);
        entrant.at_go = Some(0.9743);
        entrant.progress.lap = 4;
        entrant.standing = 4.127;
        assert!((entrant.race_progress() - 3.127).abs() < 1e-5);
        entrant.at_go = Some(-0.02);
        entrant.progress.lap = 0;
        entrant.standing = 0.6;
        assert!((entrant.race_progress() - 0.6).abs() < 1e-6);
        entrant.at_go = None;
        assert!((entrant.race_progress() - 0.6).abs() < 1e-6);
    }

    fn race(catalogue: &Catalogue, globalb: &[u8], name: &str) -> Race {
        let index = catalogue
            .events
            .iter()
            .position(|event| event.name == name)
            .unwrap_or_else(|| panic!("no event {name}"));
        Race::of(catalogue, globalb, index).unwrap_or_else(|| panic!("no race {name}"))
    }

    /// The pace table and the skill byte: the event's table row, normal's
    /// difficulty byte, never below zero.
    /// The log's gear: R, N, 1 up from `C+0x434`.
    #[test]
    fn the_log_names_the_gear() {
        assert_eq!(
            [0, 1, 2, 7].map(gear_label),
            ["R", "N", "1", "6"].map(String::from)
        );
    }

    #[test]
    fn the_pace_and_skill_come_from_the_event() {
        assert_eq!([0, 1, 2, 3].map(pace), PACE);
        assert_eq!((pace(-1), pace(9)), (0.93, 1.0));
        let slot = |skills| OpponentSlot {
            name: "Ryan".to_string(),
            selector: 3,
            skill: 0,
            car: 0,
            skills,
            behavior: 1,
        };
        // Each difficulty its own byte (`0x5261E6`).
        assert_eq!(skill(&slot([1, 5, 8]), 0), 1);
        assert_eq!(skill(&slot([1, 5, 8]), 1), 5);
        assert_eq!(skill(&slot([1, 5, 8]), 2), 8);
        assert_eq!(skill(&slot([1, 5, 8]), 9), 8);
        assert_eq!(skill(&slot([0, -3, 9]), 1), 0);
    }

    /// The catalogue's slots as the research counts them: 679 of them, 672
    /// asking for a drawn car and seven naming a preset; the `0x783A28`
    /// table has the values the executable holds.
    #[test]
    fn the_catalogues_slots_are_random_but_seven() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let random = bstring_hash("RANDOM");
        let slots: Vec<&OpponentSlot> = catalogue
            .events
            .iter()
            .flat_map(|event| &event.opponents)
            .collect();
        assert_eq!(slots.len(), 679);
        let named: Vec<&&OpponentSlot> = slots.iter().filter(|slot| slot.car != random).collect();
        assert_eq!(named.len(), 7);
        // Every named car is a preset with a model the table holds.
        let models: Vec<String> = named
            .iter()
            .map(|slot| {
                let (model, name) = preset_model(&globalb, slot.car)
                    .unwrap_or_else(|| panic!("preset {:#x} not found", slot.car));
                assert_eq!(
                    crate::car_suspension::car_index(&globalb, &name),
                    Some(model as u32)
                );
                name
            })
            .collect();
        println!("the seven presets' cars: {models:?}");
        let mut sorted = models.clone();
        sorted.sort();
        assert_eq!(
            sorted,
            ["3000GT", "CELICA", "G35", "GTO", "MUSTANGGT", "RX8", "TT"]
        );
        // The selectors that occur, and the skill bytes the drivers take.
        assert!(slots.iter().all(|slot| matches!(slot.selector, 1 | 3)));
        assert!(slots
            .iter()
            .all(|slot| (0..3).all(|d| (0..=9).contains(&skill(slot, d)))));
        // Harder never easier, and every driver's Block selector 1
        // (`+0x902`).
        assert!(slots
            .iter()
            .all(|slot| slot.skills[0] <= slot.skills[1] && slot.skills[1] <= slot.skills[2]));
        assert!(slots.iter().all(|slot| slot.behavior == 1));
        // The pace table's values as the executable holds them (`.rdata`,
        // read from the 1.2 build).
        assert_eq!(
            PACE.map(f32::to_bits),
            [0.93f32, 0.97, 1.0, 1.0].map(f32::to_bits)
        );
        // The tables the events use are the first, second and fourth rows.
        assert!(catalogue
            .events
            .iter()
            .all(|event| matches!(event.driver_table, 0 | 1 | 3)));
    }

    /// A circuit with three opponents: three cars, each drawn on its own;
    /// the first three of the five of an event that has five;
    /// `most` limits them; each its skill row from its slot.
    #[test]
    fn a_field_has_the_events_opponents() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let three = race(&catalogue, &globalb, "S2_CIRCUIT_2");
        assert_eq!(three.slots.len(), 3);
        let player = 3;
        let picks = choose(
            &globalb,
            &three,
            player,
            -1.0,
            -1.0,
            0x1234_5678,
            MOST,
            &exists,
        );
        println!("{picks:#?}");
        assert_eq!(picks.len(), 3);
        for (index, pick) in picks.iter().enumerate() {
            assert_eq!(pick.slot, index);
            assert_eq!(pick.driver, three.slots[index].name);
            assert_eq!(pick.skill, skill(&three.slots[index], difficulty()));
            assert!(exists(&pick.car) && !pick.preset);
        }
        // The same seed gives the same field; another, another.
        assert_eq!(
            choose(
                &globalb,
                &three,
                player,
                -1.0,
                -1.0,
                0x1234_5678,
                MOST,
                &exists
            ),
            picks
        );
        let other = choose(
            &globalb,
            &three,
            player,
            -1.0,
            -1.0,
            0x0BAD_F00D,
            MOST,
            &exists,
        );
        assert_ne!(
            other.iter().map(|pick| pick.model).collect::<Vec<_>>(),
            picks.iter().map(|pick| pick.model).collect::<Vec<_>>()
        );
        // The Developer setting: none, one, two.
        assert!(choose(&globalb, &three, player, -1.0, -1.0, 7, 0, &exists).is_empty());
        let one = choose(
            &globalb,
            &three,
            player,
            -1.0,
            -1.0,
            0x1234_5678,
            1,
            &exists,
        );
        assert_eq!(one, picks[..1]);
        assert_eq!(
            choose(
                &globalb,
                &three,
                player,
                -1.0,
                -1.0,
                0x1234_5678,
                2,
                &exists
            ),
            picks[..2]
        );
        // An event with five slots brings its first three.
        let five = catalogue
            .events
            .iter()
            .find(|event| event.opponents.len() == 5)
            .map(|event| Race::of(&catalogue, &globalb, event.index).unwrap())
            .expect("an event with five opponents");
        let picks = choose(&globalb, &five, player, -1.0, -1.0, 5, MOST, &exists);
        assert_eq!(picks.len(), 3);
        assert_eq!(picks[2].slot, 2);
    }

    /// An SUV race draws from the three SUVs.
    #[test]
    fn an_suv_race_draws_suvs() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let event = catalogue
            .events
            .iter()
            .find(|event| event.suv == 1 && event.opponents.len() >= 3)
            .expect("an SUV event");
        let race = Race::of(&catalogue, &globalb, event.index).unwrap();
        assert!(race.suv);
        let picks = choose(&globalb, &race, 3, -1.0, -1.0, 0xABCD_EF01, MOST, &exists);
        assert_eq!(picks.len(), 3);
        for pick in &picks {
            assert!([8, 9, 10].contains(&pick.model), "{}", pick.car);
        }
    }

    /// Every named preset builds its model's car: the event that names a
    /// preset gets that car in that slot, ahead of any drawn one.
    #[test]
    fn a_slot_naming_a_preset_gets_its_car() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let random = bstring_hash("RANDOM");
        let mut seen = 0;
        for event in &catalogue.events {
            if event.opponents.iter().all(|slot| slot.car == random) {
                continue;
            }
            let race = Race::of(&catalogue, &globalb, event.index).unwrap();
            for pick in choose(&globalb, &race, 3, -1.0, -1.0, 9, 5, &exists) {
                let slot = &race.slots[pick.slot];
                if slot.car != random {
                    let (model, name) = preset_model(&globalb, slot.car).unwrap();
                    println!("{} slot {}: {name}", event.name, pick.slot);
                    assert!(pick.preset && pick.model == model && pick.car == name);
                    seen += 1;
                }
            }
        }
        assert_eq!(seen, 7);
    }

    struct Flat(f32);

    impl Ground for Flat {
        fn under(&self, _point: [f32; 3]) -> Option<(f32, [f32; 3])> {
            Some((self.0, [0.0, 0.0, 1.0]))
        }
    }

    /// What a field's racer is made from (`Entrant::make`): the race's
    /// files, its track's grid and the field's size and pace.
    struct Field<'a> {
        globalb: &'a [u8],
        normalisers: &'a crate::car_ratings::Normalisers,
        file: &'a Arc<RouteFile>,
        track: &'a Track,
        cars: usize,
        pace: f32,
    }

    impl Field<'_> {
        /// `pick`'s car made on `entrant`'s grid slot as that racer of the
        /// field, the canon size, on the mellow mover.
        fn make(&self, entrant: &mut Entrant, pick: &Pick, ground: &dyn Ground) -> bool {
            let at = crate::car_suspension::find_record(self.globalb, &pick.car).unwrap();
            let record = &self.globalb[at..at + crate::car_suspension::RECORD_STRIDE];
            let role = entrant.role(entrant.grid, self.cars, self.pace, true);
            entrant.make(
                self.globalb,
                self.normalisers,
                Car {
                    model: pick.model,
                    name: &pick.car,
                    record,
                    half: [0.9, 2.2],
                    full: None,
                },
                Mode::Circuit,
                Arc::clone(self.file),
                self.track.grid[entrant.grid],
                pick.seed,
                role,
                ground,
            )
        }
    }

    /// A race of three opponents on flat ground at the grid's height: one
    /// lap of `number` in `region`'s files (`event`'s field, against the
    /// canon 240SX), the cars made on grid slots 1 to 3 and held through a
    /// countdown, then round the route to the line. Returns the race's
    /// route length, who finished in what order, and the standings, the
    /// player (who never moves) having not crossed.
    fn field_race(
        region: &str,
        number: u32,
        event: &str,
        sprint: bool,
        backward: bool,
    ) -> Option<(f32, Vec<(usize, u8, f32)>, Standings, Vec<Entrant>, Track)> {
        let (globalb, catalogue) = data()?;
        let dir = format!("nfsu2/TRACKS/ROUTES{region}");
        let way = if backward { "B" } else { "F" };
        let (routes, paths, markers) = (
            game_file(&format!("{dir}/Routes{number}{way}.bin"))?,
            game_file(&format!("{dir}/Paths{number}.bin"))?,
            game_file(&format!("{dir}/TrackPosMarkersAll.bin"))?,
        );
        let track = Track::raced(
            &crate::test_track::parse_markers(&markers),
            number,
            backward,
        )
        .expect("its markers");
        // A sprint runs from its start line to its finish line.
        let setup = if sprint {
            crate::test_track::career(1, false, number, 1, true, backward)
        } else {
            Setup {
                laps: 1,
                backward,
                ..crate::test_track::setup(0)
            }
        };
        let active =
            crate::race_barriers::group_names(number as u16).map(|name| bstring_hash(&name));
        let route = RaceRoute::build_way(
            crate::race_route::Paths::parse(&paths).expect("its paths"),
            number as u16,
            &active,
            backward,
        )
        .expect("its route");
        let checkpoints = Checkpoints::of(
            &route,
            Some(track.start.point),
            track.finish.map(|line| line.point),
        );
        let file = Arc::new(crate::ai_route::parse_route_file(&routes).expect("its lines"));
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        // The route's own heights under the cars (item 180: the racers'
        // locator weighs a height ten times a metre across).
        let ground = crate::ai_racer::route_surface::RouteSurface::of(&file);

        let race = race(&catalogue, &globalb, event);
        let picks = choose(&globalb, &race, 3, -1.0, -1.0, 0x1234_5678, MOST, &exists);
        assert_eq!(picks.len(), 3);
        let pace = pace(race.driver_table);
        let field = Field {
            globalb: &globalb,
            normalisers: &normalisers,
            file: &file,
            track: &track,
            cars: picks.len() + 1,
            pace,
        };
        let mut entrants: Vec<Entrant> = Vec::new();
        for (index, pick) in picks.iter().enumerate() {
            let mut entrant = Entrant::new(index + 1, pick);
            assert!(field.make(&mut entrant, pick, &ground));
            entrants.push(entrant);
        }
        let mut standings = Standings::new(1 + entrants.len());
        let dt = 1.0 / 60.0;
        let mut finished = Vec::new();
        let mut game = 0.0f32;
        let mut stepping = std::time::Duration::ZERO;
        let mut steps = 0u32;
        // The countdown's three seconds, the cars held, then the race.
        for frame in 0..(60 * 400) {
            let holding = game < 3.0;
            let step = Frame {
                dt,
                holding,
                countdown: holding.then(|| 3.0 - game),
                elapsed: crate::race_board::race_ticks(game - 3.0),
                setup: &setup,
                track: &track,
                route: Some((&route, &checkpoints)),
                drag_route: None,
                catchup: crate::ai_controller::CatchUp::default(),
            };
            // The cars about each racer (item 180); the player, who never
            // moves, is not on the road.
            let tick = (entrants.first().map_or(0.0, |e| e.clock) * 4000.0) as u32;
            let about = others(&entrants, None, tick);
            for (index, entrant) in entrants.iter_mut().enumerate() {
                if let Some(drive) = entrant.drive.as_mut() {
                    drive.others.clone_from(&about);
                }
                let mut spinners = entrant.spinners;
                let started = std::time::Instant::now();
                let result = entrant.step(&step, index + 1, &mut standings, &ground);
                stepping += started.elapsed();
                steps += 1;
                // Its spinners one `0x5ECAC0` step of the frame's time on
                // the wheels' spins its mover left (`0x6012B0` after the
                // mover's frame): once a frame, never twice or on another
                // time.
                let drive = entrant.drive.as_ref().expect("its mover");
                for (k, spinner) in spinners.iter_mut().enumerate() {
                    spinner.step(drive.wheel_spin(k), dt);
                }
                assert_eq!(entrant.spinners, spinners, "{} frame {frame}", entrant.car);
                if let Some((ordinal, ticks)) = result.finished {
                    let clock = crate::race_board::tick_seconds(ticks);
                    println!(
                        "{} finished {ordinal} at {clock:.1} s, {} laps",
                        entrant.car, entrant.laps
                    );
                    // On the race's clock from the go: its own clock, which
                    // ran through the countdown's 3 s, less those (run 0196's
                    // Mark read 49.0 s on its own, ahead of the player's
                    // 49.07 s from its crossing though 4 s behind it).
                    assert!(
                        (entrant.clock - 3.0 - clock).abs() < 0.05,
                        "{} against {clock}",
                        entrant.clock
                    );
                    assert_eq!(ticks % 40, 0, "{ticks}");
                    finished.push((index + 1, ordinal, clock));
                }
                if frame % 3000 == 0 {
                    println!("{}", entrant.status());
                }
            }
            let mut values = vec![0.0];
            values.extend(entrants.iter().map(|entrant| entrant.standing));
            standings.sort(&values);
            game += dt;
            if finished.len() == entrants.len() {
                break;
            }
        }
        println!(
            "{:.1} us a frame for each of the {} racers on this host (the Vita's core is some twenty times slower)",
            stepping.as_secs_f64() * 1e6 / f64::from(steps),
            entrants.len()
        );
        println!(
            "route {:.0} m; finishes {finished:?}; places {:?}",
            route.total,
            (0..4)
                .map(|racer| standings.place(racer))
                .collect::<Vec<_>>()
        );
        Some((route.total, finished, standings, entrants, track))
    }

    /// What a field's race must have done: every opponent finishing the lap,
    /// the ordinals one to three in the order they crossed, the standings
    /// agreeing, the player (who has not crossed) taking fourth when it
    /// does, and a restart putting each back on its slot.
    fn check_the_field(
        finished: Vec<(usize, u8, f32)>,
        mut standings: Standings,
        mut entrants: Vec<Entrant>,
        track: &Track,
    ) {
        assert_eq!(finished.len(), 3, "every opponent finishes the lap");
        let ordinals: Vec<u8> = finished.iter().map(|&(_, ordinal, _)| ordinal).collect();
        assert_eq!(ordinals, [1, 2, 3]);
        assert!(finished.windows(2).all(|pair| pair[0].2 <= pair[1].2));
        for &(racer, ordinal, _) in &finished {
            assert_eq!(standings.place(racer), u32::from(ordinal));
        }
        assert_eq!(standings.place(0), 4);
        assert_eq!(standings.finished(0), 4);
        // Each did the lap, from behind or on the line, on its own slot.
        assert!(entrants.iter().all(|entrant| entrant.laps >= 1));
        let grid: Vec<usize> = entrants.iter().map(|entrant| entrant.grid).collect();
        assert_eq!(grid, [1, 2, 3]);
        // Each one's spinners turned on its wheels (`0x5ECAC0`), still
        // running down behind a racer parked past the line.
        let turned: Vec<[crate::car_rims::Spinner; 4]> =
            entrants.iter().map(|entrant| entrant.spinners).collect();
        assert!(
            turned.iter().flatten().all(|spinner| spinner.speed > 0.0),
            "{turned:?}"
        );
        let ground = Flat(track.grid[1].0[2]);
        for entrant in &mut entrants {
            entrant.reset(&ground);
            assert_eq!(
                (entrant.clock, entrant.laps, entrant.standing),
                (0.0, 0, 0.0)
            );
            assert!(entrant.at_go.is_none() && entrant.previous.is_none());
        }
        let back = entrants[1].drive.as_ref().unwrap().position();
        let slot = track.grid[2].0;
        assert!((back[0] - slot[0]).hypot(back[1] - slot[1]) < 0.01);
        // The reset keeps the spinners' turn (`0x5F52C0`); a recycle's is
        // `a_racers_spinners_run_down_on_its_own_wheels`.
        let kept: Vec<[crate::car_rims::Spinner; 4]> =
            entrants.iter().map(|entrant| entrant.spinners).collect();
        assert_eq!(kept, turned);
    }

    /// Three opponents race the speedway (4705, Region G) for one lap from
    /// its second, third and fourth grid slots.
    #[test]
    fn three_opponents_race_the_speedway() {
        let Some((_, finished, standings, entrants, track)) =
            field_race("L4RG", 4705, "S2_CIRCUIT_2", false, false)
        else {
            return;
        };
        check_the_field(finished, standings, entrants, &track);
    }

    /// `0x604932` for a racer on Bayview's Short Circuit #4 (4014): its place
    /// asked for 20 km off the city lies over 5000 m from the route's point,
    /// which asks its reset, spent by its next frame with the cause noted;
    /// over 300 m and under 5000, its point is forgotten on the world's 60th
    /// frame alone, so the next projection seeks over every route.
    #[test]
    fn a_racer_far_from_its_route_is_reset_and_its_place_sought_again() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let number = 4014;
        let (Some(routes), Some(paths), Some(markers)) = (
            game_file(&format!("nfsu2/TRACKS/ROUTESL4RA/Routes{number}F.bin")),
            game_file(&format!("nfsu2/TRACKS/ROUTESL4RA/Paths{number}.bin")),
            game_file("nfsu2/TRACKS/ROUTESL4RA/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let track = Track::raced(&crate::test_track::parse_markers(&markers), number, false)
            .expect("its markers");
        let setup = Setup {
            laps: 1,
            ..crate::test_track::setup(0)
        };
        let active =
            crate::race_barriers::group_names(number as u16).map(|name| bstring_hash(&name));
        let route = RaceRoute::build_way(
            crate::race_route::Paths::parse(&paths).expect("its paths"),
            number as u16,
            &active,
            false,
        )
        .expect("its route");
        let checkpoints = Checkpoints::of(
            &route,
            Some(track.start.point),
            track.finish.map(|line| line.point),
        );
        let file = Arc::new(crate::ai_route::parse_route_file(&routes).expect("its lines"));
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let ground = crate::ai_racer::route_surface::RouteSurface::of(&file);
        let race = race(&catalogue, &globalb, "S2_CIRCUIT_2");
        let picks = choose(&globalb, &race, 1, -1.0, -1.0, 0x1234_5678, MOST, &exists);
        let field = Field {
            globalb: &globalb,
            normalisers: &normalisers,
            file: &file,
            track: &track,
            cars: 2,
            pace: pace(race.driver_table),
        };
        let mut entrant = Entrant::new(1, &picks[0]);
        assert!(field.make(&mut entrant, &picks[0], &ground));
        let mut standings = Standings::new(2);
        let dt = 1.0 / 60.0;
        let step = |entrant: &mut Entrant, game: f32, standings: &mut Standings| {
            let holding = game < 3.0;
            let frame = Frame {
                dt,
                holding,
                countdown: holding.then(|| 3.0 - game),
                elapsed: crate::race_board::race_ticks(game - 3.0),
                setup: &setup,
                track: &track,
                route: Some((&route, &checkpoints)),
                drag_route: None,
                catchup: crate::ai_controller::CatchUp::default(),
            };
            entrant.step(&frame, 1, standings, &ground);
        };
        let mut game = 0.0;
        for frame in 1..=300 {
            step(&mut entrant, game, &mut standings);
            game += dt;
            assert!(!entrant.route_check(frame), "frame {frame}");
        }
        assert!(entrant.place.on_route());
        // Over 300 m and under 5000: forgotten on a 60th frame only.
        let near = entrant.place.point;
        let strayed = [[1000.0, 0.0], [-1000.0, 0.0], [0.0, 1000.0], [0.0, -1000.0]]
            .into_iter()
            .map(|[dx, dy]| [near[0] + dx, near[1] + dy])
            .find(|&q| {
                let mut place = entrant.place;
                route.project(&mut place, q);
                let d = (q[0] - place.point[0]).hypot(q[1] - place.point[1]);
                d > 300.0 && d < 5000.0
            })
            .expect("a point 300 m off the route");
        route.project(&mut entrant.place, strayed);
        assert!(!entrant.route_check(301));
        assert!(entrant.place.on_route());
        assert!(!entrant.route_check(360));
        assert!(!entrant.place.on_route(), "forgotten");
        // Over 5000 m: the reset, on any frame.
        route.project(&mut entrant.place, [20_000.0, 20_000.0]);
        assert!(entrant.route_check(361));
        step(&mut entrant, game, &mut standings);
        let note = entrant
            .drive
            .as_ref()
            .and_then(|drive| drive.reset_note)
            .expect("the reset's note");
        assert_eq!(note.cause, crate::ai_controller::ResetCause::LostRoute);
        println!("{}", note.line());
    }

    /// And a Bayview circuit's (4014, "Short Circuit #4", the career race of
    /// S2_CIRCUIT_2): the route's three kilometres in region L4RA's files.
    #[test]
    fn three_opponents_race_a_bayview_circuit() {
        let Some((total, finished, standings, entrants, track)) =
            field_race("L4RA", 4014, "S2_CIRCUIT_2", false, false)
        else {
            return;
        };
        assert!(total > 2000.0, "{total}");
        check_the_field(finished, standings, entrants, &track);
    }

    /// And a Bayview sprint's (4101, "City Sprint #1"): from its start line
    /// to its finish line, where each opponent finishes.
    #[test]
    fn three_opponents_race_a_bayview_sprint() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let event = catalogue
            .events
            .iter()
            .find(|event| event.tracks.first().is_some_and(|slot| slot.track == 4101))
            .map(|event| event.name.clone())
            .expect("an event on City Sprint #1");
        let _ = globalb;
        let Some((total, finished, standings, entrants, track)) =
            field_race("L4RA", 4101, &event, true, false)
        else {
            return;
        };
        assert!(track.finish.is_some(), "a sprint has its finish line");
        assert!(total > 1000.0, "{total}");
        check_the_field(finished, standings, entrants, &track);
    }

    /// A circuit raced the other way (an event whose track flag says
    /// backward): the backward grid, the `B` driving lines and the route
    /// built the other way, three opponents round it for one lap.
    #[test]
    fn three_opponents_race_a_circuit_backward() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let Some(race) = (0..catalogue.events.len())
            .filter_map(|index| Race::of(&catalogue, &globalb, index))
            .find(|race| {
                race.backward
                    && race.race_type == 0
                    && !race.sprint()
                    && race.track.region == "L4RA"
                    && race.slots.len() >= 3
            })
        else {
            return;
        };
        println!("{} on {} backward", race.name, race.track.name);
        let Some((_, finished, standings, entrants, track)) =
            field_race("L4RA", race.track.track as u32, &race.name, false, true)
        else {
            return;
        };
        check_the_field(finished, standings, entrants, &track);
    }

    /// Every drag strip both ways: driven down its race's way, the drag
    /// route's progress crosses the finish's checkpoint forward, which is
    /// the original's finish (`0x5F7C30`), where the finish marker's facing
    /// is the race's only forward. The backward drags' finish faces back up
    /// the strip (their forward start's marker), so a car crossing it reads
    /// as going backward: until 2026-12-10 no racer finished one (the
    /// racers' sweep: 0 of 3 on every backward drag of Regions B and D).
    #[test]
    fn every_drag_finishes_on_its_route_both_ways() {
        let mut backward_faced = 0;
        let mut checked = 0;
        for (region, tracks) in [
            ("L4RB", &[4201u32, 4211, 4212, 4213, 4221, 4222, 4223][..]),
            ("L4RD", &[4401, 4402, 4403, 4404][..]),
        ] {
            let dir = format!("nfsu2/TRACKS/ROUTES{region}");
            let Some(markers) = game_file(&format!("{dir}/TrackPosMarkersAll.bin")) else {
                return;
            };
            let markers = crate::test_track::parse_markers(&markers);
            for &number in tracks {
                let Some(paths) = game_file(&format!("{dir}/Paths{number}.bin")) else {
                    continue;
                };
                for backward in [false, true] {
                    let track = Track::raced(&markers, number, backward).expect("its markers");
                    let finish = track.finish.expect("a drag's finish");
                    let active = [
                        format!("BARRIERS_{number}"),
                        format!("PLAYER_BARRIERS_{number}"),
                    ]
                    .map(|name| bstring_hash(&name));
                    let route = RaceRoute::build_way(
                        crate::race_route::Paths::parse(&paths).expect("its paths"),
                        number as u16,
                        &active,
                        backward,
                    )
                    .expect("its route");
                    let checkpoints =
                        Checkpoints::of(&route, Some(track.start.point), Some(finish.point));
                    // Down the route's own line in the race's order, a
                    // metre at a time, as a car drives it.
                    let mut progress = crate::race_route::Progress::default();
                    let mut place = crate::race_route::Place::default();
                    let mut line = None;
                    let mut before: Option<[f32; 2]> = None;
                    for points in route.lines() {
                        for pair in points.windows(2) {
                            let (a, b) = (pair[0], pair[1]);
                            let steps = (a[0] - b[0]).hypot(a[1] - b[1]).ceil().max(1.0) as usize;
                            for k in 1..=steps {
                                let t = k as f32 / steps as f32;
                                let point = [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t];
                                route.project(&mut place, point);
                                progress.update(&route, &checkpoints, &place);
                                if let Some(before) = before {
                                    line = line.or(finish.crossing(before, point));
                                }
                                before = Some(point);
                            }
                        }
                    }
                    assert_eq!(
                        progress.most,
                        1,
                        "{number} {}: the route's finish not crossed",
                        if backward { "B" } else { "F" }
                    );
                    if line == Some(false) {
                        backward_faced += 1;
                    }
                    checked += 1;
                }
            }
        }
        assert!(checked >= 20, "{checked} drags checked");
        // The six Region B strips' backward finishes and Region D's faced
        // against the race (the sweep's DNFs).
        assert!(
            backward_faced >= 7,
            "{backward_faced} finish lines faced back"
        );
    }

    /// Three opponents run a drag strip (4709, Region G) on full physics from
    /// its second, third and fourth slots, each in its own lane by the AI's
    /// drag driver: the order on the shares between the lines on the drag's
    /// route (N84), each finishing at the finish line forward, the ordinals
    /// one to three in the order they cross and the player, who has not
    /// left the line, fourth.
    #[test]
    fn three_opponents_run_the_drag_strip() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let (Some(routes), Some(paths), Some(markers)) = (
            game_file("nfsu2/TRACKS/ROUTESL4RG/Routes4709F.bin"),
            game_file("nfsu2/TRACKS/ROUTESL4RG/Paths4709.bin"),
            game_file("nfsu2/TRACKS/ROUTESL4RG/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let track = Track::from_markers(&crate::test_track::parse_markers(&markers), 4709)
            .expect("its markers");
        let finish = track.finish.expect("the drag's finish line");
        let drag_route = RaceRoute::build(
            crate::race_route::Paths::parse(&paths).expect("its paths"),
            4709,
            &[],
        )
        .expect("its route");
        let drag_checkpoints =
            Checkpoints::of(&drag_route, Some(track.start.point), Some(finish.point));
        let setup = crate::test_track::setup(1);
        assert!(setup.sprint() && setup.mode == Mode::Drag);
        let file = Arc::new(crate::ai_route::parse_route_file(&routes).expect("its lines"));
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let ground = Flat(track.grid[1].0[2]);
        // The drag career's events, against the canon 240SX.
        let race = race(&catalogue, &globalb, "S2_CIRCUIT_2");
        let picks = choose(&globalb, &race, 3, -1.0, -1.0, 0x1234_5678, MOST, &exists);
        assert_eq!(picks.len(), 3);
        let mut entrants: Vec<Entrant> = Vec::new();
        for (index, pick) in picks.iter().enumerate() {
            let at = crate::car_suspension::find_record(&globalb, &pick.car).unwrap();
            let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
            let mut entrant = Entrant::new(index + 1, pick);
            assert!(entrant.make(
                &globalb,
                &normalisers,
                Car {
                    model: pick.model,
                    name: &pick.car,
                    record,
                    half: [0.85, 2.2],
                    // Each its own record's drag physics would be the player's
                    // `vehicle_config`; the test gives each the canon 240SX's.
                    full: Some((crate::vita_vehicle::tests::canon_config(), 0.0)),
                },
                Mode::Drag,
                Arc::clone(&file),
                track.grid[entrant.grid],
                pick.seed,
                // A drag builds its race route (`0x57A6CB`), as the game's
                // role says, so the slow window runs.
                entrant.role(index + 1, picks.len() + 1, 1.0, true),
                &ground,
            ));
            assert_eq!(entrant.drive.as_ref().unwrap().mover(), 1);
            entrants.push(entrant);
        }
        let mut standings = Standings::new(1 + entrants.len());
        let dt = 1.0 / 60.0;
        let mut finished = Vec::new();
        let mut game = 0.0f32;
        // The fastest progress speed each racer's controller read, and every
        // reset asked (item 180: the port read a drag's as 0, and its slow
        // window reset the racers at speed every 3 s from 18 s).
        let mut fastest = vec![0.0f32; entrants.len()];
        let mut resets = Vec::new();
        for _ in 0..(60 * 60) {
            let holding = game < 3.0;
            let step = Frame {
                dt,
                holding,
                countdown: holding.then(|| 3.0 - game),
                elapsed: crate::race_board::race_ticks(game - 3.0),
                setup: &setup,
                track: &track,
                route: None,
                drag_route: Some((&drag_route, &drag_checkpoints)),
                catchup: crate::ai_controller::CatchUp::default(),
            };
            // The cars about each racer (item 180); the player, who never
            // moves, is not on the road.
            let tick = (entrants.first().map_or(0.0, |e| e.clock) * 4000.0) as u32;
            let about = others(&entrants, None, tick);
            for (index, entrant) in entrants.iter_mut().enumerate() {
                if let Some(drive) = entrant.drive.as_mut() {
                    drive.others.clone_from(&about);
                }
                let result = entrant.step(&step, index + 1, &mut standings, &ground);
                if let Some(drive) = entrant.drive.as_ref() {
                    let speed = drive.standing.progress_speed.unwrap_or(0.0);
                    fastest[index] = fastest[index].max(speed);
                    if let Some(note) = drive.reset_note {
                        resets.push((entrant.car.clone(), entrant.clock, note.line()));
                    }
                }
                if let Some((ordinal, ticks)) = result.finished {
                    let clock = crate::race_board::tick_seconds(ticks);
                    println!("{} finished {ordinal} at {clock:.1} s", entrant.car);
                    finished.push((index + 1, ordinal, clock));
                }
            }
            // The player sits on the line: no progress.
            let pole = track.pole().0;
            let mut place = crate::race_route::Place::default();
            drag_route.project(&mut place, [pole[0], pole[1]]);
            let mut shares = vec![crate::race_route::Progress::fraction(
                &drag_route,
                &drag_checkpoints,
                place.percent(),
            )];
            shares.extend(entrants.iter().map(|entrant| entrant.standing));
            standings.sort(&shares);
            game += dt;
            if finished.len() == entrants.len() {
                break;
            }
        }
        println!("finishes {finished:?}; finish line at {:?}", finish.point);
        println!("fastest progress speeds {fastest:?} m/s; resets {resets:?}");
        assert!(fastest.iter().all(|&speed| speed > 10.0), "{fastest:?}");
        assert!(resets.is_empty(), "{resets:?}");
        assert_eq!(finished.len(), 3, "every opponent finishes the strip");
        let ordinals: Vec<u8> = finished.iter().map(|&(_, ordinal, _)| ordinal).collect();
        assert_eq!(ordinals, [1, 2, 3]);
        for &(racer, ordinal, _) in &finished {
            assert_eq!(standings.place(racer), u32::from(ordinal));
        }
        assert_eq!(standings.finished(0), 4);
    }

    /// Three opponents drift the drift track (4708, Region G) on full physics
    /// and the alternative driver for a minute: each drives most of the
    /// lap, and one that makes it finishes (N32: a drift's racers finish
    /// their laps; the place is the points'). Until the original's gearbox
    /// (item 180, N76) none made the lap in the minute.
    #[test]
    fn three_opponents_drift_the_drift_track() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let (Some(routes), Some(paths), Some(markers)) = (
            game_file("nfsu2/TRACKS/ROUTESL4RG/Routes4708F.bin"),
            game_file("nfsu2/TRACKS/ROUTESL4RG/Paths4708.bin"),
            game_file("nfsu2/TRACKS/ROUTESL4RG/TrackPosMarkersAll.bin"),
        ) else {
            return;
        };
        let track = Track::from_markers(&crate::test_track::parse_markers(&markers), 4708)
            .expect("its markers");
        let setup = Setup {
            laps: 1,
            ..crate::test_track::setup(2)
        };
        assert_eq!(setup.mode, Mode::Drift);
        let active = crate::race_barriers::group_names(4708).map(|name| bstring_hash(&name));
        let route = RaceRoute::build_way(
            crate::race_route::Paths::parse(&paths).expect("its paths"),
            4708,
            &active,
            false,
        )
        .expect("its route");
        let checkpoints = Checkpoints::of(
            &route,
            Some(track.start.point),
            track.finish.map(|line| line.point),
        );
        let file = Arc::new(crate::ai_route::parse_route_file(&routes).expect("its lines"));
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let ground = Flat(track.grid[1].0[2]);
        let race = race(&catalogue, &globalb, "S2_CIRCUIT_2");
        let picks = choose(&globalb, &race, 3, -1.0, -1.0, 0x1234_5678, MOST, &exists);
        let mut entrants: Vec<Entrant> = Vec::new();
        for (index, pick) in picks.iter().enumerate() {
            let at = crate::car_suspension::find_record(&globalb, &pick.car).unwrap();
            let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
            let mut entrant = Entrant::new(index + 1, pick);
            assert!(entrant.make(
                &globalb,
                &normalisers,
                Car {
                    model: pick.model,
                    name: &pick.car,
                    record,
                    half: [0.85, 2.2],
                    full: Some((crate::vita_vehicle::tests::canon_config(), 0.0)),
                },
                Mode::Drift,
                Arc::clone(&file),
                track.grid[entrant.grid],
                pick.seed,
                entrant.role(index + 1, picks.len() + 1, 1.0, true),
                &ground,
            ));
            assert!(entrant.drive.as_ref().unwrap().alternative.is_some());
            entrants.push(entrant);
        }
        let mut standings = Standings::new(1 + entrants.len());
        // The same field advanced on helpers, on the stack the runtime gives
        // them (item 62): the full-physics cars to the bit too.
        let pool =
            crate::fork_join::ForkJoin::new(2, crate::fork_join::HELPER_STACK, Arc::new(|_| {}));
        let (mut twins, mut twin_standings) = (entrants.clone(), standings.clone());
        let dt = 1.0 / 60.0;
        let mut game = 0.0f32;
        for _ in 0..(60 * 60) {
            let holding = game < 3.0;
            let step = Frame {
                dt,
                holding,
                countdown: holding.then(|| 3.0 - game),
                elapsed: crate::race_board::race_ticks(game - 3.0),
                setup: &setup,
                track: &track,
                route: Some((&route, &checkpoints)),
                drag_route: None,
                catchup: crate::ai_controller::CatchUp::default(),
            };
            // The cars about each racer (item 180); the player, who never
            // moves, is not on the road.
            let tick = (entrants.first().map_or(0.0, |e| e.clock) * 4000.0) as u32;
            let about = others(&entrants, None, tick);
            let mut turns: Vec<_> = twins
                .iter_mut()
                .map(|twin| (twin, Step::default()))
                .collect();
            pool.each(&mut turns, &|index, (twin, result)| {
                if let Some(drive) = twin.drive.as_mut() {
                    drive.others.clone_from(&about);
                }
                *result = twin.advance(&step, index + 1, &twin_standings, &ground);
            });
            let mut helped: Vec<Step> = turns.into_iter().map(|(_, result)| result).collect();
            for (index, result) in helped.iter_mut().enumerate() {
                result.settle(index + 1, &mut twin_standings);
            }
            for (index, entrant) in entrants.iter_mut().enumerate() {
                if let Some(drive) = entrant.drive.as_mut() {
                    drive.others.clone_from(&about);
                }
                let result = entrant.step(&step, index + 1, &mut standings, &ground);
                assert_eq!(helped[index], result);
                let bits = |entrant: &Entrant| {
                    let drive = entrant.drive.as_ref().unwrap();
                    let [x, y, z] = drive.position();
                    let [vx, vy, vz] = drive.velocity();
                    [x, y, z, vx, vy, vz, drive.rpm(), entrant.standing].map(f32::to_bits)
                };
                assert_eq!(bits(&twins[index]), bits(entrant), "at {game}");
                if let Some((ordinal, ticks)) = result.finished {
                    let clock = crate::race_board::tick_seconds(ticks);
                    println!("{} finished {ordinal} at {clock:.1} s", entrant.car);
                    assert_eq!(entrant.laps, 1);
                    // From the go: the 30 s this asked of the racer's own
                    // clock less the countdown's 3.
                    assert!(clock > 27.0, "{clock}");
                }
            }
            game += dt;
        }
        assert_eq!(twin_standings, standings);
        assert!(pool.take_helped() > 1000);
        // Each drove most of a lap of the track's (a progress past one and a
        // half, the grid being the lap's end) or made it.
        for (index, entrant) in entrants.iter().enumerate() {
            println!(
                "{} at progress {:.2}, lap {}",
                entrant.car, entrant.progress.value, entrant.laps
            );
            assert!(
                entrant.progress.value > 1.5 || standings.has_finished(index + 1),
                "{}",
                entrant.progress.value
            );
        }
    }

    /// A world with no ground anywhere: the streamed collision about a player
    /// far away.
    struct Void;

    impl Ground for Void {
        fn under(&self, _point: [f32; 3]) -> Option<(f32, [f32; 3])> {
            None
        }
    }

    /// Opponents far from the player have no world under them: Bayview
    /// streams its collision about the player (a 48 m halo, a 120 m disc, a
    /// cone ahead), and an opponent a few hundred metres off found no
    /// polygon and fell for ever. The original puts a car with no drive
    /// geometry under it on the belt mover (mover 4, `0x5F46A0`), which
    /// carries it along its driver's planned path. On a world with no ground
    /// at all (the cars placed on the grid where it was) each takes Bayview's
    /// Short Circuit #4 round to the line on the belt, over the hills' and
    /// the bridges' heights, and none falls or is thrown.
    #[test]
    fn opponents_ride_their_routes_height_where_no_world_is_loaded() {
        let dir = "nfsu2/TRACKS/ROUTESL4RA";
        let Some(markers) = game_file(&format!("{dir}/TrackPosMarkersAll.bin")) else {
            return;
        };
        let Some(track) = Track::from_markers(&crate::test_track::parse_markers(&markers), 4014)
        else {
            return;
        };
        void_lap(dir, 4014, false, track, "S2_CIRCUIT_2", 5.0);
    }

    /// A lap of `event`'s field (the first three opponents) round `number`'s
    /// route in `dir`, the world gone from the go: every car on the belt from
    /// the go, riding the route file's own heights (`min_spread`, if over
    /// -1, the least the file's heights must span to make the check mean
    /// anything); every opponent finishes, none falls below the file's
    /// lowest or rises past its highest, and none is thrown between the
    /// belt's refreshes. A refresh projects the car onto its driver's new
    /// path, whose first point the planner keeps ahead of the car
    /// (`0x41D160`): behind it the height is the larger of the line's and
    /// the first point's (`0x591AD0`), so on a climb the car steps up to it.
    fn void_lap(
        dir: &str,
        number: u32,
        backward: bool,
        track: Track,
        event: &str,
        min_spread: f32,
    ) {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let way = if backward { "B" } else { "F" };
        let (Some(routes), Some(paths)) = (
            game_file(&format!("{dir}/Routes{number}{way}.bin")),
            game_file(&format!("{dir}/Paths{number}.bin")),
        ) else {
            return;
        };
        let setup = Setup {
            laps: 1,
            backward,
            ..crate::test_track::setup(0)
        };
        let active =
            crate::race_barriers::group_names(number as u16).map(|name| bstring_hash(&name));
        let route = RaceRoute::build_way(
            crate::race_route::Paths::parse(&paths).expect("its paths"),
            number as u16,
            &active,
            backward,
        )
        .expect("its route");
        let checkpoints = Checkpoints::of(
            &route,
            Some(track.start.point),
            track.finish.map(|line| line.point),
        );
        let file = Arc::new(crate::ai_route::parse_route_file(&routes).expect("its lines"));
        // The heights the route file holds: a Bayview circuit is not flat.
        let heights: Vec<f32> = file
            .network
            .values()
            .flat_map(|segment| segment.nodes.iter())
            .map(|node| f32::from(node.height) / 8.0)
            .collect();
        let (low, high) = heights
            .iter()
            .fold((f32::MAX, f32::MIN), |(l, h), &z| (l.min(z), h.max(z)));
        // The steepest grade between two of its nodes (rise over the
        // ground between them): the most a car riding it may climb or drop
        // for each metre it travels.
        let grade = file
            .network
            .values()
            .flat_map(|segment| segment.nodes.windows(2))
            .filter_map(|pair| {
                let run = (pair[1].xy[0] - pair[0].xy[0]).hypot(pair[1].xy[1] - pair[0].xy[1]);
                (run > 1.0).then(|| f32::from(pair[1].height - pair[0].height).abs() / 8.0 / run)
            })
            .fold(0.0f32, f32::max);
        println!("{event}: the route file's heights run {low:.1} to {high:.1} m");
        assert!(high - low > min_spread, "{low} {high}");
        let normalisers = crate::car_ratings::Normalisers::parse(&globalb).unwrap();
        let grid_ground = Flat(track.grid[1].0[2]);

        let race = race(&catalogue, &globalb, event);
        let picks = choose(&globalb, &race, 3, -1.0, -1.0, 0x1234_5678, MOST, &exists);
        let mut entrants: Vec<Entrant> = Vec::new();
        for (index, pick) in picks.iter().enumerate() {
            let at = crate::car_suspension::find_record(&globalb, &pick.car).unwrap();
            let record = &globalb[at..at + crate::car_suspension::RECORD_STRIDE];
            let mut entrant = Entrant::new(index + 1, pick);
            assert!(entrant.make(
                &globalb,
                &normalisers,
                Car {
                    model: pick.model,
                    name: &pick.car,
                    record,
                    half: [0.9, 2.2],
                    full: None,
                },
                Mode::Circuit,
                Arc::clone(&file),
                track.grid[entrant.grid],
                pick.seed,
                entrant.role(index + 1, picks.len() + 1, 1.0, true),
                &grid_ground,
            ));
            entrants.push(entrant);
        }
        let mut standings = Standings::new(1 + entrants.len());
        let dt = 1.0 / 60.0;
        let mut game = 0.0f32;
        let mut finished = 0;
        let mut lowest = f32::MAX;
        let mut highest = f32::MIN;
        let mut last = [None::<f32>; 3];
        let mut rates = [0.0f32; 3];
        let mut quickest = 0.0f32;
        // The largest change of the rise or fall between two frames: a
        // slope eased through is small, a step thrown is not.
        let mut jerk = 0.0f32;
        // How far a frame's rise or fall outran the steepest grade over the
        // ground the car covered in it: a car riding the line has none.
        let mut outran = f32::MIN;
        let mut before_xy = [None::<[f32; 2]>; 3];
        // The refreshes' steps, and the frames from the go on the belt.
        let mut refresh_step = 0.0f32;
        let mut refreshes = 0;
        let (mut belt_frames, mut frames_after_go) = (0, 0);
        for frame in 0..(60 * 300) {
            let holding = game < 3.0;
            let step = Frame {
                dt,
                holding,
                countdown: holding.then(|| 3.0 - game),
                elapsed: crate::race_board::race_ticks(game - 3.0),
                setup: &setup,
                track: &track,
                route: Some((&route, &checkpoints)),
                drag_route: None,
                catchup: crate::ai_controller::CatchUp::default(),
            };
            // The cars about each racer (item 180); the player, who never
            // moves, is not on the road.
            let tick = (entrants.first().map_or(0.0, |e| e.clock) * 4000.0) as u32;
            let about = others(&entrants, None, tick);
            for (index, entrant) in entrants.iter_mut().enumerate() {
                if let Some(drive) = entrant.drive.as_mut() {
                    drive.others.clone_from(&about);
                }
                // The countdown's frames are held on the grid's ground the
                // world gave them; the world is gone from the go.
                let result = if holding {
                    entrant.step(&step, index + 1, &mut standings, &grid_ground)
                } else {
                    entrant.step(&step, index + 1, &mut standings, &Void)
                };
                finished += usize::from(result.finished.is_some());
                let drive = entrant.drive.as_ref().unwrap();
                let z = drive.position()[2];
                if !holding {
                    frames_after_go += 1;
                    belt_frames += usize::from(drive.mover() == 4);
                    lowest = lowest.min(z);
                    highest = highest.max(z);
                    let at = drive.position();
                    if drive.mover() == 4 && drive.racer.replanned {
                        if let Some(before) = last[index] {
                            refresh_step = refresh_step.max((z - before).abs());
                            refreshes += 1;
                        }
                    } else {
                        if let (Some(before), Some(xy)) = (last[index], before_xy[index]) {
                            let run = (at[0] - xy[0]).hypot(at[1] - xy[1]);
                            outran = outran.max((z - before).abs() - grade * run);
                        }
                        if let Some(before) = last[index] {
                            let rate = (z - before) / dt;
                            quickest = quickest.max(rate.abs());
                            jerk = jerk.max((rate - rates[index]).abs());
                            rates[index] = rate;
                        }
                    }
                    before_xy[index] = Some([at[0], at[1]]);
                    last[index] = Some(z);
                }
                let _ = frame;
            }
            let mut values = vec![0.0];
            values.extend(entrants.iter().map(|entrant| entrant.standing));
            standings.sort(&values);
            game += dt;
            if finished == entrants.len() {
                break;
            }
        }
        println!(
            "{event}: {finished} finished, {belt_frames} of {frames_after_go} frames on the belt; the cars rode from {lowest:.1} to {highest:.1} m, at most {quickest:.1} m/s up or down, a frame changing it by {jerk:.2} m/s at most; the steepest grade {grade:.2}, outrun by {outran:.3} m; {refreshes} refreshes, stepping {refresh_step:.2} m at most"
        );
        assert_eq!(
            finished, 3,
            "each takes the lap round on the route's height"
        );
        assert_eq!(belt_frames, frames_after_go, "the belt carries them");
        // None fell and none was thrown: all rode within the route's heights,
        // the ride height over them and a little for a crest's rise.
        assert!(lowest > low - 1.0, "{lowest} against {low}");
        assert!(highest < high + 3.0, "{highest} against {high}");
        // Nor thrown: between refreshes a car riding the line does not
        // outrun its steepest grade (70 m/s up 0.24 is 17 m/s, the road).
        assert!(outran < 0.25, "{outran}");
    }

    /// Bayview's own collision, every record's physics from the shipped cook,
    /// as a world ground (`main.rs`'s `WorldGround`, `world_ground::under`:
    /// `original_ground::choose_within` over the drive grid's cells under the
    /// point in the collision of the section the drivable section holding it
    /// is driven over, item 153; else every record's, else the highest drive
    /// surface under the ceiling), with the opponent's own context.
    struct Bayview<'a> {
        triangles: &'a [crate::region_geometry::PhysicsTri],
        grid: &'a crate::region_geometry::DriveSurfaceGrid,
        sections: &'a crate::drivable_sections::DrivableSections,
        /// Each section's record.
        records: &'a std::collections::HashMap<u16, usize>,
        /// Each record's triangles.
        spans: &'a std::collections::HashMap<usize, std::ops::Range<usize>>,
        recent: std::cell::RefCell<crate::original_ground::Recent>,
        /// How many queries found no ground at all.
        voids: std::cell::Cell<usize>,
    }

    impl Ground for Bayview<'_> {
        fn under(&self, point: [f32; 3]) -> Option<(f32, [f32; 3])> {
            let found = crate::world_ground::under(
                self.triangles,
                self.grid,
                &mut self.recent.borrow_mut(),
                Some(self.sections),
                &|section| {
                    self.records
                        .get(&section)
                        .and_then(|record| self.spans.get(record))
                        .cloned()
                },
                point,
            );
            if found.is_none() {
                self.voids.set(self.voids.get() + 1);
            }
            found
        }

        fn loaded(&self, point: [f32; 3]) -> bool {
            crate::world_ground::loaded(
                &mut self.recent.borrow_mut(),
                Some(self.sections),
                &|section| {
                    self.records
                        .get(&section)
                        .and_then(|record| self.spans.get(record))
                        .cloned()
                },
                point,
            )
            .unwrap_or(false)
        }
    }

    /// Every race the port can start has a grid for the player and each of
    /// the three opponents the setting allows (the original builds six
    /// slots), and the roles number its cars.
    #[test]
    fn every_startable_race_seats_its_field() {
        let Some((globalb, catalogue)) = data() else {
            return;
        };
        let races = crate::career_race::startable(&catalogue, &globalb, &|name| {
            crate::track_region::held(name).is_some()
        });
        let mut short = Vec::new();
        for race in &races {
            let region = crate::track_region::held(&race.track.region).unwrap();
            let root = "../nfsu2";
            let Ok(markers) =
                std::fs::read(format!("{root}/{}/TrackPosMarkersAll.bin", region.routes))
            else {
                return;
            };
            let markers = crate::test_track::parse_markers(&markers);
            let track =
                Track::raced(&markers, race.track.track as u32, race.backward).expect("a grid");
            let wanted = race.slots.len().min(MOST);
            if track.grid.len() < 1 + wanted {
                short.push(format!("{} grid {}", race.name, track.grid.len()));
            }
        }
        assert!(short.is_empty(), "{short:?}");
        // The roles number the cars: the player racer 0, the opponents 1 to
        // 3 of 4, each its skill, the field's pace, the route's flag.
        let pick = Pick {
            slot: 0,
            driver: String::new(),
            model: 0,
            car: String::new(),
            skill: 4,
            seed: 1,
            look_seed: 1,
            preset: false,
            selector: 3,
            wanted: 4.0,
        };
        let role = Entrant::new(2, &pick).role(2, 4, 0.97, true);
        assert_eq!(
            role,
            Role {
                slot: 2,
                cars: 4,
                skill: 4,
                pace: 0.97,
                route: true
            }
        );
    }
}
