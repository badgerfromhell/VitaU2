//! The career's Car Select (N53, `UI_CareerCarSelect.fng` over
//! `GarageMain.fng`; `tools/research-next/FINISH-N52-N54.md`, N53): the
//! crib's five garage slots, each "Slot N", an owned car, a slot open for a
//! sponsor car or a locked one, and what Accept says on each.
//!
//! - `0x4E0160` walks the five `CAREER_SLOT_n` records (`0x5162D0(4)`) and
//!   makes an entry each: locked (`slot+0x7F4`, or no car type), open and
//!   not owned (`+0x7F5` 0), or owned (its car built and customised). The
//!   first is selected.
//! - `0x4B0140` draws the selected entry: `SLOT_TITLE` "%s %d" with "Slot"
//!   (`0x93475966`) and its number from 1; an owned one its maker's logo,
//!   badge and three bars, `SPONSOR_LOCKED_TEXT` hidden; an open one "OPEN
//!   FOR SPONSOR CAR" (`0xCA89507E`), a locked one "LOCKED" (`0xC9F7F7E5`),
//!   `CARBADGE` and `BOTTOM_GROUP` hidden. The arrows hide at the first and
//!   the last entry.
//! - `0x4DFC50`: LEFT and RIGHT move, no wrap; Accept on an owned car not in
//!   use asks "Do you want to drive your %s instead of your %s?"
//!   (`0x1231C38F`, the entry's car then the one in use), Yes
//!   (`0xD05FC3A3`) making it the car in use (`0x500BD0`); on the car in use
//!   "You're already driving your %s!" (`0x7EE84E4E`); on an open slot
//!   "Pick up your FREE sponsor car^ at the local car lot." (`0xCF3B2D70`);
//!   on a locked one "You'll have to win some more races!" (`0x2415BE66`).
//!   Back goes to the crib (`0xE1FDE1D1`).
//! - **The Visual Rating** ([`meter`]): the constructor `0x4F9AD0` brings
//!   up `UI_Menu_Asset_Reputation.fng` (`0x557EC0`) with the first entry's
//!   car as its baseline and no preview (`0x55B1A0(0x511E00(0), 0)`); each
//!   move (`0x4B04C0`) does the same for an owned entry and takes the asset
//!   away for an open or a locked one (`0x53D8C0`).
//! - **The turntable** ([`turntable`]): a move stamps the time (`+0xB8`),
//!   and the frame message `0xC98356BA` past the wait builds an owned
//!   entry's car, with its parts, on GarageMain's platform
//!   (`0x4D8EC0(0x511E00(), 1, 0)`); an open or a locked entry builds
//!   nothing (`0x4A7960`, `0x4A7930` only turn the platform). The car lot's
//!   browse of the garage (mode 5, `0x4AFFA0`) does the same.
//!
//! Ours: the slots' locked and owned bytes are the save's garage and the
//! slots its sponsors open (`career_garage::slots`); the platform's swap
//! (`0x4A7830`'s `+0x148`, the direction `0x4A7900` to `0x4A7960` set) is
//! the lot's swap of the car shown, with no turn.

/// "Slot", `SLOT_TITLE`'s word.
pub const SLOT: u32 = 0x9347_5966;
/// "OPEN FOR SPONSOR CAR".
pub const OPEN_FOR_SPONSOR: u32 = 0xCA89_507E;
/// "LOCKED".
pub const LOCKED: u32 = 0xC9F7_F7E5;
/// "Do you want to drive your %s instead of your %s?"
pub const DRIVE_INSTEAD: u32 = 0x1231_C38F;
/// "You're already driving your %s!"
pub const ALREADY_DRIVING: u32 = 0x7EE8_4E4E;
/// "Pick up your FREE sponsor car^ at the local car lot."
pub const PICK_UP_SPONSOR_CAR: u32 = 0xCF3B_2D70;
/// "You'll have to win some more races!"
pub const WIN_MORE_RACES: u32 = 0x2415_BE66;

/// The row both lists open on: the list's head, whatever the car driven.
/// The Car Select's `0x4E0160` and the car lot's `0x4DF9C0` (stock cars, or
/// the garage in mode 5) each set the selected entry (`+0x54`, `+0x58`) to
/// the first one built, and nothing moves it before the screen is drawn.
pub const OPENS_AT: usize = 0;

/// One of the five entries (`0x4E0160`), by its garage slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entry {
    /// A car in the slot (`+0x7F5` set).
    Owned(usize),
    /// Open and empty: a sponsor car's to fill (`+0x931` 1).
    Open(usize),
    /// Locked (`+0x7F4`; `+0x930` and `+0x931` 1).
    Locked(usize),
}

impl Entry {
    /// The garage slot, from 0.
    pub fn slot(self) -> usize {
        match self {
            Entry::Owned(slot) | Entry::Open(slot) | Entry::Locked(slot) => slot,
        }
    }

    /// `SPONSOR_LOCKED_TEXT`'s text, for a slot with no car.
    pub fn status(self) -> Option<u32> {
        match self {
            Entry::Owned(_) => None,
            Entry::Open(_) => Some(OPEN_FOR_SPONSOR),
            Entry::Locked(_) => Some(LOCKED),
        }
    }
}

/// `0x4E0160`'s entries for a garage of `owned` cars with `open` slots: the
/// owned first, then the open, then the locked; five in all.
pub fn entries(owned: usize, open: usize) -> Vec<Entry> {
    crate::career_garage::slots(owned, open)
        .iter()
        .enumerate()
        .map(|(at, slot)| match (slot.owned, slot.excluded) {
            (true, _) => Entry::Owned(at),
            (false, false) => Entry::Open(at),
            (false, true) => Entry::Locked(at),
        })
        .collect()
}

/// `SLOT_TITLE`: "%s %d", the word and the entry's number from 1.
pub fn title(word: &str, entry: Entry) -> String {
    format!("{word} {}", entry.slot() + 1)
}

/// What Accept does (`0x4DFC50`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reply {
    /// Yes or No, the text's hash: Yes drives the entry's car.
    Ask(u32),
    /// An OK notice, the text's hash.
    Notice(u32),
}

/// Accept on `entry`, `in_use` the slot of the car in use.
pub fn accept(entry: Entry, in_use: Option<usize>) -> Reply {
    match entry {
        Entry::Owned(slot) if Some(slot) == in_use => Reply::Notice(ALREADY_DRIVING),
        Entry::Owned(_) => Reply::Ask(DRIVE_INSTEAD),
        Entry::Open(_) => Reply::Notice(PICK_UP_SPONSOR_CAR),
        Entry::Locked(_) => Reply::Notice(WIN_MORE_RACES),
    }
}

/// What the Visual Rating's asset does on `entry` (`0x4F9AD0`, `0x4B04C0`):
/// an owned slot's car as the baseline, no preview; nothing on a slot with
/// no car (`rating_meter::car_browser`, the entry's `+0x930` and `+0x931`).
pub fn meter(entry: Entry) -> crate::rating_meter::Screen {
    match entry {
        Entry::Owned(_) => crate::rating_meter::car_browser(false, false),
        Entry::Open(_) => crate::rating_meter::car_browser(false, true),
        Entry::Locked(_) => crate::rating_meter::car_browser(true, true),
    }
}

/// What stands on the turntable for an entry rested on
/// (`0xC98356BA`'s `0x4D8EC0(0x511E00(), 1, 0)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turntable {
    /// The car in use, as it is driven.
    Own,
    /// Another garage slot's car, as the save keeps it.
    Saved(usize),
    /// An open or a locked slot: no car is built, the last one stays.
    Keep,
}

/// [`Turntable`] for `entry`, `in_use` the slot of the car in use.
pub fn turntable(entry: Entry, in_use: Option<usize>) -> Turntable {
    match entry {
        Entry::Owned(slot) if Some(slot) == in_use => Turntable::Own,
        Entry::Owned(slot) => Turntable::Saved(slot),
        Entry::Open(_) | Entry::Locked(_) => Turntable::Keep,
    }
}

/// LEFT and RIGHT (`0x4B04C0`): the previous or next entry, no wrap.
pub fn step(selected: usize, count: usize, right: bool) -> usize {
    if right {
        (selected + 1).min(count.saturating_sub(1))
    } else {
        selected.saturating_sub(1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One car with two slots open: the car, an open slot, three locked;
    /// the five garage slots in order.
    #[test]
    fn the_five_slots_are_owned_open_or_locked() {
        assert_eq!(
            entries(1, 2),
            vec![
                Entry::Owned(0),
                Entry::Open(1),
                Entry::Locked(2),
                Entry::Locked(3),
                Entry::Locked(4)
            ]
        );
        assert_eq!(
            entries(5, 5)
                .iter()
                .filter(|e| e.status().is_none())
                .count(),
            5
        );
        assert_eq!(entries(0, 1)[0], Entry::Open(0));
        assert_eq!(title("Slot", Entry::Locked(2)), "Slot 3");
        assert_eq!(Entry::Open(1).status(), Some(OPEN_FOR_SPONSOR));
        assert_eq!(Entry::Locked(4).status(), Some(LOCKED));
    }

    /// Accept: the car in use is already driven, another owned car is
    /// asked about, an open slot sends to the lot, a locked one wants wins.
    #[test]
    fn accept_answers_each_slot_as_the_original() {
        assert_eq!(
            accept(Entry::Owned(0), Some(0)),
            Reply::Notice(ALREADY_DRIVING)
        );
        assert_eq!(accept(Entry::Owned(1), Some(0)), Reply::Ask(DRIVE_INSTEAD));
        assert_eq!(
            accept(Entry::Open(2), Some(0)),
            Reply::Notice(PICK_UP_SPONSOR_CAR)
        );
        assert_eq!(
            accept(Entry::Locked(3), Some(0)),
            Reply::Notice(WIN_MORE_RACES)
        );
        assert_eq!(step(0, 5, false), 0);
        assert_eq!(step(4, 5, true), 4);
        assert_eq!(step(2, 5, true), 3);
    }

    /// The Visual Rating and the turntable by entry (`0x4F9AD0`,
    /// `0x4B04C0`, `0xC98356BA`), on the test profile TFinal (five slots
    /// open, the SKYLINE in the first) and on it with a second car bought:
    /// an owned slot rated alone and built, the car in use as driven, a
    /// slot with no car neither rated nor built.
    #[test]
    fn the_meter_and_the_turntable_by_entry() {
        use crate::rating_meter::Screen;
        assert_eq!(meter(Entry::Owned(3)), Screen::Browser);
        assert_eq!(meter(Entry::Open(1)), Screen::Removed);
        assert_eq!(meter(Entry::Locked(4)), Screen::Removed);
        assert_eq!(turntable(Entry::Owned(0), Some(0)), Turntable::Own);
        assert_eq!(turntable(Entry::Owned(2), Some(0)), Turntable::Saved(2));
        assert_eq!(turntable(Entry::Open(1), Some(0)), Turntable::Keep);
        assert_eq!(turntable(Entry::Locked(4), None), Turntable::Keep);
    }

    /// The texts are the language file's.
    #[test]
    fn the_texts_are_the_language_files() {
        let Ok(bytes) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse(&bytes);
        assert_eq!(strings.get(SLOT), Some("Slot"));
        assert_eq!(strings.get(OPEN_FOR_SPONSOR), Some("OPEN FOR SPONSOR CAR"));
        assert_eq!(strings.get(LOCKED), Some("LOCKED"));
        assert!(strings
            .get(DRIVE_INSTEAD)
            .is_some_and(|t| t.matches("%s").count() == 2));
        assert!(strings
            .get(ALREADY_DRIVING)
            .is_some_and(|t| t.contains("%s")));
        assert!(strings
            .get(PICK_UP_SPONSOR_CAR)
            .is_some_and(|t| t.contains("sponsor")));
        assert!(strings.get(WIN_MORE_RACES).is_some());
    }
}
