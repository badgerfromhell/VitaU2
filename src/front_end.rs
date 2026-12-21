//! The front end's start (research note N66, `tools/research-next/NEXT.md`
//! "N66 — main menu and Quick Race", `n66_handover_spec.json`, its packets
//! `n66_startup_spec.json`, `n66_rows_spec.json`, `n66_actions_spec.json`):
//! the title's splash, the main menu's seven rows and what each does, and
//! the Profile Manager's four rows. Quick Race's own screens are
//! `quick_race`'s.
//!
//! - **The boot** (N15's list, `0x4C4F50`): the boot movies, then
//!   `UG_LS_Splash.fng`, then `MC_Background.fng` (only with a memory card
//!   manager whose state word is 0 or 11; the PC's is the save folder, so
//!   ours skips it), then `UI_Main.fng`. No Profile Manager is put in the
//!   way: it is a row of the main menu.
//! - **The splash** (`0x4C5580`, [`Splash`]): Accept or Back advance the
//!   boot list once it is ready; input-ready (`0x35F8620B`) marks the
//!   licence timer; each tick a splash left 30 s (`0x7868F8`, strictly past)
//!   goes to `UG_LS_IntroFMV.fng`, and one not yet ready becomes ready four
//!   seconds (16000 ticks, strictly past) after the mark, fading in its two
//!   objects.
//! - **The main menu** (`0x4AEE30`, [`MAIN_ROWS`]): Career, Quick Race,
//!   Online (`0x570A60` is a constant 1, so it is always there), LAN,
//!   Customize, Profile Manager, Options; no Extras row. Its remembered
//!   selection 0 becomes 2 ([`initial_selection`]).
//! - **The rows' actions** (`0x4AED80`..`0x4FC050`, [`accept`]): only on
//!   Accept (`0x0C407210`). Career switches to `UI_StartCareer.fng`; Quick
//!   Race sets session 2 and, with no Quick Race navigation yet, makes one
//!   and switches to `UI_QRModeSelect.fng`; Online asks its login
//!   (`0xD05FC3A3`); LAN sets session `0x200` and opens the server list;
//!   Customize sets `0x20` and opens `UI_QRCarSelect.fng`; Profile Manager
//!   opens its screen; Options sets `0x10`, snapshots the profile (N53) and
//!   opens `UI_OptionsMain.fng`.
//!
//! - **Career's screen** (`UI_StartCareer.fng`, `0x4AF110`,
//!   [`start_rows`]): Resume Career or Start New Career by the profile and
//!   the career, then Load Game; BACK to the main menu (`0x4AF2C0`).
//!
//! Ours: the port's main menu refuses Online ([`refusal`]), which it does
//! not show; LAN opens its server list (`front_end_menu::Screen::LanServers`,
//! item 203). Customize
//! runs its car screen in the front end and its garage as a start of the
//! runtime's own (`my_cars`).

/// The front end's packages' bundle.
pub const BUNDLE: &str = "FRONTEND/FrontB.lzc";
pub const SPLASH: &str = "UG_LS_Splash.fng";
pub const MAIN: &str = "UI_Main.fng";
pub const START_CAREER: &str = "UI_StartCareer.fng";
pub const PROFILE_MANAGER: &str = "UI_ProfileManager.fng";
/// Where a splash left idle goes (`0x78EA74`).
pub const INTRO_FMV: &str = "UG_LS_IntroFMV.fng";

/// The messages the front end's screens take.
pub mod message {
    /// Accept, as the screens' handlers test it.
    pub const ACCEPT: u32 = 0x0C40_7210;
    /// Accept and Back, as the splash and the movies test them.
    pub const PRESS_ACCEPT: u32 = 0x4064_15E3;
    pub const PRESS_BACK: u32 = 0xB5AF_2461;
    /// Back, as the Quick Race screens test it.
    pub const BACK: u32 = 0x911A_B364;
    /// Input ready: the splash's licence timer starts.
    pub const INPUT_READY: u32 = 0x35F8_620B;
    /// A frame.
    pub const TICK: u32 = 0xC983_56BA;
    /// The delayed step after a screen's dim script (`0x4B2B30`).
    pub const NAVIGATE: u32 = 0xE1FD_E1D1;
    pub const LEFT: u32 = 0x9120_409E;
    pub const RIGHT: u32 = 0xB597_1BF1;
    /// The splash's message to its `SplashScreen` object.
    pub const SPLASH_SCREEN: u32 = 0x6969_6969;
}

/// The front end's clock (`0x8651AC`) in seconds a tick (`0x786428`).
pub const TICK_SECONDS: f32 = 0.000_25;
/// A splash idle this long goes to the intro (`0x7868F8`).
pub const IDLE_SECONDS: f32 = 30.0;
/// The licence wait, ticks after the input-ready mark.
pub const LICENSE_TICKS: i32 = 16_000;
/// The splash's two objects its readiness fades in (`FadeIn`).
pub const SPLASH_FADE: [u32; 2] = [0x02DD_F58C, 0x4C46_F86A];
/// The splash's `start_click` label and button.
pub const SPLASH_START_LABEL: u32 = 0xEEEB_248E;
pub const SPLASH_START_BUTTON: u32 = 0x1F18_2080;

/// What the splash's handler does (`0x4C5580`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SplashEvent {
    /// `0x51DE60(package, 9)` then `0x4C4F50`: the boot list's next screen.
    Advance,
    /// `0x55DDA0(0x69696969, ...)`: the `SplashScreen` message.
    SplashMessage,
    /// The two objects faded in.
    FadeIn,
    /// `0x4C5080(package, UG_LS_IntroFMV.fng)`.
    Idle,
}

/// The splash's state (`UG_LS_Splash`'s `+0x50` created, `+0x4C` the licence
/// mark, `0x8363D5` ready).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Splash {
    pub created: u32,
    pub license_mark: u32,
    pub ready: bool,
}

impl Splash {
    /// Made at `now`, the mark clear (`0x4A9050`).
    pub fn new(now: u32, ready: bool) -> Self {
        Splash {
            created: now,
            license_mark: 0,
            ready,
        }
    }

    /// `0x4C5580`: one message at `now`.
    pub fn message(&mut self, message: u32, now: u32) -> Vec<SplashEvent> {
        match message {
            message::PRESS_ACCEPT | message::PRESS_BACK if self.ready => {
                vec![SplashEvent::Advance]
            }
            message::INPUT_READY => {
                self.license_mark = now;
                vec![SplashEvent::SplashMessage]
            }
            message::TICK => {
                let elapsed = now.wrapping_sub(self.created) as i32;
                if elapsed as f32 * TICK_SECONDS > IDLE_SECONDS {
                    return vec![SplashEvent::Idle];
                }
                let mark = self.license_mark;
                if !self.ready
                    && mark != 0
                    && mark != i32::MAX as u32
                    && now.wrapping_sub(mark) as i32 > LICENSE_TICKS
                {
                    self.ready = true;
                    return vec![SplashEvent::FadeIn];
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

/// What a main menu row does (its action, `0x4AED80`..).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainAction {
    Career,
    QuickRace,
    Online,
    Lan,
    Customize,
    ProfileManager,
    Options,
}

/// One row: its icon (the item's identifier, `MAIN_ICON_CAREER` and the
/// rest), its label's key, `+0x45` and its action. The label is the icon
/// option's (`0x51F670(icon, label, 0)`, kept at `+0x2C` and drawn on
/// `ICON_TITLE` by its hash): the file's text, the package's own where a
/// file lacks it, for which the port's row takes nothing. Every language
/// file holds every row's (`tests::the_rows_labels_are_icon_options`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Row<A> {
    pub icon: u32,
    pub label: u32,
    pub flag45: bool,
    pub action: A,
}

/// `0x4AEE30`'s seven rows in their order.
pub const MAIN_ROWS: [Row<MainAction>; 7] = [
    Row {
        icon: 0x0370_4F3D,
        label: 0x5E7E_1192,
        flag45: false,
        action: MainAction::Career,
    },
    Row {
        icon: 0x4E6F_BB02,
        label: 0x2490_9FD7,
        flag45: false,
        action: MainAction::QuickRace,
    },
    Row {
        icon: 0x7718_49A5,
        label: 0x7B63_FF85,
        flag45: false,
        action: MainAction::Online,
    },
    Row {
        icon: 0xD13A_2E66,
        label: 0x7294_434C,
        flag45: true,
        action: MainAction::Lan,
    },
    Row {
        icon: 0xB0C4_6023,
        label: 0xA530_39A3,
        flag45: false,
        action: MainAction::Customize,
    },
    Row {
        icon: 0x6B30_3856,
        label: 0xBCB1_8F38,
        flag45: true,
        action: MainAction::ProfileManager,
    },
    Row {
        icon: 0x3058_FE37,
        label: 0xED1F_0B2C,
        flag45: false,
        action: MainAction::Options,
    },
];

/// The main menu's title, `HEADER_TEXT`'s ("Main Menu" in the package).
pub const MAIN_TITLE: u32 = 0x1398_F642;

/// `0x4AEE30`'s tail: a package's remembered selection, 0 (none yet) read
/// as 2. The list's selection counts from 1.
pub fn initial_selection(remembered: u32) -> u32 {
    if remembered == 0 {
        2
    } else {
        remembered
    }
}

/// The session (`0x850078`) the rows set.
pub mod session {
    pub const CAREER: u32 = 1;
    pub const QUICK_RACE: u32 = 2;
    pub const ONLINE: u32 = 8;
    pub const OPTIONS: u32 = 0x10;
    pub const CUSTOMIZE: u32 = 0x20;
    pub const LAN: u32 = 0x200;
}

/// What an accepted row does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing (not Accept, or Quick Race with its navigation already made).
    Stay,
    /// The screen switched to this package.
    Switch(&'static str),
    /// Quick Race's navigation made, then `UI_QRModeSelect.fng`.
    QuickRace,
    /// Online's login asked (`0x50D2A0(0x22222222)`, `0xD05FC3A3`).
    OnlineLogin,
}

/// A row's action on `message` with the session at `session` and the Quick
/// Race navigation `navigation` made or not: the session after it and the
/// step.
pub fn accept(action: MainAction, message: u32, session: u32, navigation: bool) -> (u32, Step) {
    if message != message::ACCEPT {
        return (session, Step::Stay);
    }
    match action {
        MainAction::Career => (session, Step::Switch(START_CAREER)),
        MainAction::QuickRace => (
            session::QUICK_RACE,
            if navigation {
                Step::Stay
            } else {
                Step::QuickRace
            },
        ),
        MainAction::Online => (session, Step::OnlineLogin),
        MainAction::Lan => (session::LAN, Step::Switch("UI_PC_LAN_ServerSelect.fng")),
        MainAction::Customize => (session::CUSTOMIZE, Step::Switch("UI_QRCarSelect.fng")),
        MainAction::ProfileManager => (session, Step::Switch(PROFILE_MANAGER)),
        MainAction::Options => (session::OPTIONS, Step::Switch("UI_OptionsMain.fng")),
    }
}

/// What `UI_StartCareer.fng`'s rows do (their vtables' second slots).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartAction {
    /// `0x4AF0C0` (`0x790CC0`): the career's entry, `0x495A30` (the crib
    /// once D-Day is done, the opening while not started, else the world).
    Enter,
    /// `0x4AF090` (`0x790CB8`): a new profile and career, the memory card's
    /// flow `0x4A3100(0x21961)`.
    NewProfile,
    /// `0x4AF0E0` (`0x790CC8`): the memory card's Load, `0x4A3100(0xC11)`,
    /// which answers `0x461A18EE` (loaded) or `0xF35D144E`; loaded, the
    /// screen enters the career when the profile is named (`0x4AF310`).
    Load,
}

/// `UI_StartCareer.fng`'s title object (`0x537B80` in `0x4AF110`), given
/// the main menu's Career label (`0x5E7E1192`).
pub const START_TITLE_OBJECT: u32 = 0x42AD_B44C;
pub const START_TITLE: u32 = 0x5E7E_1192;

/// "Resume Career" (`CSResume`).
pub const START_RESUME: Row<StartAction> = Row {
    icon: 0xA230_CD88,
    label: 0xE072_DB21,
    flag45: false,
    action: StartAction::Enter,
};

/// "Start New Career" (`CSNew`) with `action`.
pub const fn start_new(action: StartAction) -> Row<StartAction> {
    Row {
        icon: 0x3CB9_2E26,
        label: 0x97B1_DCDA,
        flag45: false,
        action,
    }
}

/// "Load Game" (`CSLoad`).
pub const START_LOAD: Row<StartAction> = Row {
    icon: 0x72C8_7F3C,
    label: 0xAA3F_09D8,
    flag45: false,
    action: StartAction::Load,
};

/// `0x4AF110`'s rows: with the profile named (`0x83AA00`, `0x502FE0`) and
/// the career not started (`0x86347C`) Start New Career enters it; named
/// and started, Resume Career, then Start New Career as a new profile;
/// unnamed, Start New Career as a new profile. Load Game last, always.
pub fn start_rows(named: bool, started: bool) -> Vec<Row<StartAction>> {
    match (named, started) {
        (true, false) => vec![start_new(StartAction::Enter), START_LOAD],
        (true, true) => vec![START_RESUME, start_new(StartAction::NewProfile), START_LOAD],
        (false, _) => vec![start_new(StartAction::NewProfile), START_LOAD],
    }
}

/// What the Profile Manager's rows do (`0x4C5800`..: N53's memory card
/// flow `0x4A3100`, its flags).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileAction {
    Create,
    Load,
    Save,
    Delete,
}

impl ProfileAction {
    /// `0x4A3100`'s flags.
    pub fn flags(self) -> u32 {
        match self {
            ProfileAction::Create => 0x861,
            ProfileAction::Load => 0xC11,
            ProfileAction::Save => 0x4A51,
            ProfileAction::Delete => 0x831,
        }
    }
}

/// The Profile Manager's rows in their order (the save row is made first
/// and put third).
pub const PROFILE_ROWS: [Row<ProfileAction>; 4] = [
    Row {
        icon: 0x5602_6748,
        label: 0x5542_3473,
        flag45: false,
        action: ProfileAction::Create,
    },
    Row {
        icon: 0x2287_E063,
        label: 0x0018_ECFF,
        flag45: false,
        action: ProfileAction::Load,
    },
    Row {
        icon: 0x228B_7E32,
        label: 0x001C_8ACE,
        flag45: false,
        action: ProfileAction::Save,
    },
    Row {
        icon: 0xB992_9709,
        label: 0x56B0_0632,
        flag45: false,
        action: ProfileAction::Delete,
    },
];

/// `0x4A9360`: the save row's flag `+0x20`, set when the profile's `+0x20`
/// is 0.
pub fn profile_save_flag(profile20: u32) -> bool {
    profile20 == 0
}

/// Whether a Profile Manager row takes the cursor and Accept: `0x4A9360`
/// disables Save (`+0x150`'s `+0x20`) where the profile has no name
/// (`0x502FE0`), again each time `MC_Main` closes (`0x251BF83E`).
pub fn profile_row_enabled(action: ProfileAction, named: bool) -> bool {
    action != ProfileAction::Save || named
}

/// Why the port's main menu cannot run a row (ours), `None` for the rows it
/// runs. The menu does not show the refused rows
/// (`front_end_menu::main_shown`).
pub fn refusal(action: MainAction) -> Option<&'static str> {
    match action {
        MainAction::Career
        | MainAction::QuickRace
        | MainAction::Customize
        | MainAction::ProfileManager
        | MainAction::Options
        | MainAction::Lan => None,
        MainAction::Online => Some("Online play is not available on the Vita"),
    }
}
