//! The profile's My Cars (the main menu's Customize, Quick Race's My Cars
//! category 2; `tools/research-customize/REPORT.md`): the cars made in the
//! front end's garage and kept in the profile.
//!
//! - **The slots** (`0x5036F0`): the pool's indices 48 to 67, twenty
//!   `TUNED_CAR_%d`, category 2; a slot is free when its `+8` is 0
//!   (`0x5036C0`, `0x5165E0`).
//! - **A new car** (`0x552CC0(3, ...)`, `0x52A710`): a stock car accepted on
//!   Customize's car screen is copied into the first free slot, its model's
//!   stock parts (`0x516B90`); a My Cars car is worked on in place
//!   (`0x5035C0`). With no slot free even an edit is refused
//!   (`CUSTOMIZE_SORRY_TOO_MANY_CARS`).
//! - **An untouched copy** (`0x521100` at the garage's BACK): a new car still
//!   its model's stock car, by its performance and its 170 part slots
//!   (`0x50E900`), is let go, its slot free again ([`untouched`]).
//! - **Delete** (`0x4EF090`, `0x52A6C0`): the slot emptied.
//!
//! Ours on the card: `mycars.txt` in the profile's folder (beside its
//! `career.txt` and `quickrace.txt`, `profiles`), or in the save folder
//! with no profile active; each car `mycar.<n>.model=` and its lines as a
//! career garage slot's (`savegame::write_numbered`). It is the save's:
//! written only at a save point Gameplay > Save lets through
//! (`shop_saves`). What the original keeps in memory between its saves,
//! the runtime's own starts carry in [`Carry`].

use crate::savegame::{self, CarSave};

/// The file's name.
pub const FILE: &str = "mycars.txt";
/// [`Carry`]'s file, in the save folder (ours).
pub const CARRY_FILE: &str = "mycars-carried.txt";

/// My Cars as the original holds them in memory, carried through the
/// runtime's own starts (ours): the original's front end, garage and
/// tuning are one run of the game, the runtime's each a start, so a car
/// worked on and not saved (Save Off, Prompt's No, or a change not yet at
/// its save point) rides here from one start to the next, beside the
/// saved [`FILE`]. A game's own start (no `boot_request`) drops it, as
/// quitting the original drops what it never saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Carry {
    /// The profile the cars are; `None` the save folder's own.
    pub profile: Option<String>,
    /// `0x838540`: a change latched by the front end's garage for
    /// Customize's way back to the main menu (`shop_saves::Leave`).
    pub pending: bool,
    pub cars: MyCars,
}

impl Carry {
    /// The file's text.
    pub fn format(&self) -> String {
        format!(
            "# My Cars carried through the runtime's own starts, not saved (ours)\n\
             profile={}\npending={}\n{}",
            self.profile.as_deref().unwrap_or(""),
            u8::from(self.pending),
            self.cars.format()
        )
    }

    /// The file read back, its cars in `slots` slots.
    pub fn parse(text: &str, slots: usize) -> Carry {
        let value = |key: &str| {
            text.lines()
                .find_map(|line| line.trim().strip_prefix(key)?.strip_prefix('='))
                .map(str::trim)
        };
        Carry {
            profile: value("profile")
                .filter(|name| !name.is_empty())
                .map(str::to_string),
            pending: value("pending") == Some("1"),
            cars: MyCars::parse(text, slots),
        }
    }

    /// Whether it is the cars of the profile `active`.
    pub fn of(&self, active: Option<&str>) -> bool {
        self.profile.as_deref() == active
    }
}
/// The lines' prefix.
pub const PREFIX: &str = "mycar";
/// The slots (`0x5036F0`: `TUNED_CAR_0` to `_19`).
pub const SLOTS: usize = 20;

/// `0x50E900` as `0x521100` asks it: a car still its model's stock car by
/// its performance and its part slots (body and customisation); its tuning
/// and what it owns are not asked.
pub fn untouched(car: &CarSave) -> bool {
    car.parts.is_empty()
        && car.performance.iter().all(|&level| level == 0)
        && car.perf_parts.as_ref().is_none_or(|parts| parts.is_empty())
        && car.custom.is_empty()
}

/// The profile's My Cars by slot; `None` an empty slot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MyCars {
    pub slots: Vec<Option<CarSave>>,
}

impl MyCars {
    /// `slots` empty slots.
    pub fn empty(slots: usize) -> Self {
        Self {
            slots: vec![None; slots],
        }
    }

    /// The file's cars in `slots` slots; a number past them is dropped.
    pub fn parse(text: &str, slots: usize) -> Self {
        let mut cars = Self::empty(slots);
        for (number, car) in savegame::parse_numbered(text, PREFIX) {
            if let Some(slot) = cars.slots.get_mut(number) {
                *slot = Some(car);
            }
        }
        cars
    }

    /// The file's text.
    pub fn format(&self) -> String {
        let cars: Vec<(usize, &CarSave)> = self
            .slots
            .iter()
            .enumerate()
            .filter_map(|(slot, car)| Some((slot, car.as_ref()?)))
            .collect();
        format!(
            "# My Cars: the cars the main menu's Customize made\n{}",
            savegame::write_numbered(PREFIX, &cars, savegame::names())
        )
    }

    /// The car in `slot`.
    pub fn get(&self, slot: usize) -> Option<&CarSave> {
        self.slots.get(slot)?.as_ref()
    }

    /// The first empty slot.
    pub fn free(&self) -> Option<usize> {
        self.slots.iter().position(Option::is_none)
    }

    /// `car` kept in `slot`, over what it held.
    pub fn keep(&mut self, slot: usize, car: CarSave) -> bool {
        match self.slots.get_mut(slot) {
            Some(kept) => {
                *kept = Some(car);
                true
            }
            None => false,
        }
    }

    /// `slot` emptied.
    pub fn remove(&mut self, slot: usize) -> Option<CarSave> {
        self.slots.get_mut(slot)?.take()
    }

    /// The cars held, with their slots.
    pub fn cars(&self) -> impl Iterator<Item = (usize, &CarSave)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(slot, car)| Some((slot, car.as_ref()?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_car_survives_its_file() {
        let mut cars = MyCars::empty(4);
        let mut car = CarSave::stock("240SX");
        car.performance[0] = 2;
        car.custom = vec![(63, 0x1234_5678)];
        assert!(cars.keep(2, car.clone()));
        assert_eq!(cars.free(), Some(0));
        let read = MyCars::parse(&cars.format(), 4);
        assert_eq!(read.get(2), Some(&car));
        assert_eq!(read.get(0), None);
        assert_eq!(read.cars().count(), 1);
    }

    /// The carry keeps its profile, the latch and the cars; another
    /// profile's is not the active one's.
    #[test]
    fn a_carry_survives_its_file() {
        let mut cars = MyCars::empty(SLOTS);
        let mut car = CarSave::stock("RX8");
        car.performance[1] = 3;
        cars.keep(5, car.clone());
        let carry = Carry {
            profile: Some("AMY".to_string()),
            pending: true,
            cars,
        };
        let read = Carry::parse(&carry.format(), SLOTS);
        assert_eq!(read, carry);
        assert!(read.of(Some("AMY")));
        assert!(!read.of(Some("BEN")));
        assert!(!read.of(None));
        let none = Carry::parse(
            &Carry {
                profile: None,
                pending: false,
                cars: MyCars::empty(SLOTS),
            }
            .format(),
            SLOTS,
        );
        assert!(none.of(None));
        assert!(!none.pending);
        assert_eq!(none.cars.cars().count(), 0);
    }

    #[test]
    fn an_untouched_copy_is_its_stock_car() {
        let mut car = CarSave::stock("RX8");
        car.tuning[0][0] = 120;
        assert!(untouched(&car));
        car.custom = vec![(63, 1)];
        assert!(!untouched(&car));
        let mut car = CarSave::stock("RX8");
        car.performance[3] = 1;
        assert!(!untouched(&car));
    }

    /// The slots and the pool's order on the exe: `0x5165E0` walks twenty
    /// My Cars records from `+0x544` (`+0x54C` their handle), `0x434`
    /// apart; `0x5036F0` lays the pool out as stock (48 of `0x1C` from
    /// `+0`), My Cars (20 from `+0x544`), the career's slots (5 from
    /// `+0x5954`, `0x503680`'s `+0x595C` handles) and the sponsor cars (12
    /// of `0x1C` from `+0x9A84`, `0x503590`'s `+0x9A8C`), in that order.
    #[test]
    fn twenty_slots_after_the_stock_cars() {
        use crate::quick_race_cars::POOL_ORDER;
        assert_eq!(POOL_ORDER.map(|(category, _)| category), [1, 2, 4, 8]);
    }

    /// The front end's garage (`0x520D60`): Paint / Vinyls only outside
    /// the crib's Change Parts (`0x83898C` 1), Performance Tuning only for
    /// Quick Race's, the main menu's and online's Customize (2, 3, 4) and
    /// not in session `0x200`: `pause_menu`'s `CUSTOMIZE_SHOP` and
    /// `CAR_SHOP`.
    #[test]
    fn the_garages_rows_are_the_originals() {
        use crate::pause_menu::{Entry, Page, CAR_SHOP, CUSTOMIZE_SHOP};
        assert_eq!(
            CUSTOMIZE_SHOP,
            &[
                Entry::Open(Page::BodyShop),
                Entry::Open(Page::Performance),
                Entry::Open(Page::GraphicsShop),
                Entry::Open(Page::Specialties),
                Entry::Open(Page::TuneModes),
            ]
        );
        assert!(!CAR_SHOP.contains(&Entry::Open(Page::GraphicsShop)));
        assert!(!CAR_SHOP.contains(&Entry::Open(Page::TuneModes)));
    }

    #[test]
    fn a_number_past_the_slots_is_dropped() {
        let text = "mycar.9.model=RX8\nmycar.1.model=MIATA\nmycar.3.parts=\n";
        let read = MyCars::parse(text, 4);
        assert_eq!(read.get(1).map(|car| car.model.as_str()), Some("MIATA"));
        assert_eq!(read.cars().count(), 1);
    }
}
