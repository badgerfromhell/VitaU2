//! When each front end screen plays its sounds, as its own handler does
//! (item 38; the sweep of 2026-12-10, `tools/research-fesounds/TABLE.md`).
//! `fe_sounds` is the table (`0x50CF40`) and its banks; this is which of
//! its entries a screen reads on which event: a menu action on a control
//! (`0x50D150`, `0x51DE60` with the control 0, `0x51DE30`) or a bare id
//! (`0x50D180`).
//!
//! - **The input-ready**: every package's Event Handler (`0x47FF4E7C`)
//!   `CALL` sends `0x35F8620B` to the screen's code 180 ms after the page
//!   is built ([`READY_MS`], read from the packages by the tests). The race
//!   prompt (`0x499C4E`) and the status screen (`0x4B1F56`) answer it with
//!   the bare id 0xF, as the SMS screens do (`sms_screen`); the shop's
//!   door dialog with BACK's sample (`0x4996C3`, `0x51DE60(pkg, 10)`); the
//!   message-event dialog (`0x498F00`) with none.
//! - **The engage dialogs** ([`engage`]): `UI_EngageRaceDialog`
//!   (`0x499C00`), `UI_EngageShopDialog` (`0x499690`; a shop's door, or a
//!   failed task's retry when a task is held and failed, `0x501690` and
//!   `0x85B940`) and `UI_EngageEventDialog` (`0x498F00`, a magazine's
//!   offer).
//! - **The generic dialog** ([`dialog`], `0x54C050`): every question box.
//!   No sound as it comes up: no dialog plays SUMMON_DIALOG (action 1 has
//!   one reader, `0x49B99C`, an option widget's own).
//! - **The icon scroller** ([`icon_scroller`], `0x543D40`), the base of the
//!   post-race menu (`0x4F39A0`), the sponsor contract (`0x4C1340`), the
//!   pause (`0x4C2170`), the main menu, the crib and the shops' category
//!   screens: its control `+0x30` is ICONSCROLLER (`0x5523EA`). Every one
//!   is horizontal (`0x543840`), so the pages the port draws as lists
//!   ([`ICON_SCROLLERS`]: a race's pause, the tuning's screens) move with
//!   LEFT and RIGHT too.
//! - **The brand screen** ([`brand_screen`], `UI_PerformanceBrandSelect`,
//!   `0x5532B0`): its rows toggles (`0x550330`), a row with one brand
//!   inactive and stepped over.
//! - **The car lot** ([`car_lot`], `0x4AFFA0`), held at its ends, and the
//!   **dyno's run** ([`dyno_run`], `0x54A800`, `0x53D510`), silent.
//! - **The status screen** ([`status`], `0x4B1F20`, `0x4B1E60`,
//!   `0x4B1A50`) and **Race Stats** ([`race_stats`], `0x4FBE20`,
//!   `0x4F3DE0`).
//! - **The World Map** ([`world_map`], `0x4E08E0`, `0x4B1060`, `0x4B0850`,
//!   `0x4CBDA0`).
//! - **The pause** ([`pause`], `UI_Pause`, `0x4C2170`): BACK at its root
//!   resumes as START does, with the scroller's BACK; START plays nothing,
//!   opening it (`0x606730` pushes `UI_Pause.fng` with no sound) or closing
//!   it from any of its pages (`0x4C2170`, `0x4A7D60`, `0x4A8010`, the
//!   tuning screens). The one START sample in the image is the splash's
//!   (`0x4C55B5`).
//! - **The widget menus** ([`widget_menu`], `0x556020`): the options pages
//!   of the pause and the main menu, a row a widget (`0x791948` a slider's
//!   class, `0x791B28` a toggle's); and the tuning sliders
//!   ([`tuning_sliders`], `0x5650C0`), whose widget menu is silenced
//!   (`+0x149` 0, `0x55ACDD`) for sounds of its own.
//! - **Quick Race** ([`quick_race_select`], [`quick_race_options`]): the
//!   track (`0x4EFA10`) and car (`0x4FC1F0`) screens play SELECT and BACK
//!   only, the car's step heard as the platform turns it (`0x4D82D0`); the
//!   options (`0x4EF620`) a widget menu of toggles; the modes (`0x4B2B30`)
//!   the icon scroller.
//! - **A part's Yes** ([`part_yes`]): the shops ask before an install,
//!   the browser's Accept SELECT as the question opens (`0x566753`); the
//!   Yes plays the dialog's SELECT and then the browser's INSTALL, which
//!   the Body shop's and the performance parts' browsers leave out of a
//!   career purchase.

use crate::fe_sounds::{Action, Control};

/// A front end sound a screen asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sound {
    /// A menu action on a control (`0x50D150`, `fe_sounds::sample`).
    Menu(Action, Control),
    /// A bare id (`0x50D180`, `fe_sounds::id`).
    Id(i32),
}

impl Sound {
    /// Into the frame's two lists, menu actions and bare ids, as `main.rs`
    /// keeps them.
    pub fn push(self, menu: &mut Vec<(Action, Control)>, ids: &mut Vec<i32>) {
        match self {
            Sound::Menu(action, control) => menu.push((action, control)),
            Sound::Id(id) => ids.push(id),
        }
    }
}

/// When a page's input-ready (`0x35F8620B`) comes after it is built: its
/// package's Event Handler `CALL` sends it at 180 ms.
pub const READY_MS: f32 = 180.0;

/// The bare id the race prompt, the status screen and the SMS screens play
/// at their input-ready (the common bank's).
pub const READY_ID: i32 = 0xF;

/// A page's input-ready, once after [`READY_MS`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Ready {
    fired: bool,
}

impl Ready {
    /// Whether the input-ready comes now, `since_built_ms` after the page
    /// was built: once.
    pub fn due(&mut self, since_built_ms: f32) -> bool {
        if !self.fired && since_built_ms >= READY_MS {
            self.fired = true;
            true
        } else {
            false
        }
    }

    /// The page built again: its input-ready to come.
    pub fn rebuilt(&mut self) {
        self.fired = false;
    }

    /// Whether the input-ready has come: an engage dialog's focus is set.
    pub fn came(&self) -> bool {
        self.fired
    }
}

/// Whether a press reaches an engage dialog's handler (`0x499C00` the
/// race's, `0x499690` the shop door's, `0x498F00` the event's). Each sets
/// its focus only at its input-ready ([`READY_MS`]: `0x35F8620B`,
/// `0x52CEA0`). Before it no object is focused, and the pads' update
/// (`0x54D4B0`) hands a press to the package's own responses (`+0x5C`).
/// Those hold only `PAD_ACCEPT` (the shop's sent on as `ACCEPT_BUTTON`),
/// `PAD_BACK` and the triggers. The handlers act on none of them but BACK
/// (`0x911AB364`: the race's and the event's decline, the door's leave);
/// accept is the focused button's `0x0C407210`, and LEFT and RIGHT are the
/// buttons' own responses. So until the input-ready only BACK is taken. A
/// press is an edge (`0x504FA0`), so a button held from before the dialog
/// opened is none.
pub fn reaches(press: Press, ready: bool) -> bool {
    ready || press == Press::Back
}

/// What reached a screen's handler.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    /// The input-ready `0x35F8620B`.
    Ready,
    Left,
    Right,
    Up,
    Down,
    /// `0x0C407210` (or the raw `0x406415E3` where the handler takes it).
    Accept,
    /// `0x911AB364`.
    Back,
    /// The left trigger `0x5073EF13`.
    Previous,
    /// The right trigger `0xD9FEEC59`.
    Next,
    /// `PAD_START`, `0xB5AF2461`.
    Start,
    /// `PAD_BUTTON1`, `0xC519BFC0`: a tuning slider back at rest.
    Reset,
    /// `PAD_BUTTON4`, `0xC519BFC3`: a tuning page's tip.
    Tip,
}

/// The engage dialogs' handlers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Engage {
    /// `UI_EngageRaceDialog`, `0x499C00`.
    Race,
    /// `UI_EngageShopDialog`, `0x499690`, at a shop's door.
    Shop,
    /// The same handler with a task held and failed (`0x501690`,
    /// `0x85B940`): its retry.
    FailedTask,
    /// `UI_EngageEventDialog`, `0x498F00`.
    Event,
}

/// An engage dialog's sound for `press`, Accept focused before it or not
/// (Decline or Cancel the other). The dialogs' control `+0x30` is 0.
///
/// - Race (`0x499C00`): the input-ready 0xF; LEFT and RIGHT play only when
///   the focus moves; Accept and Back none.
/// - Shop (`0x499690`): the input-ready BACK's sample (`0x51DE60(pkg,
///   10)`); LEFT and RIGHT on every press; Cancel's Accept BACK, Accept's
///   none (the shop entered, `0x499640`); Back none.
/// - FailedTask: the same, but either Accept and Back play BACK
///   (`0x5150D0` the retry, `0x501640` the cancel).
/// - Event (`0x498F00`): no input-ready sound; LEFT and RIGHT only when the
///   focus moves; Accept SELECT, Cancel's BACK; Back none.
pub fn engage(kind: Engage, press: Press, accept_focused: bool) -> Option<Sound> {
    let menu = |action| Some(Sound::Menu(action, Control::Generic));
    match (kind, press) {
        (Engage::Race, Press::Ready) => Some(Sound::Id(READY_ID)),
        (Engage::Shop | Engage::FailedTask, Press::Ready) => menu(Action::Back),
        (Engage::Race | Engage::Event, Press::Left) if !accept_focused => menu(Action::Left),
        (Engage::Race | Engage::Event, Press::Right) if accept_focused => menu(Action::Right),
        (Engage::Shop | Engage::FailedTask, Press::Left) => menu(Action::Left),
        (Engage::Shop | Engage::FailedTask, Press::Right) => menu(Action::Right),
        (Engage::Shop, Press::Accept) if !accept_focused => menu(Action::Back),
        (Engage::FailedTask, Press::Accept | Press::Back) => menu(Action::Back),
        (Engage::Event, Press::Accept) => menu(if accept_focused {
            Action::Select
        } else {
            Action::Back
        }),
        _ => None,
    }
}

/// The generic dialog's sound (`0x54C050`): `buttons` its count (`+0x380`),
/// `back` whether it takes BACK (`+0x384`). Accept on any button SELECT;
/// Back BACK; LEFT and RIGHT with two buttons, UP and DOWN with three, on
/// every press (the package moves the focus); nothing as it comes up.
pub fn dialog(press: Press, buttons: usize, back: bool) -> Option<Sound> {
    let action = match press {
        Press::Accept if buttons > 0 => Action::Select,
        Press::Back if back => Action::Back,
        Press::Left if buttons == 2 => Action::Left,
        Press::Right if buttons == 2 => Action::Right,
        Press::Up if buttons == 3 => Action::Up,
        Press::Down if buttons == 3 => Action::Down,
        _ => return None,
    };
    Some(Sound::Menu(action, Control::Generic))
}

/// The icon scroller's sound (`0x543D40`): `horizontal` its `+0x79`,
/// `at_first` and `at_last` the selection before the press, `locked` the
/// selected row's padlock (`+0x22`).
///
/// UP on a vertical list plays UP even at its first row, which it does not
/// leave; DOWN plays only short of the last; LEFT and RIGHT on a row only
/// short of its ends (a wrap plays none). Accept SELECT, a locked row's
/// WRONG; Back BACK.
pub fn icon_scroller(
    press: Press,
    horizontal: bool,
    at_first: bool,
    at_last: bool,
    locked: bool,
) -> Option<Sound> {
    let action = match press {
        Press::Up if !horizontal => Action::Up,
        Press::Down if !horizontal && !at_last => Action::Down,
        Press::Left if horizontal && !at_first => Action::Left,
        Press::Right if horizontal && !at_last => Action::Right,
        Press::Accept if locked => Action::Wrong,
        Press::Accept => Action::Select,
        Press::Back => Action::Back,
        _ => return None,
    };
    Some(Sound::Menu(action, Control::IconScroller))
}

/// The port's pages the original builds over the icon scroller
/// (`0x552330` into `0x543A90` and `0x543840`, `Menu::holds_at_ends`'s
/// icon screens): the pause's root and a race's (`UI_Pause`), the pause's
/// Options, Jump to Garage, the crib and View Rewards, the shops' category
/// and row screens and the tuning's Mode Select, MAIN and Tune Settings.
/// Every one is horizontal: `0x543840` sets the scroller's `+0x2D` (the
/// screen's `+0x79`) to 1 (`0x5438A6`) and none of their constructors
/// writes it, so the handler (`0x543D40`) steps on LEFT and RIGHT and
/// returns from UP and DOWN untouched (`0x543EF1`, `0x543F4B`): no move
/// and no sound. Where the port draws one as a list (the tuning's three,
/// a race's pause, an icon screen whose icons were not read) its input is
/// still the scroller's.
pub const ICON_SCROLLERS: [crate::pause_menu::Page; 23] = {
    use crate::pause_menu::Page;
    [
        Page::Root,
        Page::RaceMenu,
        Page::Options,
        Page::Garage,
        Page::Crib,
        Page::RewardOptions,
        Page::RewardGallery,
        Page::RewardSponsors,
        Page::Performance,
        Page::PerfPackage,
        Page::RimBrands,
        Page::GraphicsShop,
        Page::PaintAreas,
        Page::VinylLayers,
        Page::DecalZones,
        Page::Specialties,
        Page::Neon,
        Page::TrunkAudio,
        Page::TrunkSlots,
        Page::UniqueChoice,
        Page::TuneModes,
        Page::TuneMain,
        Page::TuneCategories,
    ]
};

/// Whether `page` is one of the original's horizontal icon scrollers
/// ([`ICON_SCROLLERS`]): LEFT and RIGHT step it, UP and DOWN do nothing,
/// and its moves play the scroller's LEFT and RIGHT on its control
/// (ICONSCROLLER, `0x552330`'s `+0x30` 9) only short of an end
/// ([`icon_scroller`] with `horizontal`).
pub fn icon_scroller_page(page: crate::pause_menu::Page) -> bool {
    ICON_SCROLLERS.contains(&page)
}

/// The car lot's LEFT and RIGHT (`UI_CareerCarLot`, handler `0x4ED9E0`,
/// both to `0x4AFFA0`): a step to the car before or after, none past the
/// first or the last (held), LEFT or RIGHT on the screen's control
/// (`0x50D150(pkg, 4/5, +0x30)` at `0x4B006B`), CARLOT (`mov [esi+0x30],
/// 12` at `0x4F9A59`), only when it `moved`: the common bank's samples, the
/// same as the menus'.
pub fn car_lot(press: Press, moved: bool) -> Option<Sound> {
    let action = match press {
        Press::Left if moved => Action::Left,
        Press::Right if moved => Action::Right,
        _ => return None,
    };
    Some(Sound::Menu(action, Control::CarLot))
}

/// The dyno's run (`UI_PerformanceDyno_Chart`, `0x54A800`, and `_Results`,
/// `0x53D510`): neither handler takes PAD_UP or PAD_DOWN, nor calls a
/// sound entry (Accept and BACK run the screen's script and its next
/// screen), so the run's rows are not stepped and every press is silent.
pub fn dyno_run(_press: Press) -> Option<Sound> {
    None
}

/// The status screen's sound (`0x4B1F20`): the input-ready 0xF; Accept
/// SELECT and Back BACK unless the clock still reads the Master's stamp
/// (`fresh`, `+0x100`); LEFT and RIGHT on the pages and UP and DOWN on the
/// Career page's rows on the scroll bar's control, only when they `moved`
/// (`0x4B1E60`, `0x4B1A50`).
pub fn status(press: Press, moved: bool, fresh: bool) -> Option<Sound> {
    let scroll = |action| moved.then_some(Sound::Menu(action, Control::Scrollbar));
    match press {
        Press::Ready => Some(Sound::Id(READY_ID)),
        Press::Accept if !fresh => Some(Sound::Menu(Action::Select, Control::Generic)),
        Press::Back if !fresh => Some(Sound::Menu(Action::Back, Control::Generic)),
        Press::Left => scroll(Action::Left),
        Press::Right => scroll(Action::Right),
        Press::Up => scroll(Action::Up),
        Press::Down => scroll(Action::Down),
        _ => None,
    }
}

/// Race Stats' sound (`0x4FBE20`): LEFT and RIGHT only when the racer
/// shown `moved` (`0x4F3DE0`), Back BACK (`0x51DE60(pkg, 10)`); Accept
/// nothing.
pub fn race_stats(press: Press, moved: bool) -> Option<Sound> {
    let action = match press {
        Press::Left if moved => Action::Left,
        Press::Right if moved => Action::Right,
        Press::Back => Action::Back,
        _ => return None,
    };
    Some(Sound::Menu(action, Control::Generic))
}

/// The World Map's sound (`0x4E08E0`): UP and DOWN step the legend with
/// the bare ids 2 and 3 when a row was selected (`0x4B1060`, the handler's
/// DOWN), none taking the first from none; LEFT and RIGHT through a row's
/// markers LEFT and RIGHT when the marker `moved` (`0x4B0850`); the
/// triggers the regions with 2 and 3 on every press (`0x4CBDA0`); Accept
/// SELECT, Back BACK.
pub fn world_map(press: Press, had_row: bool, moved: bool) -> Option<Sound> {
    let menu = |action| Some(Sound::Menu(action, Control::Generic));
    match press {
        Press::Up if had_row => Some(Sound::Id(2)),
        Press::Down if had_row => Some(Sound::Id(3)),
        Press::Previous => Some(Sound::Id(2)),
        Press::Next => Some(Sound::Id(3)),
        Press::Left if moved => menu(Action::Left),
        Press::Right if moved => menu(Action::Right),
        Press::Accept => menu(Action::Select),
        Press::Back => menu(Action::Back),
        _ => None,
    }
}

/// The pause's own sound at its root (`0x4C2170`): BACK resumes the game
/// as START does (both run the page's FORWARD and then `0x5F4240(1)`), and
/// the icon scroller under it (`0x543D40`, run first) plays BACK; START
/// plays nothing, the scroller taking no START. Its pages' moves and picks
/// are the scroller's ([`icon_scroller`]) and the widget menus'
/// ([`widget_menu`]).
pub fn pause(press: Press) -> Option<Sound> {
    match press {
        Press::Back => Some(Sound::Menu(Action::Back, Control::IconScroller)),
        _ => None,
    }
}

/// A widget menu's focused row (`0x556020`'s `+0x54`), as its class
/// answers LEFT and RIGHT (`+0x38`, `+0x3C`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Widget {
    /// A toggle (`0x50D500`, control TOGGLE): LEFT and RIGHT on every press.
    Toggle,
    /// A slider (`0x50D6F0`, control SLIDER), its value after the press at
    /// its least (`+0x80 == +0x7C`) or most (`+0x78`): LEFT none at the
    /// least, RIGHT none at the most, the step that reaches the end too.
    Slider { at_min: bool, at_max: bool },
    /// A button (`0x50D800`): no LEFT or RIGHT.
    Button,
}

/// Two settings' values the same (`pause_menu`'s own nearness).
const SAME: f32 = 1e-4;

/// A port setting's widget: a slider a slider, a toggle or a choice the
/// original's toggle; `value` the setting after the press.
pub fn setting_widget(kind: crate::pause_menu::Kind, value: f32) -> Widget {
    match kind {
        crate::pause_menu::Kind::Slider { min, max, .. } => Widget::Slider {
            at_min: value <= min + SAME,
            at_max: value >= max - SAME,
        },
        _ => Widget::Toggle,
    }
}

/// A widget menu's sound (`0x556020`, its sounds on, `+0x149`): UP and
/// DOWN on every press (the focus moved or not, `0x5390E0`); LEFT and
/// RIGHT the focused widget's ([`Widget`]); Accept SELECT and Back BACK on
/// the menu's control, GENERIC's samples.
pub fn widget_menu(press: Press, widget: Widget) -> Option<Sound> {
    let (action, control) = match (press, widget) {
        (Press::Up, _) => (Action::Up, Control::Scrollbar),
        (Press::Down, _) => (Action::Down, Control::Scrollbar),
        (Press::Left, Widget::Toggle) => (Action::Left, Control::Toggle),
        (Press::Right, Widget::Toggle) => (Action::Right, Control::Toggle),
        (Press::Left, Widget::Slider { at_min: false, .. }) => (Action::Left, Control::Slider),
        (Press::Right, Widget::Slider { at_max: false, .. }) => (Action::Right, Control::Slider),
        (Press::Accept, _) => (Action::Select, Control::Generic),
        (Press::Back, _) => (Action::Back, Control::Generic),
        _ => return None,
    };
    Some(Sound::Menu(action, control))
}

/// The tuning sliders' sound (`UI_PerformanceTuning_Sliders` and
/// `_Drivetrain`, `0x5650C0`), its widget menu silent: the bare ids, on
/// every press, LEFT 9 and RIGHT 8 (the slider's samples the other way
/// round from the table's), UP 0 and DOWN 1; `PAD_BUTTON1`'s rest 0xB;
/// `PAD_BUTTON4`'s tip SUMMONHELP (`0x51DE60(pkg, 2)`) and Back BACK
/// (`0x51DE60(pkg, 10)`); Accept and START none. The graph's and the
/// nitrous's handler (`0x5654D0`) plays nothing at all.
pub fn tuning_sliders(press: Press) -> Option<Sound> {
    Some(match press {
        Press::Left => Sound::Id(9),
        Press::Right => Sound::Id(8),
        Press::Up => Sound::Id(0),
        Press::Down => Sound::Id(1),
        Press::Reset => Sound::Id(0xB),
        Press::Tip => Sound::Menu(Action::SummonHelp, Control::Generic),
        Press::Back => Sound::Menu(Action::Back, Control::Generic),
        _ => return None,
    })
}

/// The performance parts' UP and DOWN (`UI_BuyPerformanceParts`,
/// `0x569EE0`), its widget menu silent (`+0x149` cleared at `0x569DEE`)
/// and stepping by `0x5390E0`, which holds at the ends: on every press, UP
/// the bare `0x838082` (read at `0x56A128`, `0x458520` at `0x56A13F`), the
/// table's UP on GENERIC, and DOWN `0x51DE60(pkg, 7)` (`0x56A1FC`).
pub fn perf_parts(press: Press) -> Option<Sound> {
    match press {
        Press::Up => Some(Sound::Menu(Action::Up, Control::Generic)),
        Press::Down => Some(Sound::Menu(Action::Down, Control::Generic)),
        _ => None,
    }
}

/// The performance shop's brand screen (`UI_PerformanceBrandSelect`,
/// `0x5532B0` over the widget menu `0x552780`, its sounds left on; handler
/// `0x55C930`), `live` the focused row's widget's `+0x28`
/// (`car_upgrades::BrandRow::active`). Each row is `0x521E30`'s widget
/// (vtable `0x79B6A0`): its control TOGGLE (slot 15, `0x408CD0`) and its
/// filter the toggle's (slot 14, `0x50D500`). UP and DOWN the widget
/// menu's, control 7 every press; LEFT and RIGHT on a live row TOGGLE's on
/// every press (`0x556020` hands them to the widget's `0x521E90`, which
/// wraps), none on another; Accept, Continue, SELECT on the menu's control
/// when the row is live or none is focused (`0x556020` on `0x0C407210`),
/// and nothing of the purchase after it (`0xE1FDE1D1`: `0x521EF0`,
/// `0x54FE50`, `0x521340`, `0x521B00`, `0x5213D0` reach no sound entry).
/// BACK the same block as Accept's in `0x556020`: on a live row (or none
/// focused) the widget's `+4` (`0x521E90`, which takes LEFT and RIGHT
/// alone), `0x50DAE0` storing the message at `+0x138`, and BACK on the
/// menu's control; the package's `PkgR` passes it on and `0x55C930` takes
/// no PAD_BACK, so nothing reads it: the screen stays, BACK heard.
pub fn brand_screen(press: Press, live: bool) -> Option<Sound> {
    match press {
        Press::Up | Press::Down => widget_menu(press, Widget::Button),
        Press::Left | Press::Right | Press::Accept | Press::Back if live => {
            widget_menu(press, Widget::Toggle)
        }
        _ => None,
    }
}

/// The decals for one position (`UI_DecalsOverlay`, `0x56B960`): UP and
/// DOWN step by `0x560100`, which calls no sound entry, and Accept asks
/// its question (`0x558790` or `0x558430`, then `0x55DDA0`) with no sound
/// of its own, the dialog's Yes playing SELECT; Back to the zones is the
/// page's BACK.
pub fn decals(press: Press) -> Option<Sound> {
    match press {
        Press::Back => Some(Sound::Menu(Action::Back, Control::Generic)),
        _ => None,
    }
}

/// Quick Race's track screen (`UI_QRTrackSelect`, `0x4EFA10`) and car
/// screen (`UI_QRCarSelect`, `0x4FC1F0`): Accept SELECT (`0x50D180(4)`, the
/// track's at `0x4EFA7E` before its lock is read, the car's in every
/// branch, or `0x50D150(pkg, 8)`), Back BACK (`0x50D180(5)`, the track's at
/// `0x4EFD08`, the car's at `0x4FC64C` and its other branches). LEFT and
/// RIGHT play nothing at the press (the track's `0x4E3270`, the car's
/// `0x4E2590`), nor do the car's triggers (`0x4EED10`): a new car is heard
/// as GarageMain's platform turns it round, CarSel's LEFT or RIGHT
/// (`0x4D82D0`, `0x51DE30(5 or 4, 0x17)`), the showroom's in the port.
pub fn quick_race_select(press: Press) -> Option<Sound> {
    match press {
        Press::Accept => Some(Sound::Menu(Action::Select, Control::Generic)),
        Press::Back => Some(Sound::Menu(Action::Back, Control::Generic)),
        _ => None,
    }
}

/// Quick Race's options (`UI_QRModeOptions`, `0x4EF620`): a widget menu
/// ([`widget_menu`]) whose every row off line is a toggle (`0x4E2C70`'s
/// builders, filter `0x50D500`, control TOGGLE); a row made inactive (the
/// laps under Lap KO, the constructor's last argument) answers no LEFT or
/// RIGHT.
pub fn quick_race_options(press: Press, active: bool) -> Option<Sound> {
    widget_menu(
        press,
        if active {
            Widget::Toggle
        } else {
            Widget::Button
        },
    )
}

/// Which browser asked a part's question, for its Yes ([`part_yes`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Browser {
    /// `UI_GenericParts_Browser` (`0x566490`), the Body shop's parts.
    BodyParts,
    /// `UI_BuyPerformanceParts` (`0x569EE0`), one performance part.
    PerformanceParts,
    /// Every other part's question: the performance packages
    /// (`0x5501E0`, `0x5212D0` by category, bought or not), the ICE and
    /// neon overlays (`0x568D30`, `0x56A300`) and the HUD (`0x563D00`),
    /// INSTALL on both Yes messages.
    Other,
}

/// `0x521280`, a part's INSTALL by its database slot (`+4`): an exhaust
/// tip's (16) its own, and with a neon's (54) the bare 0x54 beside the
/// generic one.
pub fn install_by_slot(slot: u8) -> (Control, Option<i32>) {
    match slot {
        16 => (Control::Exhaust, None),
        54 => (Control::Generic, Some(0x54)),
        _ => (Control::Generic, None),
    }
}

/// A part's question answered Yes, `price` what it cost: the generic
/// dialog's SELECT (`0x54C213`), then the browser's answer to its Yes
/// message. A part owned or free sends `0x51123592`, INSTALL on `install`
/// (`0x521280` by the part's kind, `0x521510`, `0x5212D0`); a career
/// purchase sends `0x9F00F07`, which the Body shop's browser
/// (`0x56652B`: bought and fitted) and the performance parts'
/// (`0x569F42`) answer with no INSTALL. The Body shop's browser then goes
/// back to its slots with the bare BACK either way (`0x55EF80`).
pub fn part_yes(browser: Browser, install: Control, price: u32) -> Vec<(Action, Control)> {
    let mut sounds = vec![(Action::Select, Control::Generic)];
    let bought = price > 0 && browser != Browser::Other;
    if !bought {
        sounds.push((Action::Install, install));
    }
    if browser == Browser::BodyParts {
        sounds.push((Action::Back, Control::Generic));
    }
    sounds
}

/// A rim's question answered Yes: the dialog's SELECT (`0x54C213`), then
/// the rims browser's answer (`UI_Rims_Browser`, `0x567A50`). Owned or free
/// (`0x51123592`) or a career purchase (`0x9F00F07`), the rim goes on both
/// axles (`0x631D20` on slots 0x1D and 0x1E) with no INSTALL, and the
/// browser goes back to its brands with the bare BACK (`0x55FCE0`,
/// `0x458520(5)` at `0x55FCEF`). The brands' stock row
/// (`UI_ChooseRimBrand`, `0x55F080` on `0xD05FC3A3`) fits the stock rims
/// with no sound of its own.
pub fn rim_yes(stock: bool) -> Vec<Sound> {
    let mut sounds = vec![Sound::Menu(Action::Select, Control::Generic)];
    if !stock {
        sounds.push(Sound::Id(5));
    }
    sounds
}

/// The paint screen's swatch grid (`UI_Paint`, `0x563410`, its grid up,
/// `+0x188`): the D-pad on every press, before the cursor moves
/// (`0x55D2D0`); LEFT and RIGHT on PAINT_TYPE's column (`0x50D150(pkg,
/// 4/5, 0xB)` at `0x5639F6`, the samples 41 and 42), UP and DOWN on the
/// screen's control, PAINT (`+0x30` 10, `0x56AFA8`; 39 and 40); Accept
/// SELECT on PAINT as it asks (`0x563715`). BACK plays nothing: the grid
/// goes back to the areas through `0x55CE90(1)`, which calls no sound
/// entry, and the icon scroller under it (`0x543D40`) is not run while the
/// grid is up. The vinyl colours' grid is the same screen.
pub fn paint_grid(press: Press) -> Option<Sound> {
    let (action, control) = match press {
        Press::Left => (Action::Left, Control::PaintType),
        Press::Right => (Action::Right, Control::PaintType),
        Press::Up => (Action::Up, Control::Paint),
        Press::Down => (Action::Down, Control::Paint),
        Press::Accept => (Action::Select, Control::Paint),
        _ => return None,
    };
    Some(Sound::Menu(action, control))
}

/// The garage car's hood in the front end (`0x61F820`, part 0, the sound
/// mode 1): the bare 0x51 as it opens (`0x61F856`), 0x4D as it shuts
/// (`0x61F86B`). The paint screen opens it entering the Engine area's
/// swatches (`0x55CC50`, `0x4C1860(0, 1)` at `0x55CCF2`) and shuts it
/// leaving them (`0x55CE90`, at `0x55CED6`); the neon overlay opens it on
/// the engine's neon (`0x5534F0`, `0x50F290` on category 0x9B) and shuts
/// it as it closes (`0x56A300`).
pub const HOOD_OPENS: i32 = 0x51;
pub const HOOD_SHUTS: i32 = 0x4D;

/// The hood's sound as the screens' wish for it open goes from `was` to
/// `now`.
pub fn hood(was: bool, now: bool) -> Option<Sound> {
    match (was, now) {
        (false, true) => Some(Sound::Id(HOOD_OPENS)),
        (true, false) => Some(Sound::Id(HOOD_SHUTS)),
        _ => None,
    }
}

/// The neon overlay's list (`UI_NeonPartsOverlay`, `0x56A300`'s
/// `0x55CAC0`): the row steps first (`0x5437C0` at `0x55CAEA` and
/// `0x55CB29`, holding at the ends), and then UP plays (the table's UP,
/// `0x458520` at `0x55CB18`) unless the row it is on, `row` of `rows`, is
/// the first, and DOWN (`0x50D150(pkg, 7, +0x30)` at `0x55CB43`) unless it
/// is the last: a step onto an end is silent. The other lists play before
/// the step (the rims browser's `0x55F740`).
pub fn neon_list(press: Press, row: usize, rows: usize) -> Option<Sound> {
    let action = match press {
        Press::Up if row > 0 => Action::Up,
        Press::Down if row + 1 < rows => Action::Down,
        _ => return None,
    };
    Some(Sound::Menu(action, Control::Generic))
}

/// GarageMain's view moves with their turn (`0x4C1D40`, its third
/// argument set, at `0x4C1DB1`): ROTATION_LARGE on the next of its three
/// rotation controls (`+0x224`: ROTATION1, 2 and 3, `0x4EA900`), in turn
/// (`+0x230`, from the first as GarageMain is built), the samples 63, 64
/// and 65. The paint grid's opening asks for one (`0x55CE00`,
/// `0x4C2100(.., 1)`) and so does a part list's (`0x55EDD0`,
/// `0x50E580`); every other view move turns in silence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rotation {
    next: usize,
}

impl Rotation {
    /// The turn's sound, the next control's.
    pub fn turn(&mut self) -> Sound {
        const CONTROLS: [Control; 3] = [Control::Rotation1, Control::Rotation2, Control::Rotation3];
        let control = CONTROLS[self.next % 3];
        self.next = (self.next + 1) % 3;
        Sound::Menu(Action::RotationLarge, control)
    }
}

/// GarageMain's turntable motor (`0x4D82D0`): asked to start as the
/// turntable's angle (`+0x274`, the pad's turn or a view's) moves
/// (`0x458520(0x49)` at `0x4D8C15`) and to stop the first update it holds
/// still (`0x458560(0x49)` at `0x4D8C4E`), once each (`+0x16C`, `+0x16D`).
/// `0x458520` hands an id from 0x17 on to the front end's sound object less
/// 0x17 (`0x458550`), so the motor is that object's id 50, the one it plays
/// as a loop of its own ([`Turntable`]).
pub const TURNTABLE: i32 = 0x49;

/// The motor's id in the front end's bank: 0x49 less the common bank's 23
/// (`0x469585`: `id + 0x17 == 0x49`).
pub const TURNTABLE_ID: i32 = TURNTABLE - 0x17;

/// `PlayFrontEndSample_loop` (`UG2_FE_AEMS.csi`, the front end's bank's
/// second event): the loop `0x469520` makes for id 50 (on `0x82C590`, the
/// one-shots' `PlayFrontEndSample` being `0x82C660`).
pub const TURNTABLE_EVENT: u16 = 0x5ABC;

/// The loop's level: SFXObj_FEHUD's channel 6, which `0x4793D0` reads
/// for it (`0x479473`), 3,085 in all four mix maps, where a one-shot takes
/// channel 1's 6,157 (`0x46957A`). The port plays the one-shots at 0x7FFF
/// under the effects' volume (`fe_sounds`), so the motor is that over the
/// same ratio, about 6 dB under a menu's sound.
pub const MOTOR_LEVEL: i32 = 16_418;

/// `0x4793D0`'s stop: the loop let go (`0x735550`, the port's `Kill`)
/// once 100 ms (`0x784258`, `0x43E5C0`'s milliseconds) have passed since
/// the stop was asked (`0x469490`: `+0xEC` 0 at `+0xE8`'s time) with no
/// start since (`0x469632`: `+0xEC` back to -1, the loop kept).
pub const MOTOR_HOLD: f32 = 0.1;

/// The loop's record (`+4` to `+0x10`): its id, its level, its pitch and
/// 0. Made at 0, 0 (`0x4695E1`), then each update's.
pub fn motor_record(level: i32, pitch: i32) -> [i32; 4] {
    [TURNTABLE_ID, level, pitch, 0]
}

/// `0x4793D0`'s pitch: the average of the turn's last five rates
/// (`0x82C6E8`, made for five by `0x579F20(5)`) through the fader at
/// `0x7EFFFC`, 3,000 at 0 to 3,500 at 1 (`0x4599E0`, held to its ends),
/// truncated and held to 0..0x1FFF (`0x4794BC`).
pub fn motor_pitch(average: f32) -> i32 {
    let ratio = if average > 0.0 { average.min(1.0) } else { 0.0 };
    ((3_000.0 + 500.0 * ratio) as i32).clamp(0, 0x1FFF)
}

/// The motor's command for the front end's bus.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Motor {
    /// The loop made on [`TURNTABLE_EVENT`] with [`motor_record`]`(0, 0)`
    /// (`0x469520` on id 50, its average of rates set to 0 by `0x576A10`).
    Start,
    /// The loop's record this update (`0x4793D0`, pushed by `0x735580`).
    Update([i32; 4]),
    /// The loop let go (`0x735550`).
    Kill,
}

/// The turntable's last angle, the motor's latch and the front end's
/// sound object's loop (`+0x10`), its stop's time (`+0xEC`, `+0xE8`) and
/// the turn's rates.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Turntable {
    last: Option<f32>,
    /// `+0x16C`: the start asked since the angle last held.
    running: bool,
    /// The loop lives (`+0x10`).
    looping: bool,
    /// Seconds since its stop was asked; `None` while it plays on.
    stopping: Option<f32>,
    /// `0x7EC858`: the turn's rate as `+0x248` reads it, the last update
    /// that moved the angle.
    rate: f32,
    /// `0x82C6E8`'s five, and the next to replace.
    rates: [f32; 5],
    next: usize,
}

impl Turntable {
    /// The update's commands for the turntable at `angle` (radians) and
    /// the player's turn of it, `turn_rate` radians a second, `dt` seconds
    /// after the last: GarageMain's asks (`0x4D82D0`), then the sound
    /// object's update (`0x4793D0`). A start comes before its first record.
    ///
    /// `+0x248` is the turn in degrees a 60th of a second (`0x4D82D0`:
    /// `+0x274 += dt x 60 x +0x248`), 0 through a view's move (`0x4A5BD0`),
    /// the PC's mouse x 0.5 (`0x784260`) while it drags; the port's right
    /// stick turns at its own rate, carried into those units. The angle
    /// counts as held within 1e-6 (the original asks exact equality).
    pub fn update(&mut self, angle: f32, turn_rate: f32, dt: f32) -> [Option<Motor>; 2] {
        let mut out = [None, None];
        if let Some(elapsed) = self.stopping.as_mut() {
            *elapsed += dt.max(0.0);
        }
        let moved = self.last.is_some_and(|last| (angle - last).abs() > 1e-6);
        self.last = Some(angle);
        if moved {
            if !self.running {
                self.running = true;
                // `0x469520` on id 50: the loop made if there is none,
                // playing on either way.
                if !self.looping {
                    self.looping = true;
                    self.rates = [0.0; 5];
                    self.next = 0;
                    out[0] = Some(Motor::Start);
                }
                self.stopping = None;
            }
            self.rate = (turn_rate.to_degrees() / 60.0).abs();
        } else if self.running {
            self.running = false;
            // `0x469490`: the stop asked once, its time kept.
            if self.looping && self.stopping.is_none() {
                self.stopping = Some(0.0);
            }
        }
        if self.looping {
            match self.stopping {
                None => {
                    self.rates[self.next] = self.rate;
                    self.next = (self.next + 1) % self.rates.len();
                    let average = self.rates.iter().sum::<f32>() * (1.0 / 5.0);
                    out[1] = Some(Motor::Update(motor_record(
                        MOTOR_LEVEL,
                        motor_pitch(average),
                    )));
                }
                Some(elapsed) if elapsed >= MOTOR_HOLD => {
                    self.looping = false;
                    self.stopping = None;
                    out[1] = Some(Motor::Kill);
                }
                Some(_) => {}
            }
        }
        out
    }

    /// The garage left: the loop let go if it lives, the angle forgotten.
    pub fn leave(&mut self) -> Option<Motor> {
        self.last = None;
        self.running = false;
        self.stopping = None;
        std::mem::take(&mut self.looping).then_some(Motor::Kill)
    }
}

/// Whether a runtime page is a widget menu (`0x556020`), the options'
/// pages: a page of settings.
pub fn widget_page(entries: &[crate::pause_menu::Entry]) -> bool {
    entries
        .iter()
        .any(|entry| matches!(entry, crate::pause_menu::Entry::Setting(_)))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every screen these rules are for hears its input-ready at 180 ms:
    /// its Event Handler's `CALL` (`0x47FF4E7C`).
    #[test]
    fn every_input_ready_comes_at_180_ms() {
        use crate::feng::rest_check::package;
        let mut read = 0;
        for (bundle, name) in [
            ("GLOBAL/InGameCommon.bun", "UI_EngageRaceDialog.fng"),
            ("GLOBAL/InGameCommon.bun", "UI_EngageShopDialog.fng"),
            ("GLOBAL/InGameCommon.bun", "UI_EngageEventDialog.fng"),
            ("GLOBAL/GLOBALB.BUN", "UI_Status_Master.fng"),
        ] {
            let Some(package) = package(bundle, name) else {
                continue;
            };
            let ready: Vec<(u32, u32, u32)> = package
                .objects
                .iter()
                .flat_map(|object| {
                    object.scripts.iter().flat_map(move |script| {
                        script
                            .events
                            .iter()
                            .filter(|event| event.message == 0x35F8_620B)
                            .map(move |event| (object.hash, script.id, event.time))
                    })
                })
                .collect();
            let call = crate::feng::feng_hash("CALL");
            assert_eq!(ready, vec![(0x47FF_4E7C, call, READY_MS as u32)], "{name}");
            read += 1;
        }
        // The game's data present: every package read.
        if package("GLOBAL/InGameCommon.bun", "UI_EngageRaceDialog.fng").is_some() {
            assert_eq!(read, 4);
        }
    }

    /// The engage dialogs' own responses, which take a press before the
    /// focus is set: BACK in each, beside it only `PAD_ACCEPT` and the
    /// triggers, which their handlers ignore; no move, no accept
    /// (`0x0C407210`).
    #[test]
    fn an_engage_dialogs_own_responses_are_accept_and_back() {
        use crate::feng::rest_check::package;
        for name in [
            "UI_EngageRaceDialog.fng",
            "UI_EngageShopDialog.fng",
            "UI_EngageEventDialog.fng",
        ] {
            let Some(package) = package("GLOBAL/InGameCommon.bun", name) else {
                continue;
            };
            let messages: Vec<u32> = package.responses.iter().map(|r| r.message).collect();
            assert!(messages.contains(&0x911A_B364), "{name}: {messages:X?}");
            assert!(
                messages
                    .iter()
                    .all(|m| [0x911A_B364u32, 0x4064_15E3, 0x5073_EF13, 0xD9FE_EC59].contains(m)),
                "{name}: {messages:X?}"
            );
        }
    }

    /// Before the input-ready only BACK reaches the handler; after it,
    /// every press.
    #[test]
    fn before_the_input_ready_only_back_is_taken() {
        let mut ready = Ready::default();
        assert!(!ready.came());
        for press in [
            Press::Accept,
            Press::Left,
            Press::Right,
            Press::Up,
            Press::Down,
        ] {
            assert!(!reaches(press, ready.came()), "{press:?}");
        }
        assert!(reaches(Press::Back, ready.came()));
        assert!(ready.due(180.0));
        assert!(ready.came());
        assert!(reaches(Press::Accept, ready.came()));
        assert!(reaches(Press::Right, ready.came()));
        ready.rebuilt();
        assert!(!ready.came());
    }

    /// The input-ready once a page, again after it is built again.
    #[test]
    fn the_input_ready_comes_once_a_page() {
        let mut ready = Ready::default();
        assert!(!ready.due(179.9));
        assert!(ready.due(180.0));
        assert!(!ready.due(500.0));
        ready.rebuilt();
        assert!(!ready.due(10.0));
        assert!(ready.due(200.0));
    }

    /// The three engage dialogs: the race prompt's 0xF and its quiet
    /// answers, the shop door's opening BACK and every move, the event's
    /// SELECT.
    #[test]
    fn the_engage_dialogs_play_their_handlers_sounds() {
        let menu = |action| Some(Sound::Menu(action, Control::Generic));
        // The race prompt opens on Decline.
        assert_eq!(
            engage(Engage::Race, Press::Ready, false),
            Some(Sound::Id(0xF))
        );
        assert_eq!(engage(Engage::Race, Press::Left, false), menu(Action::Left));
        assert_eq!(engage(Engage::Race, Press::Left, true), None);
        assert_eq!(
            engage(Engage::Race, Press::Right, true),
            menu(Action::Right)
        );
        assert_eq!(engage(Engage::Race, Press::Right, false), None);
        for focus in [false, true] {
            assert_eq!(engage(Engage::Race, Press::Accept, focus), None);
            assert_eq!(engage(Engage::Race, Press::Back, focus), None);
        }
        // The shop's door.
        assert_eq!(
            engage(Engage::Shop, Press::Ready, false),
            menu(Action::Back)
        );
        assert_eq!(engage(Engage::Shop, Press::Left, true), menu(Action::Left));
        assert_eq!(
            engage(Engage::Shop, Press::Right, false),
            menu(Action::Right)
        );
        assert_eq!(
            engage(Engage::Shop, Press::Accept, false),
            menu(Action::Back)
        );
        assert_eq!(engage(Engage::Shop, Press::Accept, true), None);
        assert_eq!(engage(Engage::Shop, Press::Back, false), None);
        // A failed task's retry.
        for focus in [false, true] {
            assert_eq!(
                engage(Engage::FailedTask, Press::Accept, focus),
                menu(Action::Back)
            );
            assert_eq!(
                engage(Engage::FailedTask, Press::Back, focus),
                menu(Action::Back)
            );
        }
        // A magazine's offer.
        assert_eq!(engage(Engage::Event, Press::Ready, false), None);
        assert_eq!(
            engage(Engage::Event, Press::Accept, true),
            menu(Action::Select)
        );
        assert_eq!(
            engage(Engage::Event, Press::Accept, false),
            menu(Action::Back)
        );
        assert_eq!(engage(Engage::Event, Press::Back, false), None);
        assert_eq!(engage(Engage::Event, Press::Left, true), None);
    }

    /// The question box, the icon scroller, the status screen, Race Stats
    /// and the World Map.
    #[test]
    fn the_screens_play_their_handlers_sounds() {
        let menu = |action| Some(Sound::Menu(action, Control::Generic));
        assert_eq!(dialog(Press::Ready, 2, true), None);
        assert_eq!(dialog(Press::Left, 2, true), menu(Action::Left));
        assert_eq!(dialog(Press::Left, 1, true), None);
        assert_eq!(dialog(Press::Up, 3, true), menu(Action::Up));
        assert_eq!(dialog(Press::Up, 2, true), None);
        assert_eq!(dialog(Press::Accept, 1, false), menu(Action::Select));
        assert_eq!(dialog(Press::Back, 2, false), None);
        assert_eq!(dialog(Press::Back, 2, true), menu(Action::Back));

        let scroller = |action| Some(Sound::Menu(action, Control::IconScroller));
        assert_eq!(
            icon_scroller(Press::Up, false, true, false, false),
            scroller(Action::Up)
        );
        assert_eq!(icon_scroller(Press::Down, false, false, true, false), None);
        assert_eq!(icon_scroller(Press::Left, true, true, false, false), None);
        assert_eq!(
            icon_scroller(Press::Right, true, false, false, false),
            scroller(Action::Right)
        );
        assert_eq!(icon_scroller(Press::Up, true, false, false, false), None);
        assert_eq!(
            icon_scroller(Press::Accept, true, false, false, true),
            scroller(Action::Wrong)
        );
        assert_eq!(
            icon_scroller(Press::Back, true, true, true, false),
            scroller(Action::Back)
        );

        assert_eq!(status(Press::Ready, false, true), Some(Sound::Id(0xF)));
        assert_eq!(status(Press::Accept, false, true), None);
        assert_eq!(status(Press::Back, false, false), menu(Action::Back));
        assert_eq!(status(Press::Left, false, false), None);
        assert_eq!(
            status(Press::Right, true, false),
            Some(Sound::Menu(Action::Right, Control::Scrollbar))
        );

        assert_eq!(race_stats(Press::Left, false), None);
        assert_eq!(race_stats(Press::Right, true), menu(Action::Right));
        assert_eq!(race_stats(Press::Accept, true), None);
        assert_eq!(race_stats(Press::Back, false), menu(Action::Back));

        assert_eq!(world_map(Press::Up, true, false), Some(Sound::Id(2)));
        assert_eq!(world_map(Press::Down, false, false), None);
        assert_eq!(world_map(Press::Next, false, false), Some(Sound::Id(3)));
        assert_eq!(world_map(Press::Left, true, false), None);
        assert_eq!(world_map(Press::Left, true, true), menu(Action::Left));
        // The bare ids are the common bank's LEFT and RIGHT samples.
        assert_eq!(
            crate::fe_sounds::id(2),
            crate::fe_sounds::sample(Action::Left, Control::Generic)
        );
        assert_eq!(
            crate::fe_sounds::id(3),
            crate::fe_sounds::sample(Action::Right, Control::Generic)
        );
    }

    /// The motor as the original runs it (run 0348's whine in the Body
    /// shop: the port played id 50 on the one-shots' event at full level
    /// and the patch's own pitch, and asked it to stop, which its program
    /// takes 2 s over, each turn another): the loop made as the angle
    /// moves, its record each update at channel 6's level and the turn's
    /// pitch, kept through a hold under 100 ms and let go after one.
    #[test]
    fn the_turntable_motor_is_the_originals_loop() {
        let dt = 0.04;
        let at = |pitch| Some(Motor::Update(motor_record(MOTOR_LEVEL, pitch)));
        let mut table = Turntable::default();
        assert_eq!(table.update(1.0, 0.0, dt), [None, None]);
        assert_eq!(table.update(1.0, 0.0, dt), [None, None]);
        // A view's move: the loop made at 0, then its record, the rate 0.
        assert_eq!(table.update(1.1, 0.0, dt), [Some(Motor::Start), at(3_000)]);
        assert_eq!(table.update(1.2, 0.0, dt), [None, at(3_000)]);
        // Held: the stop asked, the loop kept for 100 ms.
        assert_eq!(table.update(1.2, 0.0, dt), [None, None]);
        assert_eq!(table.update(1.2, 0.0, dt), [None, None]);
        // Moving again inside it: no second loop, the records go on.
        assert_eq!(table.update(1.3, 0.0, dt), [None, at(3_000)]);
        // Held past 100 ms: let go once.
        for _ in 0..3 {
            assert_eq!(table.update(1.3, 0.0, dt), [None, None]);
        }
        assert_eq!(table.update(1.3, 0.0, dt), [None, Some(Motor::Kill)]);
        assert_eq!(table.update(1.3, 0.0, dt), [None, None]);
        // The stick's full turn (1.6 rad/s, 1.53 degrees a 60th): the
        // average of five climbs to the fader's top.
        let mut angle = 1.3;
        let pitches: Vec<i32> = (0..6)
            .map(|step| {
                angle += 0.064;
                let [start, record] = table.update(angle, 1.6, dt);
                assert_eq!(start.is_some(), step == 0);
                match record {
                    Some(Motor::Update([50, MOTOR_LEVEL, pitch, 0])) => pitch,
                    other => panic!("{other:?}"),
                }
            })
            .collect();
        assert_eq!(pitches, [3_152, 3_305, 3_458, 3_500, 3_500, 3_500]);
        assert_eq!(table.leave(), Some(Motor::Kill));
        assert_eq!(table.leave(), None);
        assert_eq!(table.update(0.0, 0.0, dt), [None, None]);
        assert_eq!(motor_pitch(-1.0), 3_000);
        assert_eq!(motor_pitch(0.5), 3_250);
        assert_eq!(motor_pitch(7.0), 3_500);
    }

    /// The loop through the port's mixer and the original's bank: made at
    /// 0, then heard at its record, playing on while the records come, and
    /// gone the tick after it is let go, where the one-shots' event, asked
    /// to stop, sounds on for 2 s.
    #[test]
    fn the_turntable_loop_plays_until_let_go() {
        use crate::fe_sounds::{FRONT_END_BANK, FRONT_END_SLOT};
        use crate::sound_bank::{Bank, Command, Mixer, Payload, TICK_FRAMES};
        let Ok(bytes) = std::fs::read(format!("../nfsu2/SOUND/{FRONT_END_BANK}")) else {
            return;
        };
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: FRONT_END_SLOT,
            bank: Some(std::sync::Arc::new(Bank::parse("fe", bytes).unwrap())),
        });
        mixer.apply(Command::Start {
            handle: 1,
            slot: FRONT_END_SLOT,
            event: TURNTABLE_EVENT,
            payload: Payload::new(&motor_record(0, 0)),
        });
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        let mut peak = 0;
        // Five seconds of records.
        let ticks = 5 * crate::sound_bank::OUTPUT_RATE as usize / TICK_FRAMES;
        for _ in 0..ticks {
            mixer.apply(Command::Update {
                handle: 1,
                payload: Payload::new(&motor_record(MOTOR_LEVEL, 3_000)),
            });
            mixer.render(&mut out, 1.0);
            peak = peak.max(out.iter().map(|s| i32::from(*s).abs()).max().unwrap_or(0));
        }
        assert!(mixer.alive(1));
        assert!(peak > 500, "peak {peak}");
        mixer.apply(Command::Kill { handle: 1 });
        // Its last output carried away (no click), then silence.
        mixer.render(&mut out, 1.0);
        assert!(!mixer.alive(1));
        mixer.render(&mut out, 1.0);
        assert!(out.iter().all(|s| *s == 0));
    }

    /// The Car Specialties overlay's and the gauge sets' UP (`0x560920`,
    /// `0x55D660`, the same code): the bare `0x838082` by the screen's
    /// control (`mov ecx, [esi+0x30]`, `movsx eax, [ecx+0x838082]`), only
    /// short of the first row (`cmp eax, [edi+0xC]`, `je` past it). Both
    /// screens' control is the base screen's (`0x56C210` over `0x56BF70`
    /// over `0x551DE0`, which writes `ebx`, 0, at `0x551E2C`), not the icon
    /// scroller's 9, so the sample is the table's UP on GENERIC: the port's
    /// UP on a move. DOWN is `0x50D150(pkg, 7)`, past `0x4AEBC0`.
    #[test]
    fn the_ice_overlay_and_the_gauge_sets_up_is_the_generic_up() {
        assert_eq!(
            0x837FE0 + Action::Up as u32 * 27 + Control::Generic as u32,
            0x838082
        );
        assert_eq!(
            crate::fe_sounds::sample(Action::Up, Control::Generic),
            crate::fe_sounds::id(i32::from(crate::fe_sounds::table()[Action::Up as usize][0]))
        );
    }

    /// The icon scrollers are horizontal: `0x552330` builds its scroller at
    /// `+0x4C` (`lea ecx, [esi+0x4C]` before `0x543A90` at `0x552384`),
    /// whose base `0x543840` writes 1 (`mov eax, 1` at `0x543883`) to its
    /// `+0x2D` (`0x5438A6`), the screen's `+0x79`. The handler `0x543D40`
    /// leaves PAD_UP (`0x543EF1`) and PAD_DOWN (`0x543F4B`) when it is set
    /// (`mov al, [esi+0x79]; test al, al; jne`), and takes PAD_LEFT and
    /// PAD_RIGHT only then. Every port page so built holds at its ends.
    #[test]
    fn the_icon_scrollers_move_across() {
        use crate::pause_menu::{Menu, Page};
        let menu = Menu::new();
        for page in ICON_SCROLLERS {
            assert!(menu.holds_at_ends(page), "{page:?}");
            assert!(icon_scroller_page(page));
        }
        for page in [
            Page::Audio,
            Page::TuneSliders,
            Page::PerfParts,
            Page::Dyno,
            Page::CarSelect,
        ] {
            assert!(!icon_scroller_page(page), "{page:?}");
        }
        // Their moves: LEFT and RIGHT short of an end, UP and DOWN none.
        let scroller = |action| Some(Sound::Menu(action, Control::IconScroller));
        assert_eq!(
            icon_scroller(Press::Right, true, false, false, false),
            scroller(Action::Right)
        );
        assert_eq!(icon_scroller(Press::Right, true, false, true, false), None);
        assert_eq!(icon_scroller(Press::Down, true, false, false, false), None);
    }

    /// The performance parts (`UI_BuyPerformanceParts`, `0x569CC0` over
    /// the widget menu `0x552780`, its sounds cleared at `0x569DEE` with
    /// `ebx` 0 from `0x569CEE`): UP the bare `0x838082` (`0x56A128`,
    /// `0x56A13F`), DOWN `0x51DE60(pkg, 7)` (`0x56A1FC`), every press. The
    /// tuning sliders (`0x55AC10`) are a widget menu too; the brand screen
    /// (`0x5532B0`) leaves `+0x149` on, its handler (`0x55C930`) running
    /// the widget menu (`0x55C94A`) and calling no sound entry itself.
    #[test]
    fn the_performance_lists_play_up_and_down_every_press() {
        assert_eq!(
            perf_parts(Press::Up),
            Some(Sound::Menu(Action::Up, Control::Generic))
        );
        assert_eq!(
            perf_parts(Press::Down),
            Some(Sound::Menu(Action::Down, Control::Generic))
        );
        assert_eq!(perf_parts(Press::Left), None);
        assert_eq!(perf_parts(Press::Accept), None);
    }

    /// The brand screen's rows (`0x550330`): `0x521E30`'s widget, vtable
    /// `0x79B6A0` (`0x521E65`), a toggle's filter and control; a part
    /// bought alone live (`push 1` at `0x55035B`), a package's part live
    /// with more than one brand (`cmp [edi], 1; seta dl` at `0x5503EC`),
    /// the byte `0x51E1B0` keeps at `+0x28` (`0x51E1FD`). Its Continue's
    /// purchase reaches no sound entry.
    #[test]
    fn the_brand_screen_plays_its_toggles() {
        let toggle = |action| Some(Sound::Menu(action, Control::Toggle));
        assert_eq!(brand_screen(Press::Left, true), toggle(Action::Left));
        assert_eq!(brand_screen(Press::Right, true), toggle(Action::Right));
        assert_eq!(brand_screen(Press::Left, false), None);
        assert_eq!(
            brand_screen(Press::Accept, true),
            Some(Sound::Menu(Action::Select, Control::Generic))
        );
        assert_eq!(brand_screen(Press::Accept, false), None);
        for live in [false, true] {
            assert_eq!(
                brand_screen(Press::Down, live),
                Some(Sound::Menu(Action::Down, Control::Scrollbar))
            );
        }
        assert_eq!(
            brand_screen(Press::Back, true),
            Some(Sound::Menu(Action::Back, Control::Generic))
        );
        assert_eq!(brand_screen(Press::Back, false), None);
        // A toggle's LEFT and RIGHT are the common bank's, the menus'.
        assert_eq!(
            crate::fe_sounds::sample(Action::Left, Control::Toggle),
            crate::fe_sounds::sample(Action::Left, Control::Generic)
        );
    }

    /// The car lot holds at its ends and plays on CARLOT when it moved; the
    /// dyno's run takes no UP or DOWN and plays nothing; the World Map's
    /// legend wraps past its list's head (`0x4E09BA`, as `0x4B1060`: a
    /// row's link that is the head at `+0x54` taken on to the head's own
    /// link, the other end), as `world_map::step_legend` does.
    #[test]
    fn the_car_lot_holds_the_dyno_is_silent_and_the_legend_wraps() {
        assert_eq!(
            car_lot(Press::Left, true),
            Some(Sound::Menu(Action::Left, Control::CarLot))
        );
        assert_eq!(car_lot(Press::Right, false), None);
        assert_eq!(car_lot(Press::Up, true), None);
        assert_eq!(
            crate::fe_sounds::sample(Action::Right, Control::CarLot),
            crate::fe_sounds::sample(Action::Right, Control::Generic)
        );
        for press in [Press::Up, Press::Down, Press::Accept, Press::Back] {
            assert_eq!(dyno_run(press), None);
        }
        assert_eq!(crate::world_map::step_legend(Some(0), false, 4), Some(3));
        assert_eq!(crate::world_map::step_legend(Some(3), true, 4), Some(0));
    }

    /// A unique part's Accept asks before it fits (`0x5616A0`, the icon
    /// scroller's callback): `0x558790` at `0x5616D5` with
    /// CUSTOMIZE_CONFIRM_APPLY_PART, Yes `0xD05FC3A3` (the fit, `0x561720`
    /// calling `0x55C230`), No and BACK `0x1FAB5998` (`0x538CA0`).
    #[test]
    fn a_unique_part_asks_before_it_fits() {
        assert_eq!(
            crate::car_materials::bstring_hash("CUSTOMIZE_CONFIRM_APPLY_PART"),
            0xF5AC2B2A
        );
    }

    /// The options' pages are widget menus; the pause's root is not.
    #[test]
    fn the_options_pages_are_widget_menus() {
        use crate::pause_menu::Page;
        assert!(widget_page(Page::Audio.entries()));
        assert!(!widget_page(Page::Root.entries()));
        assert_eq!(
            widget_menu(Press::Down, Widget::Button),
            Some(Sound::Menu(Action::Down, Control::Scrollbar))
        );
    }
}
