//! The career's garage and the car lot's purchases (N45's lot, read further
//! for item 70): five slots, opened one at a time, each holding its own car,
//! bought stock and traded in whole.
//!
//! - **The slots** (`0x516480`): five records, `CAREER_SLOT_0` to `_4`,
//!   each locked (`+0x7F4` 1) and empty (`+0x7F5` 0). The career's reset
//!   (`0x532830`) opens the first; each stage's first sponsor signed
//!   (`0x532CF0`, and the debug paths `0x541680`, `0x5417F0`) opens the next
//!   (`0x5284D0`: the first locked byte cleared). So a career holds one car,
//!   then one more for each stage it has signed a sponsor at, five at most.
//! - **The lot's mode** (`0x495F70`, `0x495F00`): the open slots and the
//!   empty ones among them; an empty one makes Accept a purchase (mode 2),
//!   a full garage of one slot a trade-in of the car in use (3), of more a
//!   choice between trading it in and browsing the others (4, then 5).
//! - **Accept** (`0x4ED9E0`): mode 2 asks "Do you want this stock %s?"
//!   (`0xDA8F3E96`) and Yes puts the stock car in the first empty slot and
//!   makes it the car in use (`0x495FD0`, `0x541540`, `0x5348E0`); mode 3
//!   asks "Do you want to trade-in your %s for this stock %s?"
//!   (`0x85215BC6`) of the car in use; mode 4 the same with "Or do you want
//!   to choose one of your other cars?" (`0x3192F5D1`), its Yes "Trade this
//!   car?" (`0xFB75E78F`, `0x526ADEFC`) and its other answer "Browse My
//!   Other Cars" (`0x2699CF8E`, `0x75D1E35E`), which lists the garage
//!   (mode 5, `0x4DF9C0(4)`); a car chosen there asks `0x85215BC6` of it.
//! - **A trade-in** (`0x496050`, `0x534950`): the slot's car is cleared
//!   (`0x503E70`) and the stock car built in its place (`0x516B90`), owned;
//!   the car in use stays the slot it was (`+0x8740`), so trading in another
//!   slot's car keeps the one driven. Nothing is paid either way, and
//!   nothing is sold: no code clears an owned slot.

use crate::savegame::{CarSave, GARAGE_SLOTS};

/// "Do you want this stock %s?"
pub const BUY_BODY: u32 = 0xDA8F_3E96;
/// "Do you want to trade-in your %s ^for this stock %s?"
pub const TRADE_BODY: u32 = 0x8521_5BC6;
/// The same, "^Or do you want to choose one of your other cars?"
pub const TRADE_OR_BROWSE_BODY: u32 = 0x3192_F5D1;
/// "Trade this car?" and "Browse My Other Cars", mode 4's two answers.
pub const TRADE_THIS: u32 = 0xFB75_E78F;
pub const BROWSE_OTHERS: u32 = 0x2699_CF8E;

/// The slots open: the first, and one for each stage with a sponsor signed
/// (`0x532830`, `0x532CF0`), five at most. `sponsors` is the save's signed
/// sponsor by stage, 0 for none.
pub fn open_slots(sponsors: &[u32]) -> usize {
    (1 + sponsors.iter().filter(|&&hash| hash != 0).count()).min(GARAGE_SLOTS)
}

/// The five slots as the lot reads them (`+0x7F4` locked, `+0x7F5` owned):
/// `owned` cars in the first slots, `open` slots unlocked.
pub fn slots(owned: usize, open: usize) -> [crate::career_dday::Slot; GARAGE_SLOTS] {
    std::array::from_fn(|at| crate::career_dday::Slot {
        excluded: at >= open.max(owned),
        owned: at < owned,
    })
}

/// What Accept on a stock car asks (`0x4ED9E0` by `0x495F00(1)`'s mode).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Question {
    /// Mode 2: a slot is empty.
    Buy,
    /// Mode 3: one slot, full: the car in use is traded in.
    TradeInUse,
    /// Mode 4: more slots, all full: trade the car in use, or browse.
    TradeOrBrowse,
}

impl Question {
    /// The question's text's language hash.
    pub fn body(self) -> u32 {
        match self {
            Question::Buy => BUY_BODY,
            Question::TradeInUse => TRADE_BODY,
            Question::TradeOrBrowse => TRADE_OR_BROWSE_BODY,
        }
    }
}

/// `0x495F70` and `0x495F00` from mode 1: what the lot asks, for a garage
/// of `owned` cars with `open` slots.
pub fn question(owned: usize, open: usize) -> Question {
    let (total, empty) = crate::career_dday::lot_counts(&slots(owned, open));
    match crate::career_dday::lot_mode(1, total, empty) {
        2 => Question::Buy,
        3 => Question::TradeInUse,
        _ => Question::TradeOrBrowse,
    }
}

/// What a purchase did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bought {
    /// The slot that took the stock car.
    pub slot: usize,
    /// It is now the car in use, and the world switches to it.
    pub in_use: bool,
    /// A car was traded in for it.
    pub traded: bool,
}

/// Mode 2's Yes (`0x495FD0`, `0x541540`, `0x5348E0`): `model` stock into
/// the first empty open slot, which becomes the car in use. `None` when no
/// slot is empty.
pub fn buy(
    garage: &mut Vec<CarSave>,
    in_use: &mut Option<usize>,
    open: usize,
    model: &str,
) -> Option<Bought> {
    let slot = garage.len();
    if slot >= open.min(GARAGE_SLOTS) {
        return None;
    }
    garage.push(CarSave::stock(model));
    *in_use = Some(slot);
    Some(Bought {
        slot,
        in_use: true,
        traded: false,
    })
}

/// A trade-in's Yes (`0x496050`, `0x534950`): slot `slot`'s car replaced
/// by a stock `model`, nothing of it kept. The car in use stays the slot it
/// was, so it changes only when that is the slot traded. `None` for a slot
/// with no car.
pub fn trade(
    garage: &mut [CarSave],
    in_use: Option<usize>,
    slot: usize,
    model: &str,
) -> Option<Bought> {
    let kept = garage.get_mut(slot)?;
    *kept = CarSave::stock(model);
    Some(Bought {
        slot,
        in_use: in_use.unwrap_or(0) == slot,
        traded: true,
    })
}

/// An SUV anywhere in the garage (`0x527890`): each owned slot (`+0x7F5`)
/// walked by `0x5162D0(4)`, its car's record's `+0x88A` set. The car in
/// use is not asked first; any owned slot's SUV answers. `is_suv` reads a
/// model's record.
pub fn suv_owned(garage: &[CarSave], mut is_suv: impl FnMut(&str) -> bool) -> bool {
    garage.iter().any(|car| is_suv(&car.model))
}

/// The career has a car of its own (`0x86347D`, the career's `+0x873D`):
/// set with the car in use's slot (`+0x8740`) by Car Select's "use this
/// car" (`0x500BD0`) and the car lot's purchase into an empty slot
/// (`0x541540`), cleared with the garage by a new career (`0x532830`), and
/// saved beside the slot (`0x514530`, `0x529230`). So it is the garage not
/// being empty, D-Day's first car on: before it the 350Z is lent. It says
/// nothing of an SUV, which is the car's `+0x88A` (`0x5037F0`). Outside
/// Career, the Developer's stages, there is always one (ours).
pub fn has_own_car(career_mode: bool, garage: &[CarSave]) -> bool {
    !career_mode || !garage.is_empty()
}

/// A brand owned across the garage (`0x529E80`): a brand no performance
/// part names (`0x502310` false, `named`) always is; otherwise any owned
/// slot's brand list (`+0x6E0`, `0x44` hashes, ended by the first 0) holds
/// it. The career's Graphics shop asks it through [`BrandGate`].
#[allow(dead_code)]
pub fn brand_owned(garage: &[CarSave], brand: u32, named: bool) -> bool {
    !named || garage.iter().any(|car| list_holds(&car.brands, brand))
}

/// One slot's list at `+0x6E0` (`0x529E80`): a match first, then the first
/// 0 ends it, [`crate::car_upgrades::CAR_BRANDS`] at most.
fn list_holds(list: &[u32], brand: u32) -> bool {
    list.iter()
        .take(crate::car_upgrades::CAR_BRANDS)
        .take_while(|&&each| each == brand || each != 0)
        .any(|&each| each == brand)
}

/// The Graphics shop's brand gate on its decals (`0x53B500`, `0x529F00`):
/// in the career (`0x850078` 1) with nothing unlocked by force (`0x838464`
/// clear), a decal whose `BRAND_NAME` a performance part names
/// (`0x502310`) is offered only once a car in the garage was fitted with
/// that brand's part (`0x529E80`). The decals' list (`0x560250`) leaves a
/// refused decal out; the shop's Decals row is locked when no decal of the
/// first position (car slot `0x61`) is let through (`0x548200`, `+0x22`).
/// The mask each caller passes (1, 2, 6, or `0x534110`'s by the network
/// mode `0x850088`) is not read by `0x529E80`, so every caller asks the same.
/// The Developer mode has no gate (a design ruling: `0x838464` set).
pub struct BrandGate<'a> {
    shop: &'a crate::car_upgrades::Shop,
    lists: Vec<&'a [u32]>,
}

impl<'a> BrandGate<'a> {
    /// The garage's lists (`0x5162D0(4)`, each owned slot), the car in use's
    /// slot `in_use` read from `live`, its list as the shop has it now. With
    /// no slot in use, `live` is read as one more slot (ours).
    pub fn new(
        shop: &'a crate::car_upgrades::Shop,
        garage: &'a [CarSave],
        in_use: Option<usize>,
        live: &'a [u32],
    ) -> Self {
        let mut lists: Vec<&[u32]> = garage
            .iter()
            .enumerate()
            .map(|(slot, car)| {
                if Some(slot) == in_use {
                    live
                } else {
                    car.brands.as_slice()
                }
            })
            .collect();
        if in_use.map_or(true, |slot| slot >= garage.len()) {
            lists.push(live);
        }
        Self { shop, lists }
    }

    /// Whether a decal of `brand` is offered (`0x53B500` in the career).
    pub fn open(&self, brand: u32) -> bool {
        !self.shop.names_brand(brand) || self.lists.iter().any(|list| list_holds(list, brand))
    }

    /// Whether any of `brands` is offered (`0x529F00`): the Decals row is
    /// locked when none is.
    pub fn any_open(&self, brands: impl IntoIterator<Item = u32>) -> bool {
        brands.into_iter().any(|brand| self.open(brand))
    }
}

/// "Rachel needs her car back. You have to select a new car before you
/// leave."
pub const EXIT_NO_CAR: u32 = 0x272E_BEBA;
/// "Are you sure you wish to exit back to Explore Mode?"
pub const EXIT_TO_WORLD: u32 = 0xD76E_0B5A;

/// What leaving the career's lot asks (`0x4ED9E0` on `PAD_BACK`,
/// `0x911AB364`, with no dialog up, `+0x1BF`): `CAREER_SLOT_0`'s owned
/// byte (`0x503680`, `+0x7F5`) decides, whatever the lot's mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Slot 0 holds no car: a notice (`0x558570`, `0x272EBEBA`), its OK
    /// (`0x34DC1BEC`) back to the lot.
    NoCar,
    /// Asked (`0x558790`, `0xD76E0B5A`): Yes (`0x51123592`) leaves the lot
    /// for the world (`0x5404A0`, `0x50D150`), No (`0x1FAB5998`) stays.
    ToWorld,
}

impl Exit {
    /// The question's text's language hash.
    pub fn body(self) -> u32 {
        match self {
            Exit::NoCar => EXIT_NO_CAR,
            Exit::ToWorld => EXIT_TO_WORLD,
        }
    }
}

/// `0x4ED9E0`'s exit: by garage slot 0, which the garage's first car is.
pub fn exit(garage: &[CarSave]) -> Exit {
    if garage.is_empty() {
        Exit::NoCar
    } else {
        Exit::ToWorld
    }
}

/// The lot's save point (`0x4ED9E0`): whether a purchase or a trade-in
/// is followed by one.
///
/// - **The open** (`0x35F8620B` -> `0x52A460(0)`): the career's state is
///   kept as the save would write it (`0x52A280`, at the profile's
///   `+0x16778`), only while Gameplay > Save is not Off (`+0xA108`,
///   `0x844AD8`, set for Autosave and Prompt) and none is kept already.
/// - **Yes** (mode 6 by `0x4ED8A0`, or mode 4's "Trade this car?",
///   `0x526ADEFC`): `0x52A4C0` compares the state with it and lets it go:
///   changed, the save point (`0x4A3100` with `0x141`), which Autosave
///   saves and Prompt asks; unchanged, or none kept (Save Off), straight
///   to the world (`0x9A3B571D`), unsaved.
/// - **The leave** (`0x51123592`): let go (`0x5032C0`), then the world
///   (`0x5404A0`): no save point, so leaving the lot saves nothing.
///
/// Ours: the state is the port's save text (`savegame::write`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LotSnapshot(Option<String>);

impl LotSnapshot {
    /// The lot opened: the state kept when Save is not Off
    /// (`save_point`). A lot's leave always lets the last one go
    /// (`0x5032C0`), so an open starts afresh.
    pub fn open(&mut self, save_point: bool, state: impl FnOnce() -> String) {
        self.0 = save_point.then(state);
    }

    /// `0x52A4C0` after a Yes: whether the state changed since the open,
    /// a save point following; the snapshot let go either way.
    pub fn changed(&mut self, state: &str) -> bool {
        self.0.take().is_some_and(|kept| kept != state)
    }

    /// Whether a state is kept.
    pub fn kept(&self) -> bool {
        self.0.is_some()
    }

    /// `0x52A460(0)` as the shops and the crib call it at their open
    /// (`shop_saves::Screen`): the state kept only when none is kept
    /// already and Save is not Off (`save_point`), so a shop opened inside
    /// the crib or the front end's garage keeps the first one taken.
    pub fn keep(&mut self, save_point: bool, state: impl FnOnce() -> String) -> bool {
        if self.0.is_none() && save_point {
            self.0 = Some(state());
            return true;
        }
        false
    }

    /// `0x5032C0`: the kept state let go, no compare.
    pub fn let_go(&mut self) {
        self.0 = None;
    }

    /// The kept state, as a relaunch carries it (`career_carry`): the
    /// original's profile keeps it in memory through the dyno and the test
    /// track (`+0x16778`), the runtime's starts in the carry.
    pub fn held(&self) -> Option<&str> {
        self.0.as_deref()
    }

    /// The kept state carried from the runtime's last start put back.
    pub fn restore(&mut self, kept: Option<String>) {
        self.0 = kept;
    }
}

/// `DEFAULT_STRING_ERROR`: what `0x5120B0` names a car with no `CAR_NAME_`.
const NO_NAME: u32 = 0xC01A_6F63;

/// A car's name in the lot's questions (`0x5120B0`, every `%s` of
/// `0x4ED9E0`'s): the language's `CAR_NAME_%s%s` of the record's name
/// (`+0x00`, the model's folder name) and `""` (`0x783FE5`), else
/// `DEFAULT_STRING_ERROR`. The model's own name only when the language
/// has neither (ours: no language file).
pub fn car_name(strings: &crate::language::Strings, model: &str) -> String {
    strings
        .label(&format!("CAR_NAME_{model}"))
        .or_else(|| strings.get(NO_NAME))
        .unwrap_or(model)
        .to_string()
}

/// The question's text: the original's with its `%s` filled in order (the
/// car traded in, then the stock car) and its `^` line breaks as spaces.
pub fn fill(text: &str, names: &[&str]) -> String {
    let mut out = text.replace(" ^", " ").replace('^', " ");
    for name in names {
        out = out.replacen("%s", name, 1);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The lot's save point (`LotSnapshot`) on the exe: the open's
    /// `0x52A460(0)`, its `+0xA108` gate (`0x844AD8`) and its one snapshot
    /// at `+0x16778`; `0x52A4C0` answering unchanged with none kept; mode
    /// 6 (`0x4ED8A0`'s table) and `0x526ADEFC` asking it and saving with
    /// `0x141`, else `0x9A3B571D`; the leave's `0x51123592` letting it go
    /// with no save point.
    #[test]
    fn a_purchase_is_a_save_point_with_save_on() {
        let mut lot = LotSnapshot::default();
        lot.open(false, || "a".to_string());
        assert!(!lot.kept());
        assert!(!lot.changed("b"), "Save Off: no save point");
        lot.open(true, || "a".to_string());
        assert!(lot.kept());
        assert!(!lot.changed("a"), "unchanged");
        assert!(!lot.kept(), "let go");
        lot.open(true, || "a".to_string());
        assert!(lot.changed("b"));
        assert!(!lot.changed("c"), "one save point a snapshot");
    }

    /// `0x86347D` is the garage not being empty: D-Day's lent 350Z has
    /// none, the first car from the lot sets it whatever the car, an SUV or
    /// not; the Developer's stages always have one.
    #[test]
    fn a_car_of_its_own_is_a_garage_with_a_car() {
        assert!(!has_own_car(true, &[]));
        assert!(has_own_car(true, &[CarSave::stock("MIATA")]));
        assert!(has_own_car(true, &[CarSave::stock("HUMMER")]));
        assert!(has_own_car(false, &[]));
        // World setup's stage 0 group (`0x578060`) follows it: the crib's
        // beam with `FREE_ROAM_STAGE0` once the lot's car is bought.
        let names = |own| crate::race_barriers::setup_names(4000, false, 0, own, 1, 0);
        assert!(names(has_own_car(true, &[CarSave::stock("MIATA")]))
            .contains(&"FREE_ROAM_STAGE0".to_string()));
        assert!(names(has_own_car(true, &[])).contains(&"FREE_ROAM_STAGE0A".to_string()));
        // And stage 0's outruns (`0x513D30`) stop with it.
        assert!(!crate::career_outrun::ready(
            0,
            [true, false],
            false,
            0,
            3,
            -1.0
        ));
        assert!(crate::career_outrun::ready(
            0,
            [false, false],
            false,
            0,
            3,
            -1.0
        ));
        assert!(crate::career_outrun::ready(
            1,
            [true, false],
            false,
            0,
            5,
            -1.0
        ));
    }

    /// One slot at the start, one more per stage with a sponsor, five most.
    #[test]
    fn the_slots_open_with_the_sponsors() {
        assert_eq!(open_slots(&[]), 1);
        assert_eq!(open_slots(&[0, 0, 0x1672_6F4F]), 2);
        assert_eq!(open_slots(&[0, 0, 1, 2, 3, 4]), 5);
        assert_eq!(open_slots(&[1, 2, 3, 4, 5, 6, 7]), 5);
    }

    /// The lot asks as `0x495F00` decides: a purchase while a slot is
    /// empty, the car in use traded with one slot, a choice with more.
    #[test]
    fn the_lot_asks_by_the_garage() {
        assert_eq!(question(0, 1), Question::Buy);
        assert_eq!(question(1, 2), Question::Buy);
        assert_eq!(question(1, 1), Question::TradeInUse);
        assert_eq!(question(3, 3), Question::TradeOrBrowse);
        assert_eq!(question(5, 5), Question::TradeOrBrowse);
        // A garage holding more than its open slots counts its cars.
        assert_eq!(question(2, 1), Question::TradeOrBrowse);
        assert_eq!(Question::TradeInUse.body(), TRADE_BODY);
    }

    /// A modded Miata and a bought Miata are two cars: the second stock, in
    /// the next slot, the car in use; the first keeps its parts.
    #[test]
    fn a_second_car_of_a_model_is_its_own() {
        let mut modded = CarSave::stock("MIATA");
        modded.custom = vec![(63, 0x1234_ABCD)];
        modded.owned = vec![0xDEAD_BEEF];
        modded.performance = [1, 2, 3, 0, 0, 0, 0, 0, 0];
        let mut garage = vec![modded.clone()];
        let mut in_use = Some(0);
        let bought = buy(&mut garage, &mut in_use, 2, "MIATA").unwrap();
        assert_eq!(
            bought,
            Bought {
                slot: 1,
                in_use: true,
                traded: false
            }
        );
        assert_eq!(in_use, Some(1));
        assert_eq!(garage, vec![modded, CarSave::stock("MIATA")]);
        // Full now: no purchase, the lot trades instead.
        assert_eq!(buy(&mut garage, &mut in_use, 2, "240SX"), None);
        assert_eq!(question(garage.len(), 2), Question::TradeOrBrowse);
    }

    /// D-Day's first pick on a fresh career is stock, whatever a Developer's
    /// car of the model wears, and driving it keeps it in its slot: the
    /// Developer's cars by model are another list and stay as they were.
    #[test]
    fn the_first_pick_is_stock() {
        let mut modded = CarSave::stock("MIATA");
        modded.parts = vec![(crate::car_body::BodySlot::Hood, 0x201)];
        modded.owned_perf = vec![3, 17];
        modded.brands = vec![0x7A1F_0F1D];
        let mut save = crate::savegame::SaveGame::default();
        save.store(modded.clone());
        save.garage.clear();
        let bought = buy(
            &mut save.garage,
            &mut save.garage_car,
            open_slots(&save.sponsors),
            "MIATA",
        )
        .unwrap();
        assert_eq!(bought.slot, 0);
        assert_eq!(save.garage, vec![CarSave::stock("MIATA")]);
        assert_eq!(save.garage_car, Some(0));
        let mut driven = CarSave::stock("MIATA");
        driven.custom = vec![(63, 0x55)];
        save.keep_garage(0, driven.clone());
        assert_eq!(save.garage_in_use(), Some((0, &driven)));
        assert_eq!(save.cars, vec![modded]);
        let (back, refused) = crate::savegame::parse(&crate::savegame::write(&save));
        assert_eq!(refused, 0);
        assert_eq!(back, save);
        // One slot open at the start: a second car is a trade-in.
        assert_eq!(
            buy(&mut save.garage, &mut save.garage_car, 1, "240SX"),
            None
        );
        assert_eq!(question(1, 1), Question::TradeInUse);
    }

    /// A trade-in replaces the slot's car whole; the car in use moves only
    /// when it is the slot traded.
    #[test]
    fn a_trade_in_replaces_the_slot_whole() {
        let mut first = CarSave::stock("MIATA");
        first.owned = vec![1, 2];
        let mut garage = vec![first, CarSave::stock("240SX")];
        let other = trade(&mut garage, Some(1), 0, "CIVIC").unwrap();
        assert!(!other.in_use && other.traded);
        assert_eq!(garage[0], CarSave::stock("CIVIC"));
        let own = trade(&mut garage, Some(1), 1, "RX8").unwrap();
        assert!(own.in_use);
        assert_eq!(garage[1], CarSave::stock("RX8"));
        assert_eq!(trade(&mut garage, Some(1), 4, "RX8"), None);
    }

    /// `0x527890` asks every owned slot, not the car in use: an SUV in
    /// any slot answers, by the records' `+0x88A` in GLOBALB.
    #[test]
    fn an_suv_anywhere_in_the_garage() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let is_suv = |model: &str| {
            crate::car_suspension::find_record(&globalb, model)
                .and_then(|at| globalb.get(at + 0x88A).copied())
                .is_some_and(|flag| flag != 0)
        };
        assert!(is_suv("HUMMER") && is_suv("ESCALADE") && is_suv("NAVIGATOR"));
        assert!(!is_suv("MIATA") && !is_suv("350Z"));
        let mut garage = vec![CarSave::stock("MIATA")];
        assert!(!suv_owned(&garage, is_suv));
        garage.push(CarSave::stock("HUMMER"));
        // The car in use the first slot's MIATA, the SUV the second's.
        assert!(suv_owned(&garage, is_suv));
        assert!(!suv_owned(&[], is_suv));
    }

    /// `0x529E80`: a brand no part names is always owned; a named one when
    /// any slot's list holds it before its first 0.
    #[test]
    fn a_brand_owned_anywhere_in_the_garage() {
        let mut first = CarSave::stock("MIATA");
        first.brands = vec![0x1111_1111];
        let mut second = CarSave::stock("RX8");
        second.brands = vec![0x2222_2222, 0, 0x3333_3333];
        let garage = [first, second];
        assert!(brand_owned(&garage, 0x2222_2222, true));
        assert!(brand_owned(&garage, 0x1111_1111, true));
        // Past the list's first 0: not read.
        assert!(!brand_owned(&garage, 0x3333_3333, true));
        assert!(!brand_owned(&garage, 0x4444_4444, true));
        assert!(brand_owned(&garage, 0x4444_4444, false));
        assert!(!brand_owned(&[], 0x2222_2222, true));
    }

    /// `0x53B500`, `0x529F00`: a decal of a brand no part names is offered;
    /// a named one once any slot holds it, the car in use read live.
    #[test]
    fn the_decals_gated_by_the_garages_brands() {
        let shop = crate::car_upgrades::Shop::naming(vec![0xAAAA, 0xBBBB, 0xCCCC]);
        let mut first = CarSave::stock("MIATA");
        first.brands = vec![0xAAAA];
        let mut second = CarSave::stock("RX8");
        second.brands = vec![0xBBBB];
        let garage = [first, second];
        // The second slot in use, its list now 0xCCCC: the saved 0xBBBB gone.
        let live = [0xCCCC];
        let gate = BrandGate::new(&shop, &garage, Some(1), &live);
        assert!(gate.open(0xAAAA));
        assert!(!gate.open(0xBBBB));
        assert!(gate.open(0xCCCC));
        // No part names it, or no brand at all: offered.
        assert!(gate.open(0xDDDD));
        assert!(gate.open(0));
        assert!(gate.any_open([0xBBBB, 0xCCCC]));
        assert!(!gate.any_open([0xBBBB]));
        assert!(!gate.any_open(std::iter::empty()));
        // No slot in use (ours): the live list as one more slot.
        let gate = BrandGate::new(&shop, &garage, None, &live);
        assert!(gate.open(0xBBBB) && gate.open(0xCCCC));
        // An empty garage, nothing fitted: every named brand refused.
        let gate = BrandGate::new(&shop, &[], None, &[]);
        assert!(!gate.any_open([0xAAAA, 0xBBBB, 0xCCCC]));
    }

    /// The decals against the packages' brands: of the 186 (two variants
    /// of 93 brands), a career with nothing fitted is refused 54, the 27
    /// brands a performance part names; the rest always open, so the
    /// Decals row is never locked by this data. A brand fitted opens its
    /// two.
    #[test]
    fn the_decals_a_bare_career_is_refused() {
        let Ok(raw) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let bytes = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let shop = crate::car_upgrades::Shop::parse(&bytes).unwrap();
        let db = crate::car_parts_db::PartsDatabase::parse(&bytes).unwrap();
        let decals = crate::car_decals::Catalogue::parse(&db);
        let brands = || decals.decals.iter().map(|decal| decal.brand);
        let gate = BrandGate::new(&shop, &[], None, &[]);
        let refused: Vec<u32> = brands().filter(|&brand| !gate.open(brand)).collect();
        assert_eq!(decals.decals.len(), 186);
        assert_eq!(refused.len(), 54);
        assert!(gate.any_open(brands()));
        let live = [refused[0]];
        let gate = BrandGate::new(&shop, &[], None, &live);
        assert_eq!(brands().filter(|&brand| !gate.open(brand)).count(), 52);
    }

    /// `0x5120B0`: the language's `CAR_NAME_` of the record's name, else
    /// `DEFAULT_STRING_ERROR`; the model's name with no language.
    #[test]
    fn the_questions_name_the_car_as_the_language() {
        assert_eq!(
            car_name(&crate::language::Strings::default(), "MIATA"),
            "MIATA"
        );
        let Ok(bytes) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&bytes);
        assert_eq!(car_name(&strings, "MIATA"), "MX-5");
        assert_eq!(car_name(&strings, "PEUGOT"), "206");
        assert_eq!(car_name(&strings, "HUMMER"), "Hummer H2");
        assert_eq!(car_name(&strings, "350Z"), "350Z");
        assert_eq!(
            car_name(&strings, "NO_SUCH_CAR"),
            "FENG: Default string error."
        );
        assert_eq!(
            fill(
                strings.get(BUY_BODY).unwrap_or_default(),
                &[&car_name(&strings, "MIATA")]
            ),
            "Do you want this stock MX-5?"
        );
    }

    /// The lot's exit by slot 0: Rachel's notice with no car, else the
    /// question back to the world; the texts the original's.
    #[test]
    fn the_lot_exit_asks_by_slot_zero() {
        assert_eq!(exit(&[]), Exit::NoCar);
        assert_eq!(exit(&[CarSave::stock("MIATA")]), Exit::ToWorld);
        let Ok(bytes) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&bytes);
        assert_eq!(
            strings.get(Exit::NoCar.body()),
            Some("Rachel needs her car back. You have to select a new car before you leave.")
        );
        assert_eq!(
            strings.get(Exit::ToWorld.body()),
            Some("Are you sure you wish to exit back to Explore Mode?")
        );
    }

    /// The questions' text as the original's, filled.
    #[test]
    fn the_question_is_filled_in_order() {
        assert_eq!(
            fill(
                "Do you want to trade-in your %s ^for this stock %s?",
                &["MIATA", "240SX"]
            ),
            "Do you want to trade-in your MIATA for this stock 240SX?"
        );
    }

    /// The four texts are the original's, by their hashes.
    #[test]
    fn the_texts_are_the_originals() {
        let Ok(bytes) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&bytes);
        assert_eq!(strings.get(BUY_BODY), Some("Do you want this stock %s?"));
        assert_eq!(
            strings.get(TRADE_BODY),
            Some("Do you want to trade-in your %s ^for this stock %s?")
        );
        assert!(
            strings.get(TRADE_OR_BROWSE_BODY).is_some_and(
                |text| text.ends_with("Or do you want to choose one of your other cars?")
            )
        );
        assert_eq!(strings.get(TRADE_THIS), Some("Trade this car?"));
        assert_eq!(strings.get(BROWSE_OTHERS), Some("Browse My Other Cars"));
    }
}
