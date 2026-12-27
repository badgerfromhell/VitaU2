//! The Body shop (item 18): which of the car's own parts fill its body slots,
//! listed and fitted as the original does (`tools/research-run43/BODYSHOP_NOS.md`
//! section A).
//!
//! The original lists a slot's parts out of the parts database
//! (`car_parts_db`): the car's own entries of the slot's part type, less those
//! its family excludes (`0x61B670`: `EXCLUDE_UG1` on the Underground 1 cars of
//! `0x610020`, `EXCLUDE_UG2` on the Underground 2 cars of `0x6100A0`,
//! `EXCLUDE_SUV` on the three SUVs). A part names its solids by model row, a
//! primary and a secondary (the left and the right lamp, the two halves of a
//! split hood), four levels of detail each, and the original finds them by the
//! hash of the full name. The geometry keeps each solid's name clipped to 27
//! characters, which on a long car name loses the side as well as the level
//! of detail, so the hash out of the solid's header
//! (`car_markers::solid_headers`) is what matches here too.
//!
//! Every slot but a stock body is rebuilt from the database, the stock part
//! included: the runtime's stock selection keys parts by their clipped names,
//! and on the Lancer Evo 8 all six headlamp solids read
//! `LANCEREVO8_KIT00_HEADLIGHT_`. A stock body stays the stock selection's,
//! which picks a lower level of detail on the cars whose doors are baked into
//! it (`gizmo_nfs::select_car`).
//!
//! The car's own geometry fills bumpers, skirts, hoods, lamps and the
//! widebodies with their doors. Spoilers, roof scoops, side mirrors and
//! exhaust tips come from the owners the table `0x34607` names for the car
//! (`car_parts_db::OwnerTable`): the car's own stock part, then a shared
//! folder's (`CARS/SPOILER`, `CARS/ROOF`, `CARS/MIRRORS_POST` ...), whose
//! solids the loader seats at the car's markers. Carbon fibre is
//! `car_carbon`'s, the rims the rim browser's. Prices are the career's
//! (`0x34A1C`, `shop_prices`), charged to the bank (`bank`); what a career's
//! stage offers is `shop_access`'s.

use std::collections::HashSet;

use crate::car_markers::SolidHeader;
use crate::car_parts_db::{self, bstring_hash, OwnerTable, Part, PartsDatabase};

/// The shared folders under `CARS/` a body slot's owner can be, by the name
/// the owner table hashes (`0x7FA978`'s path table).
const SHARED_FOLDERS: [&str; 9] = [
    "SPOILER",
    "SPOILER_HATCH",
    "SPOILER_SUV",
    "ROOF",
    "MIRRORS_POST",
    "MIRRORS_BODY",
    "MIRRORS_SUV",
    "MIRRORS_HUMMER",
    "EXHAUST",
];

/// `EXCLUDE_UG1`, `EXCLUDE_UG2` and `EXCLUDE_SUV`: attribute keys whose hashes
/// match those names (`0x61B670`).
const EXCLUDE_UG1: u32 = 0xF793_4315;
const EXCLUDE_UG2: u32 = 0xF793_4316;
const EXCLUDE_SUV: u32 = 0xF793_3C86;

/// The Underground 1 cars (`0x610020`) and the Underground 2 cars
/// (`0x6100A0`), by name; both tests compare `bStringHash`es.
pub(crate) const UG1_CARS: [&str; 15] = [
    "MIATA", "GOLF", "RSX", "RX7", "350Z", "240SX", "CIVIC", "FOCUS", "PEUGOT", "SUPRA", "TIBURON",
    "CELICA", "ECLIPSE", "SENTRA", "SKYLINE",
];
pub(crate) const UG2_CARS: [&str; 13] = [
    "3000GT",
    "A3",
    "COROLLA",
    "CORSA",
    "G35",
    "GTO",
    "IMPREZAWRX",
    "IS300",
    "LANCEREVO8",
    "MUSTANGGT",
    "PEUGOT106",
    "RX8",
    "TT",
];
pub(crate) const SUV_CARS: [&str; 3] = ["NAVIGATOR", "HUMMER", "ESCALADE"];

/// The door pieces a widebody brings its own of: the doors, their panels and
/// their sills, left and right.
const DOOR_SLOTS: [u8; 6] = [17, 18, 19, 20, 21, 22];

pub const SLOT_COUNT: usize = 11;

/// The Body shop's rows, in the original's menu order (`0x545B50`), less
/// Rims and Carbon Fiber.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum BodySlot {
    FrontBumper,
    RearBumper,
    Skirt,
    Spoiler,
    Hood,
    RoofScoop,
    Headlights,
    Taillights,
    SideMirrors,
    ExhaustTip,
    Widebody,
}

impl BodySlot {
    pub const ALL: [BodySlot; SLOT_COUNT] = [
        BodySlot::FrontBumper,
        BodySlot::RearBumper,
        BodySlot::Skirt,
        BodySlot::Spoiler,
        BodySlot::Hood,
        BodySlot::RoofScoop,
        BodySlot::Headlights,
        BodySlot::Taillights,
        BodySlot::SideMirrors,
        BodySlot::ExhaustTip,
        BodySlot::Widebody,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// The original's row label (`VISUAL_PART_*`).
    /// Its category row's label's language hash: the icon option's third
    /// argument to `0x545700` in `0x545B50` (kept at `+0x2C`, drawn on
    /// `ICON_TITLE`). Every language file holds them.
    pub fn label(self) -> u32 {
        match self {
            BodySlot::FrontBumper => 0x739C_4A1B,
            BodySlot::RearBumper => 0x015C_767C,
            BodySlot::Skirt => 0x4E6C_2AF9,
            BodySlot::Spoiler => 0xBB03_4EA6,
            BodySlot::Hood => 0x028F_7092,
            BodySlot::RoofScoop => 0x7916_5861,
            BodySlot::Headlights => 0x3DC6_A111,
            BodySlot::Taillights => 0x6634_37A9,
            BodySlot::SideMirrors => 0x0DD3_5467,
            BodySlot::ExhaustTip => 0x2ACE_D725,
            BodySlot::Widebody => 0x945E_9BC5,
        }
    }

    /// Its name in the run log.
    /// The slot a log name names.
    pub fn from_log(text: &str) -> Option<BodySlot> {
        BodySlot::ALL.into_iter().find(|slot| slot.log() == text)
    }

    pub fn log(self) -> &'static str {
        match self {
            BodySlot::FrontBumper => "front",
            BodySlot::RearBumper => "rear",
            BodySlot::Skirt => "skirt",
            BodySlot::Spoiler => "spoiler",
            BodySlot::Hood => "hood",
            BodySlot::RoofScoop => "roof",
            BodySlot::Headlights => "head",
            BodySlot::Taillights => "tail",
            BodySlot::SideMirrors => "mirrors",
            BodySlot::ExhaustTip => "exhaust",
            BodySlot::Widebody => "wide",
        }
    }

    /// The database's part type (`0x802960`).
    /// The price row of an option of the slot: a carbon fibre part's is the
    /// Carbon Fiber row's (`0x501D70`: hoods 75, spoilers 74, roof scoops 70,
    /// mirrors 69; item 212), else [`BodySlot::shop_item`].
    pub fn price_item(self, carbon: bool) -> u32 {
        use crate::shop_prices::item;
        match (carbon, self) {
            (true, BodySlot::Hood) => item::CARBON_HOOD,
            (true, BodySlot::Spoiler) => item::CARBON_SPOILER,
            (true, BodySlot::RoofScoop) => item::CARBON_ROOF_SCOOP,
            (true, BodySlot::SideMirrors) => item::CARBON_MIRRORS,
            _ => self.shop_item(),
        }
    }

    /// Its shop item, which prices it (`0x501920`; `shop_prices`).
    pub fn shop_item(self) -> u32 {
        use crate::shop_prices::item;
        match self {
            BodySlot::FrontBumper => item::FRONT_BUMPER,
            BodySlot::RearBumper => item::REAR_BUMPER,
            BodySlot::Skirt => item::SKIRT,
            BodySlot::Spoiler => item::SPOILER,
            BodySlot::Hood => item::HOOD,
            BodySlot::RoofScoop => item::ROOF_SCOOP,
            BodySlot::Headlights => item::HEADLIGHT,
            BodySlot::Taillights => item::TAILLIGHT,
            BodySlot::SideMirrors => item::MIRRORS,
            BodySlot::ExhaustTip => item::EXHAUST,
            BodySlot::Widebody => item::WIDEBODY,
        }
    }

    /// Its icon in the parts browser's category row (`FrontB.lzc`).
    pub fn icon(self) -> &'static str {
        match self {
            BodySlot::FrontBumper => "VISUAL_PART_FRONT_BUMPER",
            BodySlot::RearBumper => "VISUAL_PART_REAR_BUMPER",
            BodySlot::Skirt => "VISUAL_PART_SIDE_SKIRT",
            BodySlot::Spoiler => "VISUAL_PART_SPOILER",
            BodySlot::Hood => "VISUAL_PART_HOOD",
            BodySlot::RoofScoop => "VISUAL_PART_ROOF_SCOOP",
            BodySlot::Headlights => "VISUAL_PART_HEAD_LIGHTS",
            BodySlot::Taillights => "VISUAL_PART_TAIL_LIGHTS",
            BodySlot::SideMirrors => "VISUAL_PART_SIDE_MIRRORS",
            BodySlot::ExhaustTip => "VISUAL_PART_MUFFLERTIP",
            BodySlot::Widebody => "VISUAL_PART_WIDE_BODY_KIT",
        }
    }

    fn database_slot(self) -> u8 {
        use car_parts_db::slot;
        match self {
            BodySlot::FrontBumper => slot::FRONT_BUMPER,
            BodySlot::RearBumper => slot::REAR_BUMPER,
            BodySlot::Skirt => slot::SKIRT,
            BodySlot::Spoiler => slot::SPOILER,
            BodySlot::Hood => slot::HOOD,
            BodySlot::RoofScoop => slot::ROOF_SCOOP,
            BodySlot::Headlights => slot::HEADLIGHT,
            BodySlot::Taillights => slot::BRAKELIGHT,
            BodySlot::SideMirrors => slot::WING_MIRROR,
            BodySlot::ExhaustTip => slot::EXHAUST,
            BodySlot::Widebody => slot::WIDE_BODY,
        }
    }

    /// The car slot the owner table is indexed by (`0x802DE8`), which is the
    /// database's part type below 27; the mirrors are car slot 32.
    pub fn car_slot(self) -> u32 {
        match self {
            BodySlot::SideMirrors => 32,
            other => u32::from(other.database_slot()),
        }
    }

    /// Whether the slot's options come through the owner table and may sit
    /// in a shared folder.
    pub fn is_shared(self) -> bool {
        matches!(
            self,
            BodySlot::Spoiler | BodySlot::RoofScoop | BodySlot::SideMirrors | BodySlot::ExhaustTip
        )
    }

    /// Whether a fitted wide body refuses the slot's parts (item 114):
    /// `0x566B98` shows `CUSTOMIZE_CONFIRM_MUST_REMOVE_WIDEBODY_FIRST`, "You
    /// must remove your wide body kit before you can install these parts.",
    /// when car slot 6's part is above level 0 and the part picked is of car
    /// slot 1, 2 or 11: the front bumpers, the rear bumpers and the skirts.
    pub fn needs_widebody_off(self) -> bool {
        matches!(self.car_slot(), 1 | 2 | 11)
    }

    /// Whether a fitted wide body keeps the slot from being drawn: `0x61BCD0`,
    /// run whenever a car slot is set, the preview's included, clears the
    /// visibility bytes (`+0x838`) of car slots 1, 2, 5, 11, 23 and 24, the
    /// bumpers, the body, the skirts, the fenders and the quarters, while
    /// slot 6's part is above level 0, and sets them again when it is not.
    /// It changes none of their parts (the slots it writes are 17 to 22, 25
    /// and 59 to 62, `racer_dress::Dresser::refresh`): a bumper fitted
    /// before the kit comes back with it off. Of the Body shop's rows, the
    /// bumpers and the skirts; the body is the kit's own option, and no car
    /// models fenders or quarters.
    pub fn hidden_by_wide_body(self) -> bool {
        matches!(self.car_slot(), 1 | 2 | 11 | 5 | 23 | 24)
    }
}

/// One option of a slot: its name, its level and its solids.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BodyOption {
    /// The database's display name: `STOCK`, `SNYPER`, `COPPERHEAD`.
    pub label: String,
    /// Its `LANGUAGEHASH`, the label the browser shows in its place where it
    /// has one (`0x545510` through `0x50E530`): "Stock Parts", the roof
    /// scoops', the plain and carbon hoods'.
    pub label_hash: Option<u32>,
    /// The part's own hash in the database (`+0`), which the original's
    /// customisation record stores for a fitted part (SAVES.md 3.2).
    pub hash: u32,
    /// 0 stock, 1 to 3 the shop's levels, 4 unique.
    pub level: u8,
    /// Each piece's four levels of detail, by full-name hash, 0 for none.
    pub pieces: Vec<[u32; 4]>,
    /// The full name of its first piece's top level of detail, when the
    /// database assembles it: the rear bumper's, for its exhaust markers.
    pub solid: Option<String>,
    /// The shared folder under `CARS/` whose geometry holds the pieces; `None`
    /// for the car's own.
    pub folder: Option<String>,
    /// Its `TEXTURE_NAME` attribute (`0x10C98090`), a name's hash: a lamp's
    /// base, which the original's replacement table continues with `_OFF`
    /// and `_GLASS_OFF` for the lamp placeholders (`0x4951F0`, `0x631E20`).
    pub texture_name: Option<u32>,
    /// A split hood's (the hood slot's tier index 5, `0x539960`): sold by
    /// the Car Specialties shop's Split Hoods row and left out of the Body
    /// shop's Hood row (`0x5449C0`).
    pub split: Option<SplitHood>,
    /// A carbon fibre part (`CARBONFIBRE` nonzero, `0x5449C0`, `0x634C85`):
    /// listed by the Body shop's Carbon Fiber row, not its own slot's row;
    /// a hood's draws its plain twin's solid with the carbon table
    /// (`car_carbon`).
    pub carbon: bool,
    /// `UNPAINTABLE` nonzero (`0x6509EC92`, the 9 `SPOILER_SUV` parts):
    /// refused paint as a carbon part is (`0x50F310`, item 212).
    pub unpaintable: bool,
}

/// What a split hood opens with (DOORS_HOODS.md B, C): `VERTSPLIT` its
/// halves front and back, else left and right; COPPERHEAD's halves at
/// their own rates (`<CAR>_STYLE22_HOOD`, `_CF`); the underside its
/// `HOODUNDER` names (`0x61BCD0`), by solid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SplitHood {
    pub vertsplit: bool,
    pub copperhead: bool,
    pub under_solids: [Option<String>; 2],
}

/// Every slot's options for one car, stock first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalogue {
    pub slots: [Vec<BodyOption>; SLOT_COUNT],
    /// The roof panel's two model rows (database slot 8, `TOP KIT00`), each
    /// four levels of detail by hash, where the car's geometry holds the
    /// first: the roof, with its sunroof on the four cars that hold the
    /// second, the full roof. See [`select`].
    pub roof: Option<[[u32; 4]; 2]>,
}

/// The database slot of the roof panel, `TOP KIT00`.
const TOP_SLOT: u8 = 8;

/// Which option fills each slot, by index into the catalogue; 0 is stock.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Fitted {
    pub choice: [usize; SLOT_COUNT],
}

impl Fitted {
    pub fn is_stock(&self) -> bool {
        self.choice.iter().all(|&choice| choice == 0)
    }

    /// What `0x6399D0` fits aero parts by: the levels of the front bumper,
    /// the rear bumper, the skirts and the spoiler, and whether a wide body
    /// of any level is fitted (`car_upgrades::Shop::fit_aero`).
    pub fn aero_levels(&self, catalogue: &Catalogue) -> ([u8; 4], bool) {
        let level = |slot: BodySlot| {
            catalogue.slots[slot.index()]
                .get(self.choice[slot.index()])
                .map_or(0, |option| option.level)
        };
        (
            [
                level(BodySlot::FrontBumper),
                level(BodySlot::RearBumper),
                level(BodySlot::Skirt),
                level(BodySlot::Spoiler),
            ],
            level(BodySlot::Widebody) != 0,
        )
    }

    /// `front SNYPER hood BEAST ...` for the run log; `stock` when nothing is
    /// fitted.
    pub fn summary(&self, catalogue: &Catalogue) -> String {
        if self.is_stock() {
            return "stock".to_string();
        }
        BodySlot::ALL
            .iter()
            .filter(|slot| self.choice[slot.index()] != 0)
            .map(|slot| {
                let label = catalogue.slots[slot.index()]
                    .get(self.choice[slot.index()])
                    .map_or("?", |option| option.label.as_str());
                format!("{} {}", slot.log(), label)
            })
            .collect::<Vec<_>>()
            .join(" ")
    }

    /// The set with option `index` fitted in `slot`, and the hashes of the
    /// parts that came off with it. Taking a wide body off puts the bumpers
    /// and the skirts back to stock: ours, a design ruling of
    /// 2026-10-03 (item 146), where the original's `0x61BCD0` only shows
    /// them again, so the parts fitted before the kit came back with it off.
    /// The parts taken off stay the car's, owned and free to fit again.
    pub fn fit(&self, catalogue: &Catalogue, slot: BodySlot, index: usize) -> (Fitted, Vec<u32>) {
        let mut fitted = *self;
        fitted.choice[slot.index()] = index;
        let mut off = Vec::new();
        if slot == BodySlot::Widebody
            && catalogue.wide_body_on(self)
            && !catalogue.wide_body_on(&fitted)
        {
            for under in BodySlot::ALL
                .into_iter()
                .filter(|slot| slot.needs_widebody_off())
            {
                let choice = &mut fitted.choice[under.index()];
                if *choice != 0 {
                    off.extend(
                        catalogue
                            .options(under)
                            .get(*choice)
                            .map(|option| option.hash),
                    );
                    *choice = 0;
                }
            }
        }
        (fitted, off)
    }
}

/// Whether the car's family excludes a part.
fn excluded(db: &PartsDatabase, part: &Part, car: &str) -> bool {
    let is = |cars: &[&str]| cars.iter().any(|name| name.eq_ignore_ascii_case(car));
    let flag = |key: u32| db.attribute(part, key).is_some_and(|value| value != 0);
    (is(&UG1_CARS) && flag(EXCLUDE_UG1))
        || (is(&UG2_CARS) && flag(EXCLUDE_UG2))
        || (is(&SUV_CARS) && flag(EXCLUDE_SUV))
}

/// A part's pieces that the geometry holds: each model row's four levels of
/// detail, by hash.
fn pieces(db: &PartsDatabase, part: &Part, car: &str, solids: &HashSet<u32>) -> Vec<[u32; 4]> {
    let mut out = Vec::new();
    for secondary in [false, true] {
        let mut lods = [0u32; 4];
        for (lod, hash) in lods.iter_mut().enumerate() {
            *hash = db.lod_hash(part, car, secondary, lod).unwrap_or(0);
        }
        if lods.iter().any(|hash| *hash != 0 && solids.contains(hash)) {
            out.push(lods);
        }
    }
    out
}

/// The car's own parts of a database slot: owned by the car, not excluded;
/// the carbon fibre twins only of the hoods, the one slot of the car's own
/// the Carbon Fiber row lists (item 212).
fn owned<'a>(db: &'a PartsDatabase, slot: u8, car: &'a str) -> impl Iterator<Item = &'a Part> {
    let owner = bstring_hash(car);
    db.in_slot(slot).filter(move |part| {
        part.kind == car_parts_db::kind::CAR
            && db.owner_hash(part) == Some(owner)
            && !excluded(db, part, car)
            && (slot == car_parts_db::slot::HOOD || !is_carbon(db, part))
    })
}

/// `UNPAINTABLE` nonzero (`0x50F310`).
fn is_unpaintable(db: &PartsDatabase, part: &Part) -> bool {
    db.attribute(part, car_parts_db::attr::UNPAINTABLE)
        .is_some_and(|value| value != 0)
}

/// `CARBONFIBRE` nonzero (`0x5449C0`).
fn is_carbon(db: &PartsDatabase, part: &Part) -> bool {
    db.attribute(part, car_parts_db::attr::CARBONFIBRE)
        .is_some_and(|value| value != 0)
}

/// The part's name as its first model row assembles it, at the top level of
/// detail: `240SX_KIT01_REAR_BUMPER_A`.
fn solid_name(db: &PartsDatabase, part: &Part, car: &str) -> Option<String> {
    db.lod_name(part, car, false, 0)
}

/// The token a widebody's name carries, `KITW01`, and so its doors'.
fn widebody_token(name: &str) -> Option<&str> {
    let at = name.find("_KITW")?;
    name.get(at + 1..at + 7)
}

/// A shared owner's parts of a slot: not excluded for the car, the carbon
/// fibre ones flagged, each with its pieces' levels of detail by hash. The
/// folder's geometry is not read here: the loader finds the pieces when one
/// is fitted, and a level-0 entry with no model ("NO ROOF SCOOP") stands for
/// nothing fitted.
fn shared_options(db: &PartsDatabase, slot: u8, car: &str, owner: &str) -> Vec<BodyOption> {
    let hash = bstring_hash(owner);
    db.in_slot(slot)
        .filter(|part| db.owner_hash(part) == Some(hash) && !excluded(db, part, car))
        .map(|part| {
            let pieces = [false, true]
                .into_iter()
                .map(|secondary| {
                    let mut lods = [0u32; 4];
                    for (lod, hash) in lods.iter_mut().enumerate() {
                        *hash = db.lod_hash(part, owner, secondary, lod).unwrap_or(0);
                    }
                    lods
                })
                .filter(|lods| lods.iter().any(|hash| *hash != 0))
                .collect();
            BodyOption {
                label: db.name(part).to_string(),
                label_hash: db.attribute(part, car_parts_db::attr::LANGUAGEHASH),
                hash: part.hash,
                level: part.level(),
                pieces,
                solid: db.lod_name(part, owner, false, 0),
                folder: Some(owner.to_string()),
                texture_name: db.attribute(part, car_parts_db::attr::TEXTURE_NAME),
                split: None,
                carbon: is_carbon(db, part),
                unpaintable: is_unpaintable(db, part),
            }
        })
        .collect()
}

/// A hood's split, when its tier index is 5.
fn split_hood(db: &PartsDatabase, part: &Part, car: &str) -> Option<SplitHood> {
    (part.slot == car_parts_db::slot::HOOD && part.tier_index() == 5).then(|| SplitHood {
        vertsplit: db
            .attribute(part, bstring_hash("VERTSPLIT"))
            .is_some_and(|value| value != 0),
        copperhead: [
            format!("{car}_STYLE22_HOOD"),
            format!("{car}_STYLE22_HOOD_CF"),
        ]
        .iter()
        .any(|name| bstring_hash(name) == part.hash),
        under_solids: db
            .attribute(part, bstring_hash("HOODUNDER"))
            .and_then(|hash| db.find(hash))
            .map_or([None, None], |under| {
                [false, true].map(|secondary| db.lod_name(under, car, secondary, 0))
            }),
    })
}

impl Catalogue {
    /// The car's options, from the database and the solids its geometry
    /// holds (by full-name hash); `owners` names where the shared slots'
    /// parts come from, and without it they list the car's own only.
    pub fn build(
        db: &PartsDatabase,
        owners: Option<&OwnerTable>,
        car: &str,
        solids: &HashSet<u32>,
    ) -> Self {
        let mut catalogue = Catalogue::default();
        let car_hash = bstring_hash(car);
        for slot in BodySlot::ALL {
            let mut options = Vec::new();
            if slot == BodySlot::Widebody {
                options = widebodies(db, car, solids);
            } else {
                let slot_owners = match owners.filter(|_| slot.is_shared()) {
                    Some(table) => table.owners(car, slot.car_slot()),
                    None => vec![car_hash],
                };
                for owner in slot_owners {
                    if owner == car_hash {
                        for part in owned(db, slot.database_slot(), car) {
                            let pieces = pieces(db, part, car, solids);
                            // A shared slot keeps its stock even when the car
                            // models none (the Miata's spoiler): nothing is
                            // fitted, which is what stock is there.
                            if pieces.is_empty() && !(slot.is_shared() && part.level() == 0) {
                                continue;
                            }
                            options.push(BodyOption {
                                label: db.name(part).to_string(),
                                label_hash: db.attribute(part, car_parts_db::attr::LANGUAGEHASH),
                                hash: part.hash,
                                level: part.level(),
                                pieces,
                                solid: solid_name(db, part, car),
                                folder: None,
                                texture_name: db.attribute(part, car_parts_db::attr::TEXTURE_NAME),
                                split: split_hood(db, part, car),
                                carbon: is_carbon(db, part),
                                unpaintable: is_unpaintable(db, part),
                            });
                        }
                    } else if let Some(folder) = SHARED_FOLDERS
                        .iter()
                        .find(|name| bstring_hash(name) == owner)
                    {
                        options.extend(shared_options(db, slot.database_slot(), car, folder));
                    }
                }
            }
            // Stock first, as the list opens on it.
            if let Some(stock) = options.iter().position(|option| option.level == 0) {
                let option = options.remove(stock);
                options.insert(0, option);
            } else {
                options.clear();
            }
            catalogue.slots[slot.index()] = options;
        }
        catalogue.roof = owned(db, TOP_SLOT, car)
            .filter(|part| part.level() == 0)
            .find_map(|part| {
                let rows = [false, true].map(|secondary| {
                    let mut lods = [0u32; 4];
                    for (lod, hash) in lods.iter_mut().enumerate() {
                        *hash = db.lod_hash(part, car, secondary, lod).unwrap_or(0);
                    }
                    lods
                });
                let held = |lods: &[u32; 4]| lods.iter().any(|hash| solids.contains(hash));
                held(&rows[0]).then_some(rows)
            });
        catalogue
    }

    pub fn options(&self, slot: BodySlot) -> &[BodyOption] {
        &self.slots[slot.index()]
    }

    /// Whether `fitted` wears a wide body: slot 6's part above level 0, the
    /// test `0x61BCD0` makes.
    pub fn wide_body_on(&self, fitted: &Fitted) -> bool {
        self.options(BodySlot::Widebody)
            .get(fitted.choice[BodySlot::Widebody.index()])
            .is_some_and(|option| option.level > 0)
    }

    /// The fitted wide body's kit number, `KITW0k`'s k, which its decal
    /// layouts carry as `WIDE<k>` (`car_decals`); `None` without one.
    pub fn widebody_number(&self, fitted: &Fitted) -> Option<u8> {
        let choice = fitted.choice[BodySlot::Widebody.index()];
        if choice == 0 {
            return None;
        }
        let option = self.options(BodySlot::Widebody).get(choice)?;
        let token = widebody_token(option.solid.as_deref()?)?;
        token[4..].parse().ok()
    }

    /// The rear bumper's solid that `fitted` puts on. The exhaust tips no
    /// longer ask: they sit at every exhaust marker of the drawn parts
    /// (`car_markers::exhaust_seats`, item 147).
    #[cfg(test)]
    pub fn rear_bumper(&self, fitted: &Fitted) -> Option<&str> {
        let options = self.options(BodySlot::RearBumper);
        options
            .get(fitted.choice[BodySlot::RearBumper.index()])
            .or_else(|| options.first())
            .and_then(|option| option.solid.as_deref())
    }
}

/// The widebodies: `NO WIDEBODY` is the stock body with the stock doors, and
/// each kit its own body with the doors carrying its token.
fn widebodies(db: &PartsDatabase, car: &str, solids: &HashSet<u32>) -> Vec<BodyOption> {
    let doors = |token: &str| -> Vec<[u32; 4]> {
        DOOR_SLOTS
            .iter()
            .flat_map(|&slot| owned(db, slot, car))
            .filter(|part| {
                solid_name(db, part, car).is_some_and(|name| name.contains(&format!("_{token}_")))
            })
            .flat_map(|part| pieces(db, part, car, solids))
            .collect()
    };
    let mut out = Vec::new();
    for part in owned(db, car_parts_db::slot::WIDE_BODY, car) {
        if part.level() == 0 {
            // The stock body and doors stand for it.
            let Some(body) = owned(db, car_parts_db::slot::BODY, car).find(|p| p.level() == 0)
            else {
                continue;
            };
            let mut pieces = pieces(db, body, car, solids);
            if pieces.is_empty() {
                continue;
            }
            pieces.extend(doors("KIT00"));
            out.push(BodyOption {
                label: db.name(part).to_string(),
                label_hash: db.attribute(part, car_parts_db::attr::LANGUAGEHASH),
                hash: part.hash,
                level: 0,
                pieces,
                solid: solid_name(db, body, car),
                folder: None,
                texture_name: None,
                split: None,
                carbon: false,
                unpaintable: false,
            });
            continue;
        }
        let mut body = pieces(db, part, car, solids);
        if body.is_empty() {
            continue;
        }
        let name = solid_name(db, part, car);
        if let Some(token) = name.as_deref().and_then(widebody_token) {
            body.extend(doors(token));
        }
        out.push(BodyOption {
            label: db.name(part).to_string(),
            label_hash: db.attribute(part, car_parts_db::attr::LANGUAGEHASH),
            hash: part.hash,
            level: part.level(),
            pieces: body,
            solid: name,
            folder: None,
            texture_name: None,
            split: None,
            carbon: false,
            unpaintable: false,
        });
    }
    out
}

/// The full-name hash of each part `gizmo_nfs` parsed, from the solid headers
/// in file order: the parts come out in the same order under the same clipped
/// names, so the n-th part of a name takes the n-th header of it. 0 where no
/// header matches.
pub fn part_hashes(names: &[&str], headers: &[SolidHeader]) -> Vec<u32> {
    use std::collections::{HashMap, VecDeque};
    let mut by_name: HashMap<&str, VecDeque<u32>> = HashMap::new();
    for header in headers {
        by_name
            .entry(header.name.as_str())
            .or_default()
            .push_back(header.hash);
    }
    names
        .iter()
        .map(|name| {
            by_name
                .get_mut(name)
                .and_then(|queue| queue.pop_front())
                .unwrap_or(0)
        })
        .collect()
}

/// The parts to draw, as indices into the parsed parts: `stock` (the runtime's
/// stock selection) with every body slot rebuilt from the catalogue, at
/// `fitted`'s choice. A slot's stock solids come out, whichever level of
/// detail was kept, and each piece of the fitted option goes in at its level
/// A, the one the original draws a car near the camera with (`0x634800`), or
/// the first the geometry holds. Not the one of most triangles, which B is on
/// seven cars: the Skyline's COBRA hood, the Civic's lamps. A slot whose
/// option resolves nothing keeps what it had. `skip` drops what the stock
/// selection would.
pub fn select(
    stock: &[usize],
    hashes: &[u32],
    skip: &dyn Fn(usize) -> bool,
    catalogue: &Catalogue,
    fitted: &Fitted,
) -> Vec<usize> {
    let mut keep: Vec<usize> = stock.to_vec();
    let wide = catalogue.wide_body_on(fitted);
    for slot in BodySlot::ALL {
        if slot == BodySlot::Widebody && fitted.choice[slot.index()] == 0 {
            continue;
        }
        let options = catalogue.options(slot);
        if wide && slot.hidden_by_wide_body() {
            // Under a wide body the slot is not drawn, whatever it holds: its
            // stock pieces and every option's come off, and the kit's body,
            // which reaches the bumpers' ends, stands in for them
            // (`0x61BCD0`). The fitted part stays fitted.
            let removing: HashSet<u32> = options
                .iter()
                .flat_map(|option| option.pieces.iter().flatten())
                .copied()
                .filter(|hash| *hash != 0)
                .collect();
            keep.retain(|&index| !removing.contains(&hashes[index]));
            continue;
        }
        let (Some(stock_option), Some(chosen)) =
            (options.first(), options.get(fitted.choice[slot.index()]))
        else {
            continue;
        };
        if chosen.folder.is_some() {
            // The pieces are in a shared folder, which the loader reads and
            // seats; here the car's own stock part comes off.
            let removing: HashSet<u32> = stock_option
                .pieces
                .iter()
                .flatten()
                .copied()
                .filter(|hash| *hash != 0)
                .collect();
            keep.retain(|&index| !removing.contains(&hashes[index]));
            continue;
        }
        let mut adding = Vec::new();
        for piece in &chosen.pieces {
            let nearest = piece.iter().filter(|hash| **hash != 0).find_map(|&hash| {
                (0..hashes.len()).find(|&index| hashes[index] == hash && !skip(index))
            });
            adding.extend(nearest);
        }
        if adding.is_empty() {
            continue;
        }
        let removing: HashSet<u32> = stock_option
            .pieces
            .iter()
            .chain(chosen.pieces.iter())
            .flatten()
            .copied()
            .filter(|hash| *hash != 0)
            .collect();
        keep.retain(|&index| !removing.contains(&hashes[index]));
        keep.extend(adding);
    }
    // The car's draw (`0x6162E0`, its loop at `0x617440`) takes each slot's
    // primary model and its secondary only where the primary is missing,
    // for every slot but 29, 30 and 33. The roof panel's are the roof with
    // its sunroof and the full roof, one over the other: the 240SX, Civic,
    // RSX and G35 drew both and fought (run 0057, mark 2: "roof window is
    // flickering"). The full roof goes while the roof is there.
    if let Some([primary, secondary]) = catalogue.roof {
        let held =
            |lods: &[u32; 4], index: usize| hashes[index] != 0 && lods.contains(&hashes[index]);
        if keep.iter().any(|&index| held(&primary, index)) {
            keep.retain(|&index| !held(&secondary, index));
        }
        // And at its nearest level, as every piece: the 106's stock choice
        // was the roof's B, sixteen faces more than its A.
        for lods in [primary, secondary] {
            let level = lods.iter().filter(|hash| **hash != 0).find_map(|&hash| {
                (0..hashes.len()).find(|&index| hashes[index] == hash && !skip(index))
            });
            if let Some(level) = level.filter(|_| keep.iter().any(|&index| held(&lods, index))) {
                keep.retain(|&index| !held(&lods, index));
                keep.push(level);
            }
        }
    }
    keep.sort_unstable();
    keep.dedup();
    keep
}

/// The Body shop's header text (`0x545510`, `HEADER_TEXT` `0x42ADB44C`):
/// "Carbon Fiber" (`0x24911E04`) while the Carbon Fiber row's items are
/// listed (`0x53A3D0` sets `+0x1D5`), else "Body Parts Storage"
/// (`0x25F0C994`) in the career's garage (`0x83898C` 1), "Body Shop"
/// (`0x796DC449`) anywhere else.
pub fn header(carbon: bool, garage: bool) -> u32 {
    if carbon {
        0x2491_1E04
    } else if garage {
        0x25F0_C994
    } else {
        0x796D_C449
    }
}

/// The Body shop's categories in the original's order (`0x545B50`): the body
/// slots, with Rims after the exhaust tips (`0x53A620`, `VISUAL_PART_RIMS`)
/// and Carbon Fiber after them (`0x545880`, item 212), the wide bodies last.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Slot(BodySlot),
    Rims,
    Carbon,
}

impl Category {
    pub const COUNT: usize = SLOT_COUNT + 2;
    const RIMS_AT: usize = BodySlot::ExhaustTip as usize + 1;
    const CARBON_AT: usize = Self::RIMS_AT + 1;

    /// The category at a row.
    pub fn at(index: usize) -> Category {
        match index {
            i if i < Self::RIMS_AT => Category::Slot(BodySlot::ALL[i]),
            i if i == Self::RIMS_AT => Category::Rims,
            i if i == Self::CARBON_AT => Category::Carbon,
            i => Category::Slot(BodySlot::ALL[(i - 2).min(SLOT_COUNT - 1)]),
        }
    }

    /// Its row.
    pub fn index(self) -> usize {
        match self {
            Category::Slot(slot) if slot.index() < Self::RIMS_AT => slot.index(),
            Category::Slot(slot) => slot.index() + 2,
            Category::Rims => Self::RIMS_AT,
            Category::Carbon => Self::CARBON_AT,
        }
    }

    /// Its icon (`FrontB.lzc`).
    pub fn icon(self) -> &'static str {
        match self {
            Category::Slot(slot) => slot.icon(),
            Category::Rims => "VISUAL_PART_RIMS",
            Category::Carbon => "VISUAL_PART_CARBON_FIBRE",
        }
    }

    /// Its label's language hash (`0x545B50`): a slot's, Rims' through
    /// `0x53A620` and Carbon Fiber's through `0x545880`, each kept at the
    /// icon option's `+0x2C`.
    pub fn label(self) -> u32 {
        match self {
            Category::Slot(slot) => slot.label(),
            Category::Rims => 0x0294_D2A3,
            Category::Carbon => 0x2491_1E04,
        }
    }

    /// Its label's text in `strings`: nothing where a file lacks it (the
    /// icon option leaves the package's own, for which the port's row
    /// takes nothing).
    pub fn text(self, strings: &crate::language::Strings) -> String {
        strings.get(self.label()).unwrap_or_default().to_string()
    }

    /// Its name in the run log.
    pub fn log(self) -> &'static str {
        match self {
            Category::Slot(slot) => slot.log(),
            Category::Rims => "rims",
            Category::Carbon => "carbon",
        }
    }

    /// The car slot the shop's camera aims at (`0x4C2100`): Carbon Fiber's
    /// item `0x5E`, slot 94.
    pub fn car_slot(self) -> u32 {
        match self {
            Category::Slot(slot) => slot.car_slot(),
            Category::Rims => 29,
            Category::Carbon => 94,
        }
    }
}

#[cfg(test)]
mod category_tests {
    use super::*;

    /// `0x545510`'s three headers, as English.bin reads them.
    #[test]
    fn the_header_names_the_mode() {
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        assert_eq!(strings.get(header(false, false)), Some("Body Shop"));
        assert_eq!(strings.get(header(false, true)), Some("Body Parts Storage"));
        assert_eq!(strings.get(header(true, false)), Some("Carbon Fiber"));
        assert_eq!(strings.get(header(true, true)), Some("Carbon Fiber"));
    }

    /// `0x545B50`'s order: the ten slots to the exhaust tips, Rims, then the
    /// wide bodies; every row and back.
    #[test]
    fn rims_sit_after_the_exhaust_tips() {
        assert_eq!(Category::COUNT, 13);
        assert_eq!(Category::at(9), Category::Slot(BodySlot::ExhaustTip));
        assert_eq!(Category::at(10), Category::Rims);
        assert_eq!(Category::at(11), Category::Carbon);
        assert_eq!(Category::at(12), Category::Slot(BodySlot::Widebody));
        for index in 0..Category::COUNT {
            assert_eq!(Category::at(index).index(), index);
        }
        assert_eq!(Category::Slot(BodySlot::Widebody).index(), 12);
    }

    /// `0x566B98`'s car slots 1, 2 and 11, and the wide body's own 6.
    #[test]
    fn a_wide_body_refuses_the_bumpers_and_the_skirts() {
        let refused = BodySlot::ALL
            .into_iter()
            .filter(|slot| slot.needs_widebody_off())
            .collect::<Vec<_>>();
        assert_eq!(
            refused,
            vec![BodySlot::FrontBumper, BodySlot::RearBumper, BodySlot::Skirt]
        );
        assert_eq!(BodySlot::Widebody.car_slot(), 6);
    }

    /// Item 146, a design ruling: the kit off puts the bumpers and the
    /// skirts back to stock and hands back what they held; a kit on, a kit
    /// changed for another or any other slot changes nothing else.
    #[test]
    fn taking_the_wide_body_off_puts_the_bumpers_back_to_stock() {
        let option = |label: &str, hash: u32, level: u8| BodyOption {
            label: label.to_string(),
            label_hash: None,
            hash,
            level,
            pieces: Vec::new(),
            solid: None,
            folder: None,
            texture_name: None,
            split: None,
            carbon: false,
            unpaintable: false,
        };
        let mut catalogue = Catalogue::default();
        for slot in BodySlot::ALL {
            catalogue.slots[slot.index()] = vec![
                option("STOCK", 0x100 + slot.index() as u32, 0),
                option("SWEEPER", 0x200 + slot.index() as u32, 1),
                option("VAPOR", 0x300 + slot.index() as u32, 2),
            ];
        }
        let mut fitted = Fitted::default();
        for slot in [BodySlot::FrontBumper, BodySlot::RearBumper, BodySlot::Skirt] {
            fitted.choice[slot.index()] = 1;
        }
        fitted.choice[BodySlot::Hood.index()] = 2;
        let wide = BodySlot::Widebody;

        let (kit_on, off) = fitted.fit(&catalogue, wide, 2);
        assert!(off.is_empty());
        assert_eq!(kit_on.choice[BodySlot::FrontBumper.index()], 1);
        let (kit_changed, off) = kit_on.fit(&catalogue, wide, 1);
        assert!(off.is_empty());
        assert_eq!(kit_changed.choice[BodySlot::Skirt.index()], 1);

        let (kit_off, off) = kit_changed.fit(&catalogue, wide, 0);
        for slot in [BodySlot::FrontBumper, BodySlot::RearBumper, BodySlot::Skirt] {
            assert_eq!(kit_off.choice[slot.index()], 0, "{slot:?}");
        }
        assert_eq!(kit_off.choice[BodySlot::Hood.index()], 2);
        assert_eq!(kit_off.choice[wide.index()], 0);
        let bumpers = [BodySlot::FrontBumper, BodySlot::RearBumper, BodySlot::Skirt];
        let held: Vec<u32> = bumpers
            .iter()
            .map(|slot| 0x200 + slot.index() as u32)
            .collect();
        assert_eq!(off, held);

        let (hood, off) = kit_changed.fit(&catalogue, BodySlot::Hood, 0);
        assert!(off.is_empty());
        assert_eq!(hood.choice[BodySlot::RearBumper.index()], 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GLOBALB: &str = "../nfsu2/GLOBAL/GLOBALB.BUN";

    struct Car {
        parts: Vec<gizmo_nfs::types::NfsMeshPart>,
        hashes: Vec<u32>,
        catalogue: Catalogue,
    }

    fn car(name: &str) -> Option<Car> {
        let globalb = std::fs::read(GLOBALB).ok()?;
        let geometry = std::fs::read(format!("../nfsu2/CARS/{name}/GEOMETRY.BIN")).ok()?;
        let db = PartsDatabase::parse(&globalb).expect("database");
        let headers = crate::car_markers::solid_headers(&geometry);
        let parts = gizmo_nfs::parse_geometry(&geometry).expect("geometry");
        let names: Vec<&str> = parts.iter().map(|part| part.name.as_str()).collect();
        let hashes = part_hashes(&names, &headers);
        let solids: HashSet<u32> = headers.iter().map(|header| header.hash).collect();
        let catalogue = Catalogue::build(&db, OwnerTable::parse(&globalb).as_ref(), name, &solids);
        Some(Car {
            parts,
            hashes,
            catalogue,
        })
    }

    /// Item 212: the carbon fibre parts are options, flagged. The Miata's
    /// hoods are stock, 28 plain and 28 carbon twins, 23 of these the Body
    /// shop's (five split hoods the Car Specialties'), each on its plain
    /// twin's solid; the shared carbon spoilers, roof scoops and mirrors 40,
    /// 51 and 20; the Escalade's from the SUVs' folders.
    #[test]
    fn the_carbon_fibre_parts_are_options() {
        let Some(miata) = car("MIATA") else {
            return;
        };
        let hoods = miata.catalogue.options(BodySlot::Hood);
        assert_eq!(hoods.len(), 57);
        let carbon: Vec<&BodyOption> = hoods.iter().filter(|option| option.carbon).collect();
        assert_eq!(carbon.len(), 28);
        assert_eq!(
            carbon
                .iter()
                .filter(|option| option.split.is_none())
                .count(),
            23
        );
        for option in &carbon {
            assert!(
                hoods
                    .iter()
                    .any(|plain| !plain.carbon && plain.pieces[0][0] == option.pieces[0][0]),
                "{}",
                option.label
            );
        }
        let count = |slot: BodySlot| {
            miata
                .catalogue
                .options(slot)
                .iter()
                .filter(|option| option.carbon)
                .count()
        };
        assert_eq!(count(BodySlot::Spoiler), 40);
        assert_eq!(count(BodySlot::RoofScoop), 51);
        assert_eq!(count(BodySlot::SideMirrors), 20);
        assert_eq!(count(BodySlot::FrontBumper), 0);
        let Some(escalade) = car("ESCALADE") else {
            return;
        };
        let folder = |slot: BodySlot| {
            escalade
                .catalogue
                .options(slot)
                .iter()
                .find(|option| option.carbon)
                .and_then(|option| option.folder.clone())
        };
        assert_eq!(folder(BodySlot::Spoiler).as_deref(), Some("SPOILER_SUV"));
        assert_eq!(
            folder(BodySlot::SideMirrors).as_deref(),
            Some("MIRRORS_SUV")
        );
        // `UNPAINTABLE` (item 212, `0x50F310`): AIRFORCE, BARRACUDA and
        // DRAGON in each of the three spoiler folders, nine parts, and no
        // other part; so every car's three refuse paint.
        let spoilers = |car: &Car| -> Vec<String> {
            car.catalogue
                .options(BodySlot::Spoiler)
                .iter()
                .filter(|option| option.unpaintable)
                .map(|option| {
                    format!(
                        "{} {}",
                        option.folder.as_deref().unwrap_or("?"),
                        option.label
                    )
                })
                .collect()
        };
        assert_eq!(
            spoilers(&miata),
            ["SPOILER AIRFORCE", "SPOILER BARRACUDA", "SPOILER DRAGON"]
        );
        assert_eq!(
            spoilers(&escalade),
            [
                "SPOILER_SUV AIRFORCE",
                "SPOILER_SUV BARRACUDA",
                "SPOILER_SUV DRAGON"
            ]
        );
        for slot in BodySlot::ALL
            .into_iter()
            .filter(|&slot| slot != BodySlot::Spoiler)
        {
            assert!(
                miata
                    .catalogue
                    .options(slot)
                    .iter()
                    .all(|option| !option.unpaintable),
                "{slot:?}"
            );
        }
    }

    fn selection(car: &Car, fitted: &Fitted) -> Vec<String> {
        let stock: Vec<usize> = gizmo_nfs::select_stock_car(&car.parts)
            .iter()
            .map(|part| {
                car.parts
                    .iter()
                    .position(|p| std::ptr::eq(p, *part))
                    .expect("from the list")
            })
            .collect();
        let skip =
            |index: usize| gizmo_nfs::group_of(&car.parts[index].name) == gizmo_nfs::Grp::Skip;
        select(&stock, &car.hashes, &skip, &car.catalogue, fitted)
            .into_iter()
            .map(|index| car.parts[index].name.clone())
            .collect()
    }

    fn fit(car: &Car, slot: BodySlot, label: &str) -> Fitted {
        let mut fitted = Fitted::default();
        fitted.choice[slot.index()] = car
            .catalogue
            .options(slot)
            .iter()
            .position(|option| option.label == label)
            .unwrap_or_else(|| panic!("{label} is offered"));
        fitted
    }

    /// Every gizmo part finds its header, and the two agree on the count.
    #[test]
    fn every_part_finds_its_header() {
        let Some(car) = car("240SX") else {
            return;
        };
        assert!(car.hashes.iter().all(|hash| *hash != 0));
        let Some(car) = car_lancer() else {
            return;
        };
        assert!(car.hashes.iter().all(|hash| *hash != 0));
    }

    fn car_lancer() -> Option<Car> {
        car("LANCEREVO8")
    }

    /// The 240SX's rows as `partsdb.py` lists them: 25 kits and stock in each
    /// bumper and skirt row, 28 hoods and their 28 carbon fibre twins, 14
    /// lamp styles each, four widebodies;
    /// the five kits with no solid are not offered.
    #[test]
    fn the_240sx_offers_what_the_original_does() {
        let Some(car) = car("240SX") else {
            return;
        };
        let count = |slot| car.catalogue.options(slot).len();
        assert_eq!(count(BodySlot::FrontBumper), 26);
        assert_eq!(count(BodySlot::RearBumper), 26);
        assert_eq!(count(BodySlot::Skirt), 26);
        assert_eq!(count(BodySlot::Hood), 57);
        assert_eq!(count(BodySlot::Headlights), 15);
        assert_eq!(count(BodySlot::Taillights), 15);
        assert_eq!(count(BodySlot::Widebody), 5);
        for slot in BodySlot::ALL {
            let stock = &car.catalogue.options(slot)[0];
            assert_eq!(stock.level, 0, "{slot:?}");
        }
        assert_eq!(
            car.catalogue.options(BodySlot::FrontBumper)[0].label,
            "STOCK"
        );
        let fronts: Vec<&str> = car
            .catalogue
            .options(BodySlot::FrontBumper)
            .iter()
            .map(|option| option.label.as_str())
            .collect();
        assert!(fronts.contains(&"WOLFPACK") && !fronts.contains(&"STAG"));
        // A lamp is two pieces, left and right; the stock taillight one.
        assert_eq!(
            car.catalogue.options(BodySlot::Headlights)[1].pieces.len(),
            2
        );
        assert_eq!(
            car.catalogue.options(BodySlot::Widebody)[0].label,
            "NO WIDEBODY"
        );
        // A widebody: its body and its six door pieces.
        assert_eq!(car.catalogue.options(BodySlot::Widebody)[1].pieces.len(), 7);
    }

    /// Stock, the selection is the runtime's stock car on the 240SX, whose
    /// names are not clipped in these slots, less the full roof under its
    /// sunroof roof, which the original's draw leaves out (`0x617440`).
    #[test]
    fn stock_is_the_stock_car() {
        let Some(car) = car("240SX") else {
            return;
        };
        let names = selection(&car, &Fitted::default());
        let stock: Vec<String> = gizmo_nfs::select_stock_car(&car.parts)
            .iter()
            .map(|part| part.name.clone())
            .filter(|name| name != "240SX_KIT00_FULLROOF_A")
            .collect();
        assert_eq!(names, stock);
    }

    /// A kit's front bumper replaces the stock one and nothing else moves.
    #[test]
    fn a_front_bumper_swaps_alone() {
        let Some(car) = car("240SX") else {
            return;
        };
        let fitted = fit(&car, BodySlot::FrontBumper, "WOLFPACK");
        let names = selection(&car, &fitted);
        assert!(names
            .iter()
            .any(|name| name == "240SX_KIT03_FRONT_BUMPER_A"));
        assert!(!names.iter().any(|name| name.contains("KIT00_FRONT_BUMPER")));
        assert!(names.iter().any(|name| name.contains("KIT00_REAR_BUMPER")));
        assert!(names.iter().any(|name| name.contains("KIT00_SKIRT")));
        assert_eq!(fitted.summary(&car.catalogue), "front WOLFPACK");
        assert_eq!(
            car.catalogue.rear_bumper(&fitted),
            Some("240SX_KIT00_REAR_BUMPER_A")
        );
    }

    /// Head- and taillights change apart, each lamp both sides.
    #[test]
    fn the_lamps_change_apart() {
        let Some(car) = car("240SX") else {
            return;
        };
        let fitted = fit(&car, BodySlot::Headlights, "EYELIDS");
        let names = selection(&car, &fitted);
        // `240SX_STYLE01_HEADLIGHT_LEFT_A` is kept as `..._HEADLIGHT_LEF`.
        let lamps = names
            .iter()
            .filter(|name| name.starts_with("240SX_STYLE01_HEADLIGHT_"))
            .count();
        assert_eq!(lamps, 2, "{names:?}");
        assert!(!names.iter().any(|name| name.contains("KIT00_HEADLIGHT")));
        assert!(names.iter().any(|name| name.contains("KIT00_BRAKELIGHT")));
    }

    /// A widebody takes the stock body and doors off and puts its own on.
    #[test]
    fn a_widebody_brings_its_doors() {
        let Some(car) = car("240SX") else {
            return;
        };
        let fitted = fit(&car, BodySlot::Widebody, "VAPOR");
        let names = selection(&car, &fitted);
        assert!(names
            .iter()
            .any(|name| name.starts_with("240SX_KITW01_BODY")));
        assert!(names
            .iter()
            .any(|name| name.starts_with("240SX_KITW01_DOOR_LEFT")));
        assert!(!names
            .iter()
            .any(|name| name.starts_with("240SX_KIT00_BODY")));
        assert!(!names
            .iter()
            .any(|name| name.starts_with("240SX_KIT00_DOOR_LEFT")));
    }

    /// Item 146 (run 0103 marks 18 and 19, the Mustang GT's VAPOR over
    /// SWEEPER bumpers and skirts): a wide body draws no bumper and no skirt,
    /// stock or fitted, its body reaching their ends (`0x61BCD0`); the parts
    /// stay fitted, and with the kit off they are drawn again, as the
    /// original's record keeps them.
    #[test]
    fn a_wide_body_hides_the_bumpers_and_the_skirts() {
        let Some(car) = car("MUSTANGGT") else {
            return;
        };
        let kit = |label: &str, slot: BodySlot| {
            car.catalogue
                .options(slot)
                .iter()
                .position(|option| option.label == label)
                .unwrap_or_else(|| panic!("{label} is offered"))
        };
        let mut fitted = Fitted::default();
        for slot in [BodySlot::FrontBumper, BodySlot::RearBumper, BodySlot::Skirt] {
            fitted.choice[slot.index()] = kit("SWEEPER", slot);
        }
        let bumpers = |names: &[String]| {
            names
                .iter()
                .filter(|name| {
                    // Clipped to 27 characters: `MUSTANGGT_KIT29_FRONT_BUMPE`.
                    name.contains("_FRONT_BUMP")
                        || name.contains("_REAR_BUMP")
                        || name.contains("_SKIRT")
                })
                .count()
        };
        let without = selection(&car, &fitted);
        assert!(bumpers(&without) >= 3, "{without:?}");
        assert!(!car.catalogue.wide_body_on(&fitted));
        fitted.choice[BodySlot::Widebody.index()] = kit("VAPOR", BodySlot::Widebody);
        assert!(car.catalogue.wide_body_on(&fitted));
        let with = selection(&car, &fitted);
        assert_eq!(bumpers(&with), 0, "{with:?}");
        assert!(with
            .iter()
            .any(|name| name.starts_with("MUSTANGGT_KITW") && name.contains("_BODY")));
        // The kit off: the SWEEPER parts come back, still fitted.
        fitted.choice[BodySlot::Widebody.index()] = 0;
        assert_eq!(selection(&car, &fitted), without);
    }

    /// The Lancer's stock headlamps, left and right, both drawn: the clipped
    /// names had kept one of the six.
    #[test]
    fn the_lancer_keeps_both_headlamps() {
        let Some(car) = car_lancer() else {
            return;
        };
        let names = selection(&car, &Fitted::default());
        let lamps = names
            .iter()
            .filter(|name| name.starts_with("LANCEREVO8_KIT00_HEADLIGHT"))
            .count();
        assert_eq!(lamps, 2, "{names:?}");
    }

    /// What rebuilding the stock slots from the database changes on each
    /// player car against the runtime's stock selection, for review.
    #[test]
    #[ignore]
    fn stock_rebuild_report() {
        let cars = [
            "PEUGOT",
            "FOCUS",
            "COROLLA",
            "240SX",
            "MIATA",
            "CIVIC",
            "HUMMER",
            "NAVIGATOR",
            "ESCALADE",
            "TIBURON",
            "SENTRA",
            "CELICA",
            "IS300",
            "SUPRA",
            "GOLF",
            "A3",
            "RSX",
            "ECLIPSE",
            "TT",
            "RX8",
            "350Z",
            "G35",
            "3000GT",
            "GTO",
            "MUSTANGGT",
            "SKYLINE",
            "LANCEREVO8",
            "RX7",
            "IMPREZAWRX",
        ];
        for name in cars {
            let Some(car) = car(name) else {
                continue;
            };
            let rebuilt = selection(&car, &Fitted::default());
            let stock: Vec<String> = gizmo_nfs::select_stock_car(&car.parts)
                .iter()
                .map(|part| part.name.clone())
                .collect();
            let added: Vec<&String> = rebuilt.iter().filter(|n| !stock.contains(n)).collect();
            let gone: Vec<&String> = stock.iter().filter(|n| !rebuilt.contains(n)).collect();
            let counts: Vec<usize> = BodySlot::ALL
                .iter()
                .map(|slot| car.catalogue.options(*slot).len())
                .collect();
            println!(
                "{name}: {} -> {} parts, options {counts:?}, added {added:?}, gone {gone:?}",
                stock.len(),
                rebuilt.len()
            );
        }
    }
}

#[cfg(test)]
mod shared_report {
    use crate::car_parts_db::{self, bstring_hash, PartsDatabase};

    /// The shared slots' parts for the 240SX, by owner: `cargo test --bin
    /// pcdrive shared_report -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn shared_report() {
        let globalb = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN").unwrap();
        let db = PartsDatabase::parse(&globalb).unwrap();
        for (slot, owners) in [
            (car_parts_db::slot::SPOILER, ["240SX", "SPOILER"]),
            (car_parts_db::slot::ROOF_SCOOP, ["240SX", "ROOF"]),
            (car_parts_db::slot::WING_MIRROR, ["240SX", "MIRRORS_POST"]),
            (car_parts_db::slot::EXHAUST, ["240SX", "EXHAUST"]),
        ] {
            println!("== slot {slot}");
            for owner in owners {
                let hash = bstring_hash(owner);
                for part in db
                    .in_slot(slot)
                    .filter(|p| db.owner_hash(p) == Some(hash))
                    .take(6)
                {
                    println!(
                        "  {owner:12} {:24} kind {} level {} a {:?} b {:?} hash_a {:08X?} hash_b {:08X?} cf {:?}",
                        db.name(part),
                        part.kind,
                        part.level(),
                        db.lod_name(part, owner, false, 0),
                        db.lod_name(part, owner, true, 0),
                        db.lod_hash(part, owner, false, 0),
                        db.lod_hash(part, owner, true, 0),
                        db.attribute(part, car_parts_db::attr::CARBONFIBRE),
                    );
                }
                println!(
                    "  {owner}: {} parts",
                    db.in_slot(slot)
                        .filter(|p| db.owner_hash(p) == Some(hash))
                        .count()
                );
            }
        }
    }
}

#[cfg(test)]
mod mirror_report {
    /// The shared mirrors' and spoilers' extents at their own origin.
    #[test]
    #[ignore]
    fn mirror_report() {
        for folder in ["MIRRORS_POST", "MIRRORS_BODY", "SPOILER", "ROOF", "EXHAUST"] {
            let bytes = std::fs::read(format!("../nfsu2/CARS/{folder}/GEOMETRY.BIN")).unwrap();
            let parts = gizmo_nfs::parse_geometry(&bytes).unwrap();
            println!("== {folder}: {} solids", parts.len());
            for part in parts
                .iter()
                .filter(|p| p.name.contains("STYLE01") || p.name.contains("STYLE04"))
                .take(8)
            {
                println!(
                    "  {:36} min ({:+.3} {:+.3} {:+.3}) max ({:+.3} {:+.3} {:+.3}) tris {} mats {:?}",
                    part.name,
                    part.bbox_min[0], part.bbox_min[1], part.bbox_min[2],
                    part.bbox_max[0], part.bbox_max[1], part.bbox_max[2],
                    part.indices.len() / 3,
                    part.material_refs.iter().take(4).map(|h| format!("{:08X}", h.0)).collect::<Vec<_>>(),
                );
            }
        }
    }
}
