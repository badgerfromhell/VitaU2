//! The racers' looks (item 160, S13's Task 3,
//! `tools/research-opponents/S13_STEP4.md`): how the original dresses a
//! race's opponents and free roam's racers, transliterated from R4
//! (`tools/research-races/r4_opponent_cosmetic_vectors.py`, `0x637040`,
//! `0x6374B0`, `0x632EC0`, `0x632DE0`, `0x61C4B0`, `0x631CB0`, `0x6399D0`,
//! `0x637270`) and R5 (`r5_encounter_join_vectors.py`, `0x6371E0`,
//! `0x6371A0`).
//!
//! A car's look is its configuration's part per runtime slot
//! (`config+0x590 + 4 * slot`, 170 slots, [`Config`]): a part of the parts
//! database or none. Runtime slot `s` is database slot
//! `car_rating::DB_SLOT[s]` (`0x802960`); a slot's parts are the car's
//! owners' for it (`car_parts_db::OwnerTable`, `0x6101E0`), as
//! `reward_choices::query_hash` lists them (`0x631A20`, `0x61B980`,
//! `0x61B670`). Every write (`0x631D20`, or inline behind the same guard)
//! skips slot 25 and slots 97 to 104 and runs `0x61BCD0` over all 170 slots
//! ([`Dresser::set`]). Its visibility bytes (`+0x838`) are the car
//! builder's (`car_body`'s wide-body hiding); its own writes are the
//! configuration's ([`Dresser::refresh`]): the doors, panels and sills (17
//! to 22) by the wide body, the hood's underside (25) by the hood's
//! `HOODUNDER`, and on a wide body its four decal layouts (59 to 62).
//!
//! - **The stock look** (`0x637040(0)`; `0x637190` is the same call): every
//!   slot but 64 to 67 and 97 to 152 its first level-0 part where it has
//!   one, slot 63 the paint the car type names (`+0x84C`), then slots 77 to
//!   92 the four vinyl colours [`STOCK_COLOURS`], found or not.
//! - **A free-roam racer's pre-fit paint and neon** (`0x6371E0`,
//!   `0x6371A0(154, 2)`): a paint of any level (one draw) and slots 64 to 67
//!   cleared, then a level-2 neon (one draw). The random appearance
//!   rewrites both, so they only move the generator.
//! - **The aero fit** (`0x6399D0`'s head, [`fit_aero`]): category 9 fitted
//!   (`0x5A6880`) to a third of the tyres', suspension's and weight's
//!   thirds, clamped to 0 to 1. Every racer takes it; the body kit's fit
//!   (`car_upgrades::Shop::fit_aero`) is the player's path (argument 0).
//! - **The random appearance** (`0x6374B0`, a `RANDOM` car's): the fourteen
//!   rows [`ROWS`] (`0x802C50`) each a tier by its weights and a part of
//!   it; the front bumper's kit rear and skirt; the wheels by the car's
//!   radii (`0x632DE0`); the vinyls and their colours or a one-off vinyl,
//!   the body paint and its matched spoiler and exhaust paints
//!   (`0x632EC0`). Each row's bucket is a category's tier (`0x5995E0`) or
//!   the general one, by the jump table `0x637810` through the bytes
//!   `0x637820` (`0x637506` to `0x637586`: the front bumper, the roof scoop
//!   and the spoiler the aero's, the exhaust the engine's, slot 27 the
//!   brakes'). R4's script once had the aero and the brakes swapped; the
//!   original's code settles it, and the script and its vectors are fixed.
//! - **The performance looks** (`0x6399D0`'s tail, `0x639BA9` to
//!   `0x639CCA`): slot 13 the engine at the level `Shop::looks` gives, slot
//!   27 the front brake at its, each written only where found.
//! - **A preset's look** (`0x637270`, a car the slot names): the stock look,
//!   then each of the preset's 170 hashes (0 none, 1 kept), slot 8 its first
//!   part whatever the preset says.
//!
//! [`Dresser::look`] gives the port's terms: the Body shop's slots by part
//! hash, matched against the car's catalogue when it loads ([`Look::fitted`]),
//! and the customisation slots the car loader reads (`custom`), a preset's
//! decals among them and its purge (slot 162, `0x634800`: a look with no
//! slot 162 purges nothing), which the racer draws as the player's car does
//! (`OpponentCar`). The draws are `0x43C1C0`'s (`career::Rng::draw`), each
//! from a list the original never leaves empty.
//!
//! (I) Of the slots the refresh writes, the car loader reads none, and a
//! racer shows what they hold all the same: `car_decals::setup` takes the
//! layouts of 52 to 58 and draws a wide body's doors and quarters in the
//! kit's own layout (`car_decals::Layouts::drawn`), the one the refresh
//! puts in 59 to 62; the wide body brings its `KITW0<k>` doors, panels and
//! sills by name (`car_body`), the parts of 17 to 22; and a racer's hood
//! stays shut, so no underside (25) shows. Open, the player's car's: an
//! open hood shows the stock `KIT00_HOOD_UNDER_A` (`player_car`), where the
//! original's configuration holds the underside the hood's `HOODUNDER`
//! names.
//!
//! Ours: each racer draws from its own generator (its model's draw's state
//! on, `career_field::Pick::look_seed`), where the original draws the whole
//! field from one; a carbon fibre part (`CARBONFIBRE` 1) is its own
//! option and draws carbon (item 212, `car_carbon`; [`Look::carbon`]
//! counts them), and the kit's and the trunk's conversions (93, 96) ride
//! in the custom slots; the neon (154) is drawn on every racer as on the
//! player's car (`0x61B1F0`, `0x620AE0`), and the headlight bulbs (159) are
//! kept in the look.

use std::cell::RefCell;
use std::collections::HashMap;

use crate::ai_opponent_car::{amount, fit_category, FitState};
use crate::car_body::{BodySlot, Catalogue, Fitted};
use crate::car_parts_db::{attr, bstring_hash, OwnerTable, PartsDatabase};
use crate::car_rating::DB_SLOT;
use crate::car_upgrades::{Shop, AERO, PART_COUNT};
use crate::reward_choices::{query_among, CarDims};

/// The configuration's runtime slots (`config+0x590`).
pub const SLOTS: usize = 170;

/// Whether a write to `slot` is skipped (every write guards it): 25 and 97 to
/// 104.
pub fn protected(slot: usize) -> bool {
    slot == 25 || (97..=104).contains(&slot)
}

/// A car's configuration: each runtime slot's part, an index into
/// `PartsDatabase::parts`, and the writes made, in order.
#[derive(Clone, Debug, PartialEq)]
pub struct Config {
    pub parts: [Option<usize>; SLOTS],
    pub writes: Vec<(u8, Option<usize>)>,
}

impl Default for Config {
    /// `0x610270`: every slot cleared.
    fn default() -> Config {
        Config {
            parts: [None; SLOTS],
            writes: Vec::new(),
        }
    }
}

impl Config {
    /// A slot set, none included, unless it is [`protected`]. Whether it
    /// was.
    pub fn write(&mut self, slot: usize, part: Option<usize>) -> bool {
        if slot >= SLOTS || protected(slot) {
            return false;
        }
        self.parts[slot] = part;
        self.writes.push((slot as u8, part));
        true
    }
}

/// The car slots `0x61BCD0` writes itself: the wide body (6) and the hood
/// (9) it reads them by, the doors, panels and sills (17 to 22), the hood's
/// underside (25) and a wide body's decal layouts (59 to 62).
const WIDE_BODY_SLOT: usize = 6;
const HOOD_SLOT: usize = 9;
pub const DOOR_SLOTS: [usize; 6] = [17, 18, 19, 20, 21, 22];
pub const HOOD_UNDER_SLOT: usize = 25;
pub const WIDE_DECAL_SLOTS: [usize; 4] = [59, 60, 61, 62];

/// A wide body's doors, panels and sills by name, `<car>_KITW0<k>_DOOR_`
/// (`0x7A859C`) and these (`0x7A8594` to `0x7A855C`), slot 17 to 22's.
pub const DOOR_PIECES: [&str; 6] = [
    "LEFT",
    "RIGHT",
    "PANEL_LEFT",
    "PANEL_RIGHT",
    "SILL_LEFT",
    "SILL_RIGHT",
];
/// A wide body's decal layouts by name, `<car>_WIDE<k>_` (`0x7A862C`) and
/// these (`0x7A8610` to `0x7A85B0`), slot 59 to 62's.
pub const WIDE_DECALS: [&str; 4] = [
    "DECAL_LEFT_DOOR_RECT_MEDIUM",
    "DECAL_RIGHT_DOOR_RECT_MEDIUM",
    "DECAL_LEFT_QUARTER_RECT_MEDIUM",
    "DECAL_RIGHT_QUARTER_RECT_MEDIUM",
];

/// What `0x61BCD0` writes for one wide body and one hood: the doors,
/// panels and sills, the wide decal layouts on a wide body, and the hood's
/// underside with a hood.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Refresh {
    doors: [Option<usize>; 6],
    wide_decals: Option<[Option<usize>; 4]>,
    under: Option<Option<usize>>,
}

/// One of `0x6374B0`'s rows (`0x802C50`, 28 bytes: the slot `+0`, the stock
/// fallback `+4`, an unused word `+8` that is `FFFFFFFF` in all, the
/// weights by bucket and tier `+0xC`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row {
    pub slot: usize,
    pub fallback: bool,
    pub weights: [[i8; 4]; 4],
}

const EVEN: [[i8; 4]; 4] = [
    [60, 30, 10, 0],
    [20, 60, 20, 0],
    [0, 20, 60, 20],
    [0, 10, 20, 70],
];
const BODY_PAINT: [[i8; 4]; 4] = [
    [0, 70, 30, 0],
    [0, 70, 20, 10],
    [0, 20, 60, 20],
    [0, 10, 20, 70],
];

/// `0x802C50` to `0x802DD7`, 14 rows (the count `0x802DD8`), read from the
/// executable.
pub const ROWS: [Row; 14] = [
    Row {
        slot: 9,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 7,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 12,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 16,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 32,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 15,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 14,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 159,
        fallback: true,
        weights: EVEN,
    },
    Row {
        slot: 153,
        fallback: false,
        weights: EVEN,
    },
    Row {
        slot: 63,
        fallback: true,
        weights: BODY_PAINT,
    },
    Row {
        slot: 73,
        fallback: false,
        weights: [
            [70, 20, 10, 0],
            [50, 30, 20, 0],
            [20, 10, 60, 10],
            [0, 10, 20, 70],
        ],
    },
    Row {
        slot: 74,
        fallback: false,
        weights: BODY_PAINT,
    },
    Row {
        slot: 154,
        fallback: false,
        weights: [
            [90, 10, 0, 0],
            [40, 50, 10, 0],
            [30, 20, 50, 0],
            [30, 10, 30, 30],
        ],
    },
    Row {
        slot: 1,
        fallback: false,
        weights: EVEN,
    },
];

/// The body paint's row (`0x802D4C`), which `0x632EC0` rolls again.
const BODY_PAINT_ROW: usize = 9;

/// `0x637810`: the four targets the rows' slots 1 to 27 jump to.
pub const JUMP_TARGETS: [u32; 4] = [0x0063_7586, 0x0063_7580, 0x0063_757A, 0x0063_7588];

/// `0x637820`: each slot's (1 to 27) index into [`JUMP_TARGETS`]; a slot
/// past 27 takes the last.
pub const SLOT_DISPATCH: [u8; 27] = [
    0, 3, 3, 3, 3, 3, 0, 3, 3, 3, 3, 0, 3, 3, 3, 1, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 2,
];

/// The category whose tier a target loads as the row's bucket, none for
/// the general one (`0x637506` to `0x637519` store the brakes' tier at
/// `[esp+0x2C]` and keep the aero's in `ebx`): `0x637586` the aero's
/// (`ebx`), `0x637580` the engine's (`[esp+0x28]`), `0x63757A` the brakes'
/// (`[esp+0x2C]`), `0x637588` the general one.
fn target_category(target: u32) -> Option<usize> {
    match target {
        0x0063_7586 => Some(AERO),
        0x0063_7580 => Some(3),
        0x0063_757A => Some(6),
        _ => None,
    }
}

/// The wheels' tier weights by the tyres' tier (`0x63775B` to `0x6377AB`'s
/// immediates).
pub const WHEEL: [[i8; 4]; 4] = [
    [70, 20, 10, 0],
    [50, 40, 10, 0],
    [10, 20, 50, 20],
    [0, 10, 20, 70],
];
/// The vinyl layers' tier weights by the paint bucket (`0x632F02` to
/// `0x6330D1`'s immediates): layer 64's ([`VINYL_B`]), 65's ([`VINYL_C`])
/// and 66's ([`VINYL_A`]).
pub const VINYL_A: [[i8; 4]; 4] = [
    [95, 0, 0, 5],
    [90, 0, 0, 10],
    [80, 0, 0, 20],
    [65, 0, 0, 35],
];
pub const VINYL_B: [[i8; 4]; 4] = [
    [95, 0, 5, 0],
    [90, 0, 10, 0],
    [80, 0, 20, 0],
    [65, 0, 35, 0],
];
pub const VINYL_C: [[i8; 4]; 4] = [
    [80, 10, 10, 0],
    [70, 15, 10, 5],
    [55, 25, 15, 5],
    [40, 20, 20, 20],
];
/// The chance in a hundred of a one-off vinyl, by the paint bucket.
pub const ONEOFF_CHANCE: [u32; 4] = [0, 0, 5, 10];
/// The vinyls' variants (a part's tier `& 0x1F`): the one-offs (UNIQUE,
/// ART_FACTORY, CONTEST), layer 64's (BODY), 65's and 66's (TOP_LAYER).
const ONEOFF_VARIANTS: [u8; 3] = [24, 26, 27];
const BODY_VARIANTS: [u8; 1] = [23];
const LAYER_VARIANTS: [u8; 19] = [
    0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 16, 17, 18, 19, 20,
];
const TOP_VARIANTS: [u8; 1] = [25];

/// How many wheels and vinyls a list holds at most (`0x632DE0`,
/// `0x61C4B0`).
const WHEEL_LIMIT: usize = 128;
const VINYL_LIMIT: usize = 512;

/// The stock look's vinyl colours (`0x637040`, the strings `0x7A8CD4`,
/// `0x7A8CC0`, `0x7A8CAC`, `0x7A8C98`), slot `77 + k` taking `k % 4`.
pub const STOCK_COLOURS: [&str; 4] = [
    "VINYL_L1_COLOR09",
    "VINYL_L1_COLOR02",
    "VINYL_L2_COLOR11",
    "VINYL_L1_COLOR01",
];

/// The colour groups (`0x8A43C8`, five of four names, hashed at boot by
/// `0x77F520`; the count `0x802DE0`).
pub const PALETTE: [[&str; 4]; 5] = [
    [
        "VINYL_L1_COLOR01",
        "VINYL_L1_COLOR02",
        "VINYL_L2_COLOR11",
        "VINYL_L1_COLOR09",
    ],
    [
        "VINYL_L1_COLOR01",
        "VINYL_L1_COLOR02",
        "VINYL_L1_COLOR03",
        "VINYL_L1_COLOR04",
    ],
    [
        "VINYL_L1_COLOR02",
        "VINYL_L1_COLOR03",
        "VINYL_L1_COLOR04",
        "VINYL_L1_COLOR05",
    ],
    [
        "VINYL_L1_COLOR02",
        "VINYL_L3_COLOR12",
        "VINYL_L3_COLOR13",
        "VINYL_L3_COLOR14",
    ],
    [
        "VINYL_L1_COLOR02",
        "VINYL_L3_COLOR18",
        "VINYL_L3_COLOR19",
        "VINYL_L3_COLOR20",
    ],
];

/// The paints the spoiler (69) and the exhaust tip (71) are matched to a
/// body paint by (`0x8A4418`, five rows of 40 bytes, the count `0x802DDC`,
/// filled at boot by `0x77F2D0`): the body's paint and five choices.
pub const MATCHED: [(&str, [&str; 5]); 5] = [
    (
        "GLOSS_L1_COLOR02",
        [
            "GLOSS_L1_COLOR02",
            "GLOSS_L1_COLOR07",
            "GLOSS_L2_COLOR02",
            "GLOSS_L2_COLOR07",
            "GLOSS_L2_COLOR13",
        ],
    ),
    (
        "GLOSS_L1_COLOR03",
        [
            "GLOSS_L1_COLOR03",
            "GLOSS_L1_COLOR02",
            "GLOSS_L2_COLOR01",
            "GLOSS_L2_COLOR06",
            "GLOSS_L3_TEST07",
        ],
    ),
    (
        "GLOSS_L2_COLOR01",
        [
            "GLOSS_L2_COLOR01",
            "GLOSS_L2_COLOR02",
            "GLOSS_L2_COLOR07",
            "GLOSS_L2_COLOR11",
            "GLOSS_L2_COLOR03",
        ],
    ),
    (
        "GLOSS_L2_COLOR17",
        [
            "GLOSS_L2_COLOR17",
            "GLOSS_L1_COLOR02",
            "GLOSS_L1_COLOR04",
            "GLOSS_L2_COLOR01",
            "GLOSS_L2_COLOR07",
        ],
    ),
    (
        "METAL_L2_COLOR01",
        [
            "METAL_L2_COLOR01",
            "GLOSS_L1_COLOR02",
            "GLOSS_L1_COLOR07",
            "METAL_L2_COLOR05",
            "METAL_L3_TEST04",
        ],
    ),
];

/// `0x784260`, `0x784358`: the tier's half and the general bucket's tenth.
const HALF: f32 = 0.5;
const TENTH: f32 = f32::from_bits(0x3DCC_CCCD);

/// `0x5995E0`: a category's tier, its level plus a half, truncated.
pub fn tier(level: f32) -> usize {
    (f64::from(level) + f64::from(HALF)).trunc().clamp(0.0, 3.0) as usize
}

/// The buckets `0x6374B0` and `0x632EC0` roll by: each category's tier, the
/// general one (the tiers' sum, stored as a float, by a tenth, stored) and
/// the paint's (the same product, not stored).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Buckets {
    pub tiers: [usize; 10],
    pub general: usize,
    pub paint: usize,
}

impl Buckets {
    pub fn of(levels: &[f32; 10]) -> Buckets {
        let tiers = levels.map(tier);
        let mut total = 0.0f32;
        for &t in &tiers {
            total = (f64::from(total) + t as f64) as f32;
        }
        let product = f64::from(total) * f64::from(TENTH);
        Buckets {
            tiers,
            general: ((product as f32).trunc() as usize).min(3),
            paint: (product.trunc() as usize).min(3),
        }
    }

    /// A row's bucket by its slot (`0x637820`, `0x637810`).
    pub fn row(&self, slot: usize) -> usize {
        let target = match slot {
            1..=27 => usize::from(SLOT_DISPATCH[slot - 1]),
            _ => 3,
        };
        target_category(JUMP_TARGETS[target]).map_or(self.general, |category| self.tiers[category])
    }
}

/// The tier a roll falls in (`0x6375A0`'s scan): the first whose running
/// sum of weights is past it, 4 when none is.
pub fn weighted(roll: u32, weights: &[i8; 4]) -> usize {
    let mut sum = 0i32;
    for (t, &w) in weights.iter().enumerate() {
        sum += i32::from(w);
        if (roll as i32) < sum {
            return t;
        }
    }
    4
}

/// The aero's target (`0x6399D0`'s head, `0x599600`'s thirds): a third of
/// the tyres', suspension's and weight's thirds, each sum stored, clamped
/// to 0 (`0x7D7D3C`) and 1 (`0x784250`).
pub fn aero_target(levels: &[f32; 10]) -> f32 {
    let third = f64::from(crate::ai_planner_tables::THIRD);
    let a = (f64::from(levels[8]) * third) as f32;
    let b = (f64::from(levels[5]) * third + f64::from(a)) as f32;
    let t = ((f64::from(levels[0]) * third + f64::from(b)) * third) as f32;
    if t <= 0.0 {
        0.0
    } else if t > 1.0 {
        1.0
    } else {
        t
    }
}

/// A racer's aero fitted as `0x6399D0` fits it (argument 1): category 9 to
/// [`aero_target`] (`0x5A6880`). The target.
pub fn fit_aero(shop: &Shop, state: &mut FitState) -> f32 {
    let target = aero_target(&state.levels);
    fit_category(shop, state, target, AERO);
    target
}

/// A fit's state from its parts, each category's level summed
/// (`0x5A6580`).
pub fn state_of(shop: &Shop, parts: impl IntoIterator<Item = usize>) -> FitState {
    let mut state = FitState::new(parts, 0.0);
    for category in 0..10 {
        amount(shop, &mut state, category);
    }
    state
}

/// The fitted parts as `Shop::looks` and the car builder take them.
pub fn mask(state: &FitState) -> [bool; PART_COUNT] {
    let mut mask = [false; PART_COUNT];
    for &part in &state.parts {
        if let Some(on) = mask.get_mut(part) {
            *on = true;
        }
    }
    mask
}

/// How a racer's look is made.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Kind<'a> {
    /// A race's `RANDOM` car (`0x5260B0`): the stock look, then
    /// `0x6374B0`.
    Random,
    /// Free roam's racer (`0x53F000`): the stock look, the pre-fit paint
    /// and neon, then `0x6374B0`.
    Ambient,
    /// A car the slot names (`0x637270`): the preset's 170 hashes.
    Preset(&'a [u32]),
}

impl Kind<'_> {
    pub fn label(&self) -> &'static str {
        match self {
            Kind::Random => "random",
            Kind::Ambient => "free roam's",
            Kind::Preset(_) => "a preset's",
        }
    }
}

/// One car's parts as the appearance asks for them.
pub struct Dresser<'a> {
    db: &'a PartsDatabase,
    owners: &'a OwnerTable,
    /// The car type's name (`+0`) and its hash.
    name: String,
    car: u32,
    /// The paint its record names (`+0x84C`).
    stock_paint: u32,
    /// Its wheels' radii (`+0xDC` to `+0xDE`).
    dims: Option<CarDims>,
    /// The database's parts by their slot, listed once for every query.
    by_slot: Vec<Vec<usize>>,
    /// The queries asked, by slot and level.
    cache: RefCell<HashMap<(usize, i32), Vec<usize>>>,
    /// `0x61BCD0`'s writes made, by the wide body's and the hood's parts.
    refreshes: RefCell<HashMap<(Option<usize>, Option<usize>), Refresh>>,
}

impl<'a> Dresser<'a> {
    /// The car type `model` (`CarTypeInfo`'s index) of `globalb`.
    pub fn new(
        db: &'a PartsDatabase,
        owners: &'a OwnerTable,
        globalb: &[u8],
        model: usize,
    ) -> Option<Dresser<'a>> {
        let name = CarDims::name(globalb, model)?;
        let record = crate::car_suspension::car_table_base(globalb)?
            + model * crate::car_suspension::RECORD_STRIDE;
        let at = record + crate::car_paint::STOCK_PAINT_AT;
        let stock_paint = u32::from_le_bytes(globalb.get(at..at + 4)?.try_into().ok()?);
        let mut by_slot = vec![Vec::new(); 256];
        for (index, part) in db.parts.iter().enumerate() {
            by_slot[usize::from(part.slot)].push(index);
        }
        Some(Dresser {
            db,
            owners,
            car: bstring_hash(&name),
            name,
            stock_paint,
            dims: CarDims::read(globalb, model),
            by_slot,
            cache: RefCell::default(),
            refreshes: RefCell::default(),
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// `0x631A20`/`0x61B980`: the car's parts of `slot` at `level` (-1 any)
    /// and, when given, of hash `hash` (0 is none), in the owners' order
    /// (`reward_choices::query_hash`).
    pub fn query(&self, slot: usize, level: i32, hash: Option<u32>) -> Vec<usize> {
        self.listed(slot, level, |list| match hash.filter(|&hash| hash != 0) {
            Some(hash) => list
                .iter()
                .copied()
                .filter(|&part| self.db.parts[part].hash == hash)
                .collect(),
            None => list.to_vec(),
        })
    }

    /// The first of [`Self::query`], none when it is empty (`0x61BC80` at
    /// a level, `0x61B980` from the start).
    pub fn first(&self, slot: usize, level: i32, hash: Option<u32>) -> Option<usize> {
        self.listed(slot, level, |list| match hash.filter(|&hash| hash != 0) {
            Some(hash) => list
                .iter()
                .copied()
                .find(|&part| self.db.parts[part].hash == hash),
            None => list.first().copied(),
        })
    }

    /// The car's parts of `slot` at `level`, listed once.
    fn listed<R>(&self, slot: usize, level: i32, read: impl FnOnce(&[usize]) -> R) -> R {
        let Some(&db_slot) = DB_SLOT.get(slot) else {
            return read(&[]);
        };
        let mut cache = self.cache.borrow_mut();
        let list = cache.entry((slot, level)).or_insert_with(|| {
            let candidates = &self.by_slot[usize::from(db_slot)];
            query_among(
                self.db,
                self.owners,
                self.car,
                slot as u32,
                level,
                candidates,
            )
        });
        read(list)
    }

    /// A write as the original makes it (`0x631D20`, and inline behind its
    /// guard in `0x637040`, `0x637270`, `0x6374B0` and the rest):
    /// [`Config::write`], then, when it wrote, `0x61BCD0`
    /// ([`Self::refresh`]).
    pub fn set(&self, config: &mut Config, slot: usize, part: Option<usize>) {
        if config.write(slot, part) {
            self.refresh(config);
        }
    }

    /// `0x61BCD0`'s writes to the configuration, which it makes over all
    /// 170 slots after every write. At slot 6 (`0x61BF19` to `0x61C20C`),
    /// on a wide body (its part above level 0, `k` its tier `& 0x1F`): the
    /// layouts `<car>_WIDE<k>_` [`WIDE_DECALS`] into 59 to 62 and the doors
    /// `<car>_KITW0<k>_DOOR_` [`DOOR_PIECES`] into 17 to 22; else each of
    /// 17 to 22 its slot's first part, and 59 to 62 left as they are. At
    /// slot 9 (`0x61BE3D` to `0x61BED3`), with a hood: slot 25 the first
    /// part named by the hood's `HOODUNDER` (`0x7A8638`), or the first of
    /// any where the hood has none; without one, left. Each a part of any
    /// level (`0x61B980`, -1), none when not found. They go round the
    /// setter, so neither guard nor [`Config::writes`] sees them.
    pub fn refresh(&self, config: &mut Config) {
        let key = (config.parts[WIDE_BODY_SLOT], config.parts[HOOD_SLOT]);
        let cached = self.refreshes.borrow().get(&key).copied();
        let refresh = cached.unwrap_or_else(|| {
            let made = self.refreshed(key.0, key.1);
            self.refreshes.borrow_mut().insert(key, made);
            made
        });
        for (&slot, part) in DOOR_SLOTS.iter().zip(refresh.doors) {
            config.parts[slot] = part;
        }
        if let Some(layouts) = refresh.wide_decals {
            for (&slot, part) in WIDE_DECAL_SLOTS.iter().zip(layouts) {
                config.parts[slot] = part;
            }
        }
        if let Some(under) = refresh.under {
            config.parts[HOOD_UNDER_SLOT] = under;
        }
    }

    /// [`Self::refresh`]'s writes for a wide body's part and a hood's.
    fn refreshed(&self, body: Option<usize>, hood: Option<usize>) -> Refresh {
        let wide = body
            .map(|part| self.db.parts[part])
            .filter(|part| part.level() > 0);
        let (doors, wide_decals) = match wide {
            Some(kit) => {
                let kit = kit.tier & 0x1F;
                let named =
                    |slot: usize, name: String| self.first(slot, -1, Some(bstring_hash(&name)));
                (
                    std::array::from_fn(|k| {
                        let name = format!("{}_KITW0{kit}_DOOR_{}", self.name, DOOR_PIECES[k]);
                        named(DOOR_SLOTS[k], name)
                    }),
                    Some(std::array::from_fn(|k| {
                        let name = format!("{}_WIDE{kit}_{}", self.name, WIDE_DECALS[k]);
                        named(WIDE_DECAL_SLOTS[k], name)
                    })),
                )
            }
            None => (
                std::array::from_fn(|k| self.first(DOOR_SLOTS[k], -1, None)),
                None,
            ),
        };
        let under = hood.map(|hood| {
            let named = self.db.attribute(&self.db.parts[hood], attr::HOODUNDER);
            self.first(HOOD_UNDER_SLOT, -1, named)
        });
        Refresh {
            doors,
            wide_decals,
            under,
        }
    }

    /// `0x631CB0`: one of the slot's parts at `level`, a draw over them; none
    /// and no draw when it has none.
    pub fn pick(&self, slot: usize, level: i32, draw: &mut dyn FnMut(u32) -> u32) -> Option<usize> {
        choose(&self.query(slot, level, None), draw)
    }

    /// `0x637040(0)`: the stock look.
    pub fn stock(&self, config: &mut Config) {
        for slot in 0..SLOTS {
            if (64..=67).contains(&slot) || (97..=152).contains(&slot) {
                continue;
            }
            let part = if slot == 63 {
                self.first(63, -1, Some(self.stock_paint))
            } else {
                self.first(slot, 0, None)
            };
            if part.is_some() {
                self.set(config, slot, part);
            }
        }
        for slot in 77..=92 {
            let colour = bstring_hash(STOCK_COLOURS[(slot - 77) % 4]);
            self.set(config, slot, self.first(slot, -1, Some(colour)));
        }
    }

    /// `0x6371E0` and `0x6371A0(154, 2)`: free roam's paint of any level and
    /// the vinyl layers cleared, then a level-2 neon.
    pub fn prefit(&self, config: &mut Config, draw: &mut dyn FnMut(u32) -> u32) {
        let paints = self.query(63, -1, None);
        if let Some(paint) = choose(&paints, draw) {
            self.set(config, 63, Some(paint));
            for slot in 64..=67 {
                self.set(config, slot, None);
            }
        }
        self.set(config, 154, self.pick(154, 2, draw));
    }

    /// A row's part: a tier by its weights at `bucket`, then a part of it;
    /// past the weights the stock part where the row falls back, else none.
    fn row(&self, row: &Row, bucket: usize, draw: &mut dyn FnMut(u32) -> u32) -> Option<usize> {
        let t = weighted(draw(100), &row.weights[bucket]);
        if t == 4 {
            return if row.fallback {
                self.first(row.slot, 0, None)
            } else {
                None
            };
        }
        self.pick(row.slot, t as i32, draw)
    }

    /// `0x632DE0`: the wheels of a level whose outer radius is the car's and
    /// inner radius within its, at most 128.
    pub fn wheels(&self, level: i32) -> Vec<usize> {
        let Some(dims) = self.dims else {
            return Vec::new();
        };
        let byte = |part: usize, key: u32| {
            self.db.attribute(&self.db.parts[part], key).unwrap_or(0) as u8 as i8
        };
        let mut out = Vec::new();
        for part in self.query(29, level, None) {
            let inner = byte(part, attr::INNER_RADIUS);
            if byte(part, attr::OUTER_RADIUS) == dims.outer
                && (dims.min_inner..=dims.max_inner).contains(&inner)
            {
                out.push(part);
            }
            if out.len() == WHEEL_LIMIT {
                break;
            }
        }
        out
    }

    /// `0x61C4B0`: the vinyls of a level (-1 any) whose variant is one of
    /// `variants`, once per entry it matches, at most 512.
    pub fn vinyl(&self, level: i32, variants: &[u8]) -> Vec<usize> {
        let mut out = Vec::new();
        for part in self.query(64, level, None) {
            let variant = self.db.parts[part].tier & 0x1F;
            for &v in variants {
                if variant == v {
                    out.push(part);
                }
            }
            if out.len() == VINYL_LIMIT {
                break;
            }
        }
        out
    }

    /// `0x6374B0`: the random appearance at `levels`.
    pub fn appearance(
        &self,
        config: &mut Config,
        levels: &[f32; 10],
        draw: &mut dyn FnMut(u32) -> u32,
    ) {
        let buckets = Buckets::of(levels);
        for row in &ROWS {
            let part = self.row(row, buckets.row(row.slot), draw);
            self.set(config, row.slot, part);
        }
        // The front bumper's kit: its rear bumper and skirts with it, or
        // all three stock without one.
        match config.parts[1] {
            None => {
                for slot in [1, 2, 11] {
                    self.set(config, slot, self.first(slot, 0, None));
                }
            }
            Some(front) => {
                let kit = self.db.parts[front].tier & 0x1F;
                let named = |slot: usize, piece: &str| {
                    let name = format!("{}_KIT{kit:02}_{piece}", self.name);
                    self.first(slot, -1, Some(bstring_hash(&name)))
                };
                if let (Some(rear), Some(skirt)) = (named(2, "REAR_BUMPER"), named(11, "SKIRT")) {
                    self.set(config, 1, Some(front));
                    self.set(config, 2, Some(rear));
                    self.set(config, 11, Some(skirt));
                }
            }
        }
        // The wheels, on both axles.
        let t = weighted(draw(100), &WHEEL[buckets.tiers[8]]);
        if let Some(wheel) = choose(&self.wheels(t as i32), draw) {
            self.set(config, 29, Some(wheel));
            self.set(config, 30, Some(wheel));
        }
        self.paint(config, buckets.paint, draw);
    }

    /// `0x632EC0`: a one-off vinyl or three layers and their colours, the
    /// body paint, and its matched spoiler and exhaust paints.
    pub fn paint(&self, config: &mut Config, bucket: usize, draw: &mut dyn FnMut(u32) -> u32) {
        if draw(100) < ONEOFF_CHANCE[bucket] {
            if let Some(vinyl) = choose(&self.vinyl(-1, &ONEOFF_VARIANTS), draw) {
                for slot in [65, 66, 67] {
                    self.set(config, slot, None);
                }
                self.set(config, 64, Some(vinyl));
            }
        } else {
            let layers: [(&[[i8; 4]; 4], &[u8]); 3] = [
                (&VINYL_B, &BODY_VARIANTS),
                (&VINYL_C, &LAYER_VARIANTS),
                (&VINYL_A, &TOP_VARIANTS),
            ];
            let mut chosen = [None; 3];
            for (k, (weights, variants)) in layers.into_iter().enumerate() {
                let t = weighted(draw(100), &weights[bucket]);
                chosen[k] = choose(&self.vinyl(t as i32, variants), draw);
            }
            for (k, part) in chosen.into_iter().enumerate() {
                self.set(config, 64 + k, part);
            }
            // Slot 67 is kept. The colours of layers 64 to 66: a shuffle of
            // a group's four (`0x610570`).
            for base in [77, 81, 85] {
                let mut order = [0usize, 1, 2, 3];
                for i in 0..4 {
                    let j = draw(4) as usize;
                    order.swap(i, j);
                }
                let group = &PALETTE[draw(PALETTE.len() as u32) as usize];
                for (i, &k) in order.iter().enumerate() {
                    let colour = bstring_hash(group[k]);
                    self.set(config, base + i, self.first(base + i, -1, Some(colour)));
                }
            }
        }
        let row = &ROWS[BODY_PAINT_ROW];
        let body = self.row(row, bucket, draw);
        self.set(config, row.slot, body);
        if let Some(paint) = config.parts[63] {
            let hash = self.db.parts[paint].hash;
            for (body, choices) in &MATCHED {
                if bstring_hash(body) != hash {
                    continue;
                }
                let i = draw(choices.len() as u32) as usize;
                let j = draw(choices.len() as u32) as usize;
                self.set(
                    config,
                    69,
                    self.first(69, -1, Some(bstring_hash(choices[i]))),
                );
                self.set(
                    config,
                    71,
                    self.first(71, -1, Some(bstring_hash(choices[j]))),
                );
            }
        }
    }

    /// `0x6399D0`'s tail: the engine (13) and the front brake (27) at the
    /// levels the performance parts give (`Shop::looks`), where found.
    pub fn looks(&self, config: &mut Config, (engine, brake): (u8, u8)) {
        for (slot, level) in [(13, engine), (27, brake)] {
            if let Some(part) = self.first(slot, i32::from(level), None) {
                self.set(config, slot, Some(part));
            }
        }
    }

    /// `0x637270`: a preset's look from a cleared configuration (`0x610270`
    /// and the stock look; the original keeps the configuration of a car of
    /// the same model, which every slot it rewrites makes the same).
    pub fn preset(&self, config: &mut Config, hashes: &[u32]) {
        *config = Config::default();
        self.stock(config);
        for (slot, &hash) in hashes.iter().enumerate().take(SLOTS) {
            if hash != 1 && !protected(slot) {
                let part = if hash == 0 {
                    None
                } else {
                    self.first(slot, -1, Some(hash))
                };
                self.set(config, slot, part);
            }
            if slot == 8 {
                self.set(config, 8, self.first(8, -1, None));
            }
        }
    }

    /// A racer dressed: its kind's look, then the performance looks.
    /// `levels` are its categories' after the aero fit ([`fit_aero`]),
    /// `looks` what its parts put on (`Shop::looks`).
    pub fn dress(
        &self,
        kind: Kind,
        levels: &[f32; 10],
        looks: (u8, u8),
        draw: &mut dyn FnMut(u32) -> u32,
    ) -> Config {
        let mut config = Config::default();
        match kind {
            Kind::Preset(hashes) => self.preset(&mut config, hashes),
            Kind::Random => {
                self.stock(&mut config);
                self.appearance(&mut config, levels, draw);
            }
            Kind::Ambient => {
                // `0x4FEAF0`'s stock look, then `0x637190`'s, the same.
                self.stock(&mut config);
                self.prefit(&mut config, draw);
                self.appearance(&mut config, levels, draw);
            }
        }
        self.looks(&mut config, looks);
        config
    }

    /// The port's terms of a configuration (see the module).
    pub fn look(&self, config: &Config) -> Look {
        let db = self.db;
        let mut look = Look::default();
        for slot in BodySlot::ALL {
            let car_slot = slot.car_slot() as usize;
            let Some(part) = config.parts[car_slot] else {
                continue;
            };
            if db
                .attribute(&db.parts[part], attr::CARBONFIBRE)
                .is_some_and(|value| value != 0)
            {
                look.carbon += 1;
            }
            let p = &db.parts[part];
            look.body.push((slot, p.hash, p.level()));
        }
        look.custom = (0..SLOTS)
            .filter(|&slot| custom_slot(slot))
            .filter_map(|slot| Some((slot as u16, db.parts[config.parts[slot]?].hash)))
            .collect();
        look
    }

    /// The look for the run log: the paint, the rim, the vinyls, the
    /// component paints, the window tint, the neon and the bulbs.
    pub fn describe(&self, config: &Config) -> String {
        let name = |slot: usize| {
            config.parts[slot].map_or("none".to_string(), |part| {
                self.db.name(&self.db.parts[part]).to_string()
            })
        };
        let vinyls: Vec<String> = (64..=67)
            .filter(|&slot| config.parts[slot].is_some())
            .map(|slot| format!("{slot} {}", name(slot)))
            .collect();
        format!(
            "paint {}, rim {}, vinyls [{}], spoiler paint {}, exhaust paint {}, rim paint {}, window tint {}, neon {}, bulbs {}",
            name(63),
            name(29),
            vinyls.join(", "),
            name(69),
            name(71),
            name(73),
            name(153),
            name(154),
            name(159),
        )
    }
}

/// One of a list, a draw over it; none and no draw for an empty list (the
/// original guards every one).
fn choose(list: &[usize], draw: &mut dyn FnMut(u32) -> u32) -> Option<usize> {
    if list.is_empty() {
        return None;
    }
    list.get(draw(list.len() as u32) as usize).copied()
}

/// The slots the car loader reads beside the body's: the rims (29, 30), the
/// decals' layouts (52 to 62) and positions (97 to 152), the paint (63),
/// the vinyls and their colours (64 to 67, 77 to 92), the component paints
/// (68 to 76), the window tint (153), the neon (154), the bulbs (159) and
/// the purge (162, NOS_PURGE: `0x634800` builds a car's purge lists from its
/// own slot, none with none). The player's `custom` carries 162 the same
/// way.
fn custom_slot(slot: usize) -> bool {
    matches!(
        slot,
        29 | 30 | 52..=92 | 93 | 96 | 97..=152 | 153 | 154 | 159 | 162
    )
}

/// A look in the port's terms: the Body shop's parts by slot (hash and
/// level) and the customisation slots' part hashes, as `savegame::CarSave`
/// keeps a car's.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub body: Vec<(BodySlot, u32, u8)>,
    pub custom: Vec<(u16, u32)>,
    /// How many of its body parts are carbon fibre.
    pub carbon: usize,
}

impl Look {
    /// The choice on a car whose catalogue is `catalogue`: each part found
    /// by its hash, stock where it is not; and how many above stock were
    /// not found (a part whose solids the car's geometry does not hold).
    pub fn fitted(&self, catalogue: &Catalogue) -> (Fitted, usize) {
        let mut fitted = Fitted::default();
        let mut missing = 0;
        for &(slot, hash, level) in &self.body {
            match catalogue
                .options(slot)
                .iter()
                .position(|option| option.hash == hash)
            {
                Some(index) => fitted.choice[slot.index()] = index,
                None if level > 0 => missing += 1,
                None => {}
            }
        }
        (fitted, missing)
    }

    /// A customisation slot's part hash.
    #[cfg(test)]
    pub fn part(&self, slot: u16) -> Option<u32> {
        self.custom
            .iter()
            .find(|&&(s, _)| s == slot)
            .map(|&(_, hash)| hash)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::OnceLock;

    struct World {
        globalb: Vec<u8>,
        db: PartsDatabase,
        owners: OwnerTable,
        shop: Shop,
    }

    fn world() -> Option<&'static World> {
        static WORLD: OnceLock<Option<World>> = OnceLock::new();
        WORLD
            .get_or_init(|| {
                let raw = ["../nfsu2/GLOBAL/GLOBALB.BUN"]
                    .iter()
                    .find_map(|path| std::fs::read(path).ok())?;
                let globalb = if raw.starts_with(b"JDLZ") {
                    gizmo_nfs::compression::decompress(&raw).ok()?
                } else {
                    raw
                };
                Some(World {
                    db: PartsDatabase::parse(&globalb)?,
                    owners: OwnerTable::parse(&globalb)?,
                    shop: Shop::parse(&globalb)?,
                    globalb,
                })
            })
            .as_ref()
    }

    fn dresser(w: &World, model: usize) -> Dresser<'_> {
        Dresser::new(&w.db, &w.owners, &w.globalb, model).expect("a car type")
    }

    /// The generator, its calls traced: (divisor, state) each.
    struct Traced {
        rng: crate::career::Rng,
        calls: Vec<(u32, u32)>,
    }

    impl Traced {
        fn new(seed: u32) -> Traced {
            Traced {
                rng: crate::career::Rng(seed),
                calls: Vec::new(),
            }
        }

        fn draw(&mut self, n: u32) -> u32 {
            assert!(n > 0, "a draw over nothing");
            self.calls.push((n, self.rng.0));
            self.rng.draw(n)
        }
    }

    /// `0x61BCD0`'s own writes. The 350Z's preset wears its `ARMAGEDDON`
    /// wide body (level 4, kit 3): its hashes clear 59 to 62, and every
    /// later write's refresh puts `350Z_WIDE3_DECAL_*_RECT_MEDIUM` back
    /// there and the kit's doors, panels and sills in 17 to 22. R4's
    /// `PEUGOT` (model 0, seed 0) is given hood 8499, which names no
    /// underside, so slot 25 takes the first of the car's. Without a wide
    /// body 17 to 22 are each slot's first part and 59 to 62 keep the stock
    /// look's. Each of the 310 hoods that names an underside finds it. The
    /// refresh goes round the setter: no write of slot 25 is recorded.
    #[test]
    fn the_refresh_writes_its_own_slots() {
        let Some(w) = world() else {
            return;
        };
        assert_eq!(bstring_hash("HOODUNDER"), attr::HOODUNDER);
        let hash = |part: Option<usize>| part.map(|part| w.db.parts[part].hash);
        // The 350Z's preset.
        let preset = crate::career_dday::preset(&w.globalb, 0x38B8_AFDC).expect("the preset");
        let model = crate::car_suspension::car_index(&w.globalb, &preset.model).unwrap();
        let d = dresser(w, model as usize);
        assert_eq!(d.name(), "350Z");
        let mut config = Config::default();
        d.preset(&mut config, &preset.parts);
        let body = w.db.parts[config.parts[6].expect("a wide body")];
        assert_eq!((body.level(), body.tier & 0x1F), (4, 3));
        assert!(preset.parts[59..=62].iter().all(|&hash| hash == 0));
        let layouts: Vec<Option<usize>> =
            WIDE_DECAL_SLOTS.iter().map(|&s| config.parts[s]).collect();
        assert_eq!(layouts, [Some(2143), Some(2147), Some(2151), Some(2155)]);
        for (&slot, decal) in WIDE_DECAL_SLOTS.iter().zip(WIDE_DECALS) {
            let name = format!("350Z_WIDE3_{decal}");
            assert_eq!(
                hash(config.parts[slot]),
                Some(bstring_hash(&name)),
                "{name}"
            );
        }
        for (&slot, piece) in DOOR_SLOTS.iter().zip(DOOR_PIECES) {
            let name = format!("350Z_KITW03_DOOR_{piece}");
            assert_eq!(
                hash(config.parts[slot]),
                Some(bstring_hash(&name)),
                "{name}"
            );
        }
        // The layouts the decal draw takes on that kit's doors and quarters
        // (`car_decals::Layouts::drawn`) are the ones the refresh writes.
        let layouts = crate::car_decals::Layouts::parse(&w.db, "350Z");
        for (k, &slot) in WIDE_DECAL_SLOTS.iter().enumerate() {
            let zone = crate::car_decals::LEFT_DOOR + k;
            let drawn = layouts.drawn(zone, None, Some(3)).map(|layout| layout.hash);
            assert_eq!(drawn, hash(config.parts[slot]), "zone {zone}");
        }
        assert!(config.writes.iter().all(|&(slot, _)| slot != 25));
        // R4's `PEUGOT`, the random appearance from a cleared configuration.
        let d = dresser(w, 0);
        let mut rng = crate::career::Rng(0);
        let mut config = Config::default();
        let levels = [0.0, 3.0, 1.0, 2.0, 3.0, 0.0, 1.0, 2.0, 3.0, 0.0];
        d.appearance(&mut config, &levels, &mut |n| rng.draw(n));
        assert_eq!(config.parts[9], Some(8499));
        assert_eq!(w.db.attribute(&w.db.parts[8499], attr::HOODUNDER), None);
        assert_eq!(config.parts[25], Some(8654));
        assert_eq!(config.parts[25], d.first(25, -1, None));
        // No wide body: the doors each slot's first, the layouts the stock
        // look's level-0 ones.
        let mut config = Config::default();
        d.stock(&mut config);
        assert!(config.parts[6].is_none_or(|part| w.db.parts[part].level() == 0));
        for slot in DOOR_SLOTS {
            assert_eq!(config.parts[slot], d.first(slot, -1, None), "slot {slot}");
        }
        for slot in WIDE_DECAL_SLOTS {
            assert_eq!(config.parts[slot], d.first(slot, 0, None), "slot {slot}");
        }
        // Every hood naming its underside, on each of the 46 car types:
        // slot 25 the part so named.
        let mut named = 0;
        for model in 0..46 {
            let Some(d) = Dresser::new(&w.db, &w.owners, &w.globalb, model) else {
                continue;
            };
            for hood in d.query(9, -1, None) {
                let Some(under) = w.db.attribute(&w.db.parts[hood], attr::HOODUNDER) else {
                    continue;
                };
                let mut config = Config::default();
                d.set(&mut config, 9, Some(hood));
                assert_eq!(
                    hash(config.parts[25]),
                    Some(under),
                    "{} hood {hood}",
                    d.name()
                );
                named += 1;
            }
        }
        assert_eq!(named, 310);
    }

    /// A free-roam racer dressed whole from `GLOBALB.BUN`: the generator
    /// moves through the pre-fit paint's 270 and the neon's 8 and on, the
    /// random look rewrites both, and the look in the port's terms holds a
    /// paint of the paint catalogue, the rims on both axles, and every body
    /// part a part of its slot.
    #[test]
    fn a_free_roam_racer_is_dressed_from_globalb() {
        let Some(w) = world() else {
            return;
        };
        let paints = crate::car_paint::Catalogue::build(&w.db);
        let model = crate::car_suspension::car_index(&w.globalb, "240SX").unwrap() as usize;
        let d = dresser(w, model);
        let mut state = state_of(&w.shop, (0..PART_COUNT).filter(|p| p % 3 == 0));
        fit_aero(&w.shop, &mut state);
        let looks = w.shop.looks(&mask(&state));
        let mut dressed = 0;
        for seed in [1u32, 3, 0x9E37_79B9, 0x1234_5679] {
            let mut rng = Traced::new(seed);
            let config = d.dress(Kind::Ambient, &state.levels, looks, &mut |n| rng.draw(n));
            assert_eq!(rng.calls[0].0, 270);
            assert_eq!(rng.calls[1].0, 8);
            // The rows' first is the hood's tier.
            assert_eq!(rng.calls[2].0, 100);
            let look = d.look(&config);
            let paint = look.part(63).expect("a paint");
            assert!(paints.find(paint).is_some(), "{paint:08X}");
            assert_eq!(look.part(29), look.part(30));
            for &(slot, hash, _) in &look.body {
                let part = w.db.find(hash).expect("a part");
                assert_eq!(
                    part.slot,
                    crate::car_rating::DB_SLOT[slot.car_slot() as usize]
                );
            }
            assert!(!d.describe(&config).is_empty());
            dressed += 1;
        }
        assert_eq!(dressed, 4);
    }

    /// Every body part a racer's look makes above stock is an option of its
    /// car's Body shop (`car_body::Catalogue`, its geometry read), the
    /// carbon fibre ones too (item 212): forty free-roam dresses at each
    /// level of each car on the card.
    #[test]
    fn a_racers_body_parts_are_its_cars_options() {
        let Some(w) = world() else {
            return;
        };
        let (mut fitted, mut carbon, mut cars) = (0, 0, 0);
        for (model, name) in crate::car_suspension::player_car_names(&w.globalb) {
            let dir = format!("../nfsu2/CARS/{name}");
            let Ok(source) = crate::player_car::CarSource::read(
                &format!("{dir}/GEOMETRY.BIN"),
                &format!("{dir}/TEXTURES.BIN"),
                &w.globalb,
                &name,
            ) else {
                continue;
            };
            let d = dresser(w, model as usize);
            for seed in 0..40u32 {
                let levels = [(seed % 4) as f32; 10];
                let mut rng = crate::career::Rng(seed.wrapping_mul(0x9E37_79B9) | 1);
                let config = d.dress(Kind::Ambient, &levels, (0, 0), &mut |n| rng.draw(n));
                let look = d.look(&config);
                let (_, missing) = look.fitted(&source.catalogue);
                let left = 0;
                for &(slot, hash, level) in &look.body {
                    if level == 0 {
                        continue;
                    }
                    if source
                        .catalogue
                        .options(slot)
                        .iter()
                        .any(|o| o.hash == hash)
                    {
                        fitted += 1;
                        continue;
                    }
                    let part = w.db.find(hash).expect("a part");
                    panic!("{name} {slot:?} {} not an option", w.db.name(part));
                }
                assert_eq!(missing, left);
                carbon += look.carbon;
            }
            cars += 1;
        }
        if cars > 0 {
            assert!(
                fitted > 300 * cars && carbon > 60 * cars,
                "{fitted} {carbon}"
            );
        }
    }
}
