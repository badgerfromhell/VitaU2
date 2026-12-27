//! The shops' save points (item 70): the career's state kept at a shop's
//! open and compared at its leave, a change a save point and none nothing,
//! as the car lot's (`career_garage::LotSnapshot`, `0x4ED9E0`).
//!
//! - **The open** (`0x35F8620B`): `UI_ChoosePerformanceCategory`
//!   (`0x55C520`), `UI_GenericParts_Browser` (`0x566490`, the Body shop's
//!   and every parts list's), `UI_ChoosePaintCategory` (`0x562C50`),
//!   `UI_ICEMAIN` in its main mode (`0x568740`, `0x838998` 0) and
//!   `UI_CareerCrib` (`0x4AF3A0`, again on its question's No `0x43DA9FD0`,
//!   `0x1FAB5998`, `0x28C2C1B8` and `0x7D1E4C8C`) call `0x52A460(0)`: the
//!   profile's state kept (`0x52A280` at `+0x16778`) when none is kept and
//!   Gameplay > Save is not Off (`+0xA108`, `0x844AD8`). A shop opened in
//!   the crib or the front end's garage keeps the first one taken.
//! - **A shop's door** (`0x83898C` 0): its leave is `0x552C80`, which
//!   compares (`0x52A4C0`, the kept state let go): changed, the save point
//!   `0x4A3100` with `0x41`; unchanged, straight to the world (`0x5404A0`).
//! - **The crib's Return to Explore** (`0x451E768E`): `0x4AF360` compares,
//!   changed `0x4A3100` with `0x151`, unchanged the world (`0x9A3B571D`),
//!   then `0x5032C0`. Its Back to Main Menu (`0x30ED2368`) lets the state
//!   go (`0x5032C0`) and goes to `UI_Main.fng`: no save point.
//! - **The front end's garage left for its car screen** (`0x55BDF0`, the
//!   way back to `UI_QRCarSelect.fng` or `UI_OLCarSelect.fng`): a new car
//!   still stock let go (`0x521100`), then the compare, latched into
//!   `0x838540` unless it is latched already; Quick Race's garage
//!   (`0x83898C` 2) and online's (4) make a change the save point
//!   `0x4A3100` with `0x2042` there and then, the main menu's Customize (3)
//!   only latches it.
//! - **Customize's car screen left for the main menu** (`0x4FC1F0` in
//!   session `0x20` -> `0x4B22C0`): latched, the save point `0x4A3100` with
//!   `0x42` and then `UI_Main.fng`; else `UI_Main.fng` at once; the latch
//!   cleared either way (`0x50E2D0`). BUTTON1 on Customize's car screen
//!   (`0x4FCA38`) and on Quick Race's (`0x4FCC21`) clears it first.
//!
//! - **The front end's garage to the test track** (`0x55E520`, the Yes of
//!   its Performance Tuning / Dyno row's question, `0x55E790`, in modes 2
//!   to 4 alone): the compare (the kept state let go); a change, or no
//!   profile (`0x83AA00` 0), is the save point `0x4A3100` with `0x1141`
//!   before the test track; else straight to it (`0x461A18EE`,
//!   `0x5309E0`). The career's garage (mode 1) has no such row: its tuning
//!   keeps the state through the test track (`career_carry`), compared at
//!   the garage's back-out.
//! - **What is compared** (`0x52A280`): the profile's image, `0x5166B0`
//!   on its car list first (`+0x3B0`: the 48 stock rows, then My Cars'
//!   20 slots with their `0x106`-word customisation records), so a new car
//!   made in a slot and never touched is in the state kept at a shop's open;
//!   `0x521100` clears its slot (`+0x14` 2, the record zeroed) before
//!   `0x55BDF0`'s compare, which then finds a change: the question at
//!   Customize's way back follows, as the original's.
//!
//! **The pause menu's garage** (ours: free roam's garage row, with no door
//! and so no leave to compare at): each purchase or install asks for a save
//! point itself, run once that garage is left ([`garage_left`]) or before a
//! start made out of it. **START in a shop** (ours: the original's shops
//! read no `PAD_START`, `0xB5AF2461`) leaves it unasked, compared as its
//! question's Yes ([`leave_of`]).
//!
//! What a save point does is `MC_Main`'s (`0x4A3100`'s `0x40` kind,
//! `0x4E8D30`): Autosave (`0x844AD9`) saves, Prompt asks
//! (`SAVELOAD_CONFIRM_SAVE_THE_PROFILE`, state 5); Off keeps no state, so
//! none follows (`savegame::at`).

use crate::pause_menu::Page;

/// A screen whose open keeps the career's state (`0x52A460(0)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    /// `UI_ChoosePerformanceCategory` (`0x55C520`).
    Performance,
    /// `UI_GenericParts_Browser` (`0x566490`): the Body shop.
    Parts,
    /// `UI_ChoosePaintCategory` (`0x562C50`): the Graphics shop.
    Graphics,
    /// `UI_ICEMAIN` in its main mode (`0x568740`): Car Specialties.
    Specialties,
    /// `UI_CareerCrib` (`0x4AF3A0`).
    Crib,
}

impl Screen {
    pub const ALL: [Screen; 5] = [
        Screen::Performance,
        Screen::Parts,
        Screen::Graphics,
        Screen::Specialties,
        Screen::Crib,
    ];

    /// The screen's handler.
    pub const fn handler(self) -> u32 {
        match self {
            Screen::Performance => 0x55C520,
            Screen::Parts => 0x566490,
            Screen::Graphics => 0x562C50,
            Screen::Specialties => 0x568740,
            Screen::Crib => 0x4AF3A0,
        }
    }

    /// The port's page for it: the shops' main pages and the crib's.
    pub fn of_page(page: Page) -> Option<Screen> {
        Some(match page {
            Page::Performance => Screen::Performance,
            Page::BodyShop => Screen::Parts,
            Page::GraphicsShop => Screen::Graphics,
            Page::Specialties => Screen::Specialties,
            Page::Crib => Screen::Crib,
            _ => return None,
        })
    }
}

/// Where the kept state is compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    /// A shop left at its door (`0x552C80`).
    Door,
    /// The crib's Return to Explore (`0x4AF360`).
    Crib,
    /// Quick Race's garage back to its car screen (`0x55BDF0`, `0x83898C`
    /// 2).
    QuickRaceGarage,
    /// The main menu's Customize back to its car screen (`0x55BDF0`, 3).
    CustomizeGarage,
    /// Customize's car screen back to the main menu (`0x4B22C0`): the
    /// latch alone, no compare.
    CustomizeCars,
}

/// How the shop whose first page was `page` is left: the crib, and its
/// garage, by the crib's compare, every other by its door's.
pub fn leave_of(page: Option<Page>) -> Leave {
    match page {
        Some(Page::Crib | Page::Garage) => Leave::Crib,
        _ => Leave::Door,
    }
}

/// Whether the pause menu's garage is left (ours): the menu closed, or on a
/// page that is neither the garage nor one of its shops'. A save point a
/// purchase there asked for waits for it, as a shop's waits for its leave,
/// and does not wait for the menu to close: Quit to Main Menu is on the page
/// above. The tuning's pages are no shop's.
pub fn garage_left(menu_open: bool, page: Page) -> bool {
    if !menu_open {
        return true;
    }
    let mut page = page;
    // At most every page: Unique Choice and Unique Skip are each other's
    // parent.
    for _ in 0..Page::ALL.len() {
        match page {
            Page::Garage => return false,
            Page::Root | Page::TuneModes => return true,
            _ => page = page.parent(),
        }
    }
    true
}

/// What follows a leave.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follows {
    /// A save point (`0x4A3100` with these flags): Autosave saves, Prompt
    /// asks.
    SavePoint(u32),
    /// The change latched for Customize's way back to the main menu.
    Latched,
    Nothing,
}

/// The front end's garage to the test track (`0x55E520`): the save point
/// `0x1141` on a change or with no profile (`named` false, `0x83AA00` 0),
/// else nothing before the test track.
pub fn test_track(changed: bool, named: bool) -> Follows {
    if changed || !named {
        Follows::SavePoint(0x1141)
    } else {
        Follows::Nothing
    }
}

/// What follows `leave`, given whether the state changed since it was kept
/// (`0x52A4C0`; nothing kept, unchanged), and the latch (`0x838540`) it
/// sets or reads.
pub fn follows(leave: Leave, changed: bool, latch: &mut bool) -> Follows {
    match leave {
        Leave::Door if changed => Follows::SavePoint(0x41),
        Leave::Crib if changed => Follows::SavePoint(0x151),
        Leave::Door | Leave::Crib => Follows::Nothing,
        Leave::QuickRaceGarage | Leave::CustomizeGarage => {
            if !*latch {
                *latch = changed;
            }
            match (leave, changed) {
                (Leave::QuickRaceGarage, true) => Follows::SavePoint(0x2042),
                (_, true) => Follows::Latched,
                _ => Follows::Nothing,
            }
        }
        Leave::CustomizeCars => {
            if std::mem::take(latch) {
                Follows::SavePoint(0x42)
            } else {
                Follows::Nothing
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_is_a_save_point_and_none_nothing() {
        let mut latch = false;
        assert_eq!(
            follows(Leave::Door, true, &mut latch),
            Follows::SavePoint(0x41)
        );
        assert_eq!(follows(Leave::Door, false, &mut latch), Follows::Nothing);
        assert_eq!(
            follows(Leave::Crib, true, &mut latch),
            Follows::SavePoint(0x151)
        );
        assert_eq!(follows(Leave::Crib, false, &mut latch), Follows::Nothing);
        assert!(!latch, "the doors and the crib never latch");
        // Customize: latched, then saved at the main menu, once.
        assert_eq!(
            follows(Leave::CustomizeGarage, true, &mut latch),
            Follows::Latched
        );
        assert!(latch);
        // A later unchanged visit keeps the latch.
        assert_eq!(
            follows(Leave::CustomizeGarage, false, &mut latch),
            Follows::Nothing
        );
        assert!(latch);
        assert_eq!(
            follows(Leave::CustomizeCars, false, &mut latch),
            Follows::SavePoint(0x42)
        );
        assert!(!latch);
        assert_eq!(
            follows(Leave::CustomizeCars, false, &mut latch),
            Follows::Nothing
        );
        // Quick Race's: a save point there and then, latched too.
        assert_eq!(
            follows(Leave::QuickRaceGarage, true, &mut latch),
            Follows::SavePoint(0x2042)
        );
        assert!(latch);
        latch = false;
        assert_eq!(
            follows(Leave::QuickRaceGarage, false, &mut latch),
            Follows::Nothing
        );
        assert!(!latch);
        assert_eq!(Screen::of_page(Page::BodyShop), Some(Screen::Parts));
        assert_eq!(Screen::of_page(Page::Garage), None);
        assert_eq!(Screen::of_page(Page::CarSelect), None);
        // `0x52A460(0)`: none kept with Save Off; the first open's kept,
        // a shop inside the crib keeping nothing over it; the compare
        // takes it, `0x5032C0` lets it go.
        let mut snapshot = crate::career_garage::LotSnapshot::default();
        assert!(!snapshot.keep(false, || "crib".to_string()));
        assert!(!snapshot.kept());
        assert!(
            !snapshot.changed("anything"),
            "none kept compares unchanged"
        );
        assert!(snapshot.keep(true, || "crib".to_string()));
        assert!(!snapshot.keep(true, || unreachable!("one kept already")));
        assert!(snapshot.changed("shop"));
        assert!(!snapshot.kept());
        assert!(snapshot.keep(true, || "crib".to_string()));
        assert!(!snapshot.changed("crib"));
        assert!(snapshot.keep(true, || "crib".to_string()));
        snapshot.let_go();
        assert!(!snapshot.kept());
    }

    /// A purchase in the pause menu's garage is saved as that garage is
    /// left: on the pause's first page, where Quit is, not only once the
    /// menu closes; never over a shop's own pages.
    #[test]
    fn the_pause_menus_garage_saves_as_it_is_left() {
        for page in [
            Page::Garage,
            Page::CarSelect,
            Page::BodyShop,
            Page::BodyParts,
            Page::RimBrands,
            Page::Rims,
            Page::Performance,
            Page::PerfPackage,
            Page::PerfParts,
            Page::GraphicsShop,
            Page::Paint,
            Page::Vinyls,
            Page::VinylColours,
            Page::Decals,
            Page::Specialties,
            Page::Neon,
            Page::TrunkSlots,
        ] {
            assert!(!garage_left(true, page), "{page:?}");
            assert!(garage_left(false, page), "{page:?}, the menu closed");
        }
        for page in [
            Page::Root,
            Page::Options,
            Page::Races,
            Page::WorldMap,
            Page::TuneModes,
            Page::TuneMain,
            Page::TuneSliders,
        ] {
            assert!(garage_left(true, page), "{page:?}");
        }
        // Two pages that are each other's parent answer too.
        assert!(garage_left(true, Page::UniqueChoice));
        assert!(garage_left(true, Page::RaceMenu));
    }

    /// START leaves a shop as its question's Yes does: the crib's compare
    /// for the crib and its garage, the door's for the rest.
    #[test]
    fn a_shop_is_left_by_the_page_it_opened_on() {
        assert_eq!(leave_of(Some(Page::Crib)), Leave::Crib);
        assert_eq!(leave_of(Some(Page::Garage)), Leave::Crib);
        for screen in [
            Page::Performance,
            Page::BodyShop,
            Page::GraphicsShop,
            Page::Specialties,
        ] {
            assert_eq!(leave_of(Some(screen)), Leave::Door);
        }
        assert_eq!(leave_of(None), Leave::Door);
    }

    /// `0x55E520` on Yes (`0x34DC1BEC`): the compare, changed the save
    /// point `0x1141`; unchanged with `0x83AA00` clear the same; else
    /// `0x461A18EE` to the test track. And what the compare reads:
    /// `0x52A280` serialises the car list at the profile's `+0x3B0` first
    /// (`0x5166B0`: 48 rows of 6 words, then 20 slots of 5 and `0x106`
    /// words), which `0x521100` clears for an untouched new car (`+0x14`
    /// 2, `0x106` words zeroed) before `0x55BDF0`'s compare.
    #[test]
    fn the_test_track_and_the_record_are_the_originals() {
        assert_eq!(test_track(true, true), Follows::SavePoint(0x1141));
        assert_eq!(test_track(false, false), Follows::SavePoint(0x1141));
        assert_eq!(test_track(false, true), Follows::Nothing);
    }
}
