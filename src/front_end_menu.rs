//! The front end as the port runs it at its start (N66, `front_end`,
//! `quick_race`, `quick_race_tracks`, `quick_race_cars`): the screens one
//! after another, the pad's buttons as the screens' messages, and what each
//! screen's package is told to show. `main.rs` reads the pad, draws and
//! carries out the exit.
//!
//! The way: the splash, the main menu, then Career (the port's career, in
//! Bayview) or Quick Race's modes, track, options and car, and the race.
//!
//! Ours: the screens' dim scripts are not waited on, so a step goes at once
//! where the original's waits for `0xE1FDE1D1`; a refused row says why on
//! the screen for two seconds ([`Menu::notice`]); the track screen's icon
//! row carries no icons (the rows' art is not in the packets) and its title
//! is the track's `TRACK_NAME_<id>`; a track in a region the port does not
//! hold is refused at Accept; the rows the port cannot run are not shown
//! (the main menu's Online). LAN opens the server list
//! (`UI_PC_LAN_ServerSelect.fng`) and its Host LAN Server's name box
//! (`UI_PC_LAN.fng`); `main.rs` runs the session (`net_test`), and until
//! the lobby's screens the list shows the session hosted or joined.
//!
//! The Profile Manager (`UI_ProfileManager.fng`) runs the memory card's
//! flows over `MC_Main.fng` and `MC_List.fng` (`0x4A3100`; `profiles` keeps
//! the folders), and Options (`UI_OptionsMain.fng`, `0x4B6230`) opens the
//! settings pages the pause menu has (`pause_menu`), drawn in
//! `UI_Options.fng`'s list, Credits `Credits.fng`'s roll (`credits`) and EA
//! GAMES TRAX the jukebox (`trax_screen`). Ours: the settings go to the
//! card's settings file as the pause menu's do, unasked.

use crate::fe_sounds;
use crate::feng::{self, Changes, IconRow, ListRow, Package};
use crate::front_end::{self, MainAction, Splash, SplashEvent};
use crate::pause_menu;
use crate::quick_race::{self, kind, OptionRow, RaceSetup, Screen as QrScreen, Settings};
use crate::quick_race_cars::{self, Accept, PoolCar};
use crate::quick_race_tracks::{self, EventTracks, Row, Track, TrackScreen, TrackStep};

/// The screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Screen {
    Splash,
    Main,
    /// Career's own screen, `UI_StartCareer.fng` (`0x4AED80` ->
    /// `0x537980`, its rows `front_end::start_rows`).
    StartCareer,
    Modes,
    Tracks,
    Options,
    Cars,
    /// The transmission's question over the car screen.
    Transmission,
    /// `MC_Main.fng`'s profile creation (`0x4E8D30`): the question, the
    /// name's entry, the save's confirm, and the Profile Manager's
    /// questions.
    Profile(ProfileStep),
    /// `UI_ProfileManager.fng`: Create, Load, Save, Delete
    /// (`front_end::PROFILE_ROWS`).
    ProfileManager,
    /// `MC_List.fng`: the profiles, to choose from at boot, to load or to
    /// delete.
    ProfileList(ListPurpose),
    /// The main menu's Options, `UI_OptionsMain.fng`'s icon row
    /// ([`OPTIONS_ROWS`]).
    OptionsMain,
    /// One of the settings pages ([`Menu::settings_menu`]'s), in
    /// `UI_Options.fng`'s list; `main.rs` draws it.
    OptionsPage,
    /// Options' Credits, `Credits.fng` (`crate::credits`); `main.rs` draws
    /// its lines over the package.
    Credits,
    /// Options' EA GAMES TRAX, `EA_Trax_Jukebox.fng` (`crate::trax_screen`).
    Trax,
    /// The main menu's LAN (session `0x200`), `UI_PC_LAN_ServerSelect.fng`:
    /// the servers found, X joining the highlighted one, SQUARE its
    /// BUTTON1, Host LAN Server; ours until the lobby's screens, the
    /// session hosted or joined shown on it ([`LanView`]).
    LanServers,
    /// Host LAN Server's `UI_PC_LAN.fng`, "Enter Server name", under the
    /// system keyboard: a name hosts, an address (`ip` or `ip:port`) joins
    /// that server (item 203, the Author's direct address).
    LanName,
    /// The first start's language question ([`Menu::ask_language`]):
    /// `LS_LangSelect.fng`, the consoles' `LanguageSelectScreen`
    /// (`0x4F48A0`, an icon row on `0x552330`'s), whose code the PC's build
    /// leaves out, the PC taking its language from its installer. Ours: its
    /// rows are the languages the data shows (`crate::language::OFFERED`),
    /// each its flag (`LANG_<NAME>`, `FrontB.lzc`) and its `LANG_*` text,
    /// the title's art the Korean one on Korean; the language highlighted
    /// is shown at once (`main.rs` loads it), Accept keeps it.
    Language,
    /// LAN Main, `UI_OLMAIN.fng` (`0x4BC7B0`, session `0x200`): Lobby,
    /// Select Car and Options, once on a LAN server
    /// ([`crate::lan_screens`]).
    LanMain,
    /// The lobby, `PC_OL_Lobby.fng` (`0x4F1150`, `0x4FCDA0`).
    LanLobby,
    /// A locked game's `UI_OLPassword.fng` under the system keyboard.
    LanPassword,
    /// Create Game's online options (`0x4B41C0`) on the Quick Race
    /// options' list.
    LanOptions,
    /// The lobby's Filter, `UI_OLFilters.fng` (`0x4D4560`, `0x4A0C30`).
    LanFilters,
    /// The game room, `PC_OL_GameRoom.fng` (`0x4E4320`, `0x4E4A30`), a
    /// player's menu over it.
    LanRoom,
    /// The room's View Track Map and View Car (`0x4F26F0`, `0x4F2600`).
    LanViewTrack,
    LanViewCar,
}

/// What the profile list is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ListPurpose {
    /// Two or more profiles at boot (`0x4F33A0` case `0x20` -> `MC_List`):
    /// "Select Profile".
    Boot,
    /// Profile Manager > Load (`0xC11`): "Load Profile".
    Load,
    /// Profile Manager > Delete (`0x831`).
    Delete,
}

/// A row of the main menu's Options (`0x4B6230`, `tools/research-run44/
/// MENUS.md` 2.1): its icon, its label and the page it opens; `None` for
/// Credits and EA GAMES TRAX, which open their own screens. The label is
/// the icon option's (`0x51F670(icon, label, 0)`, drawn on `ICON_TITLE`):
/// the file's text, the package's own where a file lacks it; every
/// language file holds the seven (`tests::the_options_rows_are_icon_options`).
pub struct OptionsRow {
    pub icon: u32,
    pub label: u32,
    pub page: Option<pause_menu::Page>,
}

/// LAN Main's Options' last row (`0x4B6230`, session `0x200`), in EA GAMES
/// TRAX's and Credits' place.
pub const LAN_OPTIONS_ROW: OptionsRow = OptionsRow {
    icon: 0x8307_0A37,
    label: 0x1988_9765,
    page: Some(pause_menu::Page::LanOptions),
};

/// The main menu's Options in their order; LAN Main's are the first five,
/// then [`LAN_OPTIONS_ROW`] ([`options_rows`]).
pub const OPTIONS_ROWS: [OptionsRow; 7] = [
    OptionsRow {
        icon: 0xF37A_F144,
        label: 0xE76C_D783,
        page: Some(pause_menu::Page::Audio),
    },
    OptionsRow {
        icon: 0x8A00_6328,
        label: 0x4204_D527,
        page: Some(pause_menu::Page::Display),
    },
    OptionsRow {
        icon: 0x4DF9_8FB2,
        label: 0xD0CF_6EE1,
        page: Some(pause_menu::Page::Gameplay),
    },
    OptionsRow {
        icon: 0xD708_EFEF,
        label: 0xF760_EABE,
        page: Some(pause_menu::Page::Player),
    },
    OptionsRow {
        icon: 0xA04A_7B26,
        label: 0x04DC_6DB5,
        page: Some(pause_menu::Page::Controls),
    },
    OptionsRow {
        icon: 0xC52C_CBF6,
        label: TRAX_LABEL,
        page: None,
    },
    OptionsRow {
        icon: 0x5100_9E20,
        label: CREDITS_LABEL,
        page: None,
    },
];

/// The Options screen's rows: the main menu's, or LAN Main's.
pub fn options_rows(lan: bool) -> Vec<&'static OptionsRow> {
    let shown = if lan { 5 } else { OPTIONS_ROWS.len() };
    OPTIONS_ROWS[..shown]
        .iter()
        .chain(lan.then_some(&LAN_OPTIONS_ROW))
        .collect()
}

/// The main menu's rows the port shows, as places in
/// [`front_end::MAIN_ROWS`]: `0x4AEE30`'s seven less the one it can only
/// refuse ([`front_end::refusal`]: Online). A ruling of 2026-11-30: a row
/// that only says it is not built is taken off.
pub fn main_shown() -> Vec<usize> {
    (0..front_end::MAIN_ROWS.len())
        .filter(|&at| front_end::refusal(front_end::MAIN_ROWS[at].action).is_none())
        .collect()
}

/// The shown row nearest the original's place `at` (a remembered
/// selection made before the rows were taken off), the lower on a tie.
fn main_shown_near(at: usize) -> usize {
    main_shown()
        .iter()
        .enumerate()
        .min_by_key(|(_, &shown)| shown.abs_diff(at))
        .map_or(0, |(row, _)| row)
}

/// Quick Race's modes the port shows: the session's seven, Free Run last
/// (hidden from 2026-11-30 until its run was built, `free_run`).
pub fn modes_shown() -> Vec<quick_race::ModeRow> {
    quick_race::mode_rows(quick_race::SESSION).to_vec()
}

/// The Credits row's label (`Credits.fng`'s title's too), which opens the
/// roll.
pub const CREDITS_LABEL: u32 = 0x0905_101F;
/// The EA GAMES TRAX row's label, which opens the jukebox.
pub const TRAX_LABEL: u32 = 0xDCFB_6B36;

/// The Profile Manager's and the profile list's text (`LANGUAGES`).
pub mod text {
    /// `SAVELOAD_CONFIRM_LOSE_ANY_CHANGES_TO_THE_PROFILE`, state 1.
    pub const LOSE_CHANGES: (u32, &str) = (
        0xD366_20FE,
        "Creating a new profile will result in any unsaved changes to the current profile to be lost. Are you sure you want to create a new profile?",
    );
    /// `SAVELOAD_CONFIRM_LOAD_LOSE_ANY_CHANGES_TO_THE_PROFILE`, the list's
    /// pick with a profile named (`0x4BEA82`, kind `0x6000000`).
    pub const LOAD_LOSE: (u32, &str) = (
        0x81B1_D73D,
        "Loading a profile will result in the loss of any unsaved changes to the current profile. Are you sure you want to load a profile?",
    );
    /// `SAVELOAD_INFORM_NO_PROFILES_FOUND`.
    pub const NONE_FOUND: (u32, &str) = (0xAB1F_0E92, "No profiles were found.");
    /// The list's title and header (`0x4D6D50` from `0x7F6CBC`): `LOAD`,
    /// and `DELETE` in Delete's mode (`0x30`); at boot too it is "Load".
    pub const LIST_LOAD: (u32, &str) = (0x0018_ECFF, "Load");
    pub const LIST_DELETE: (u32, &str) = (0x56B0_0632, "Delete");
    // The list's console help (object `0x1335F0`, "Cancel" at boot and
    // "Back" otherwise, `0x4D6D50`) is the screen's own bar, which the PC's
    // help bar hides (`help_bar`).
    pub const MANAGER: (u32, &str) = (0xBCB1_8F38, "Profile Manager");
}

/// The memory card library's own words (`memcard/LOCALE_<LANGUAGE>.loc`,
/// by id; `cover_photo::loc_string`): its questions and its reports, shown
/// on `MC_Main` by `0x4C6050`. The library formats `%1` with the profile's
/// name (`0x8ADA40`, `0x4C5FD0`'s `0x835BB8`).
pub mod memcard {
    pub const YES: (u8, &str) = (3, "Yes");
    pub const NO: (u8, &str) = (4, "No");
    pub const CONTINUE: (u8, &str) = (5, "Continue");
    /// A save over a profile's file that is there (`0x6FD2D5`, buttons
    /// `0x304`).
    pub const OVERWRITE: (u8, &str) = (7, "Do you want to overwrite previously saved game?");
    pub const SAVED: (u8, &str) = (8, "Save complete.");
    pub const SAVE_FAILED: (u8, &str) = (9, "Unable to save %1.");
    pub const LOADED: (u8, &str) = (10, "Load complete.");
    pub const LOAD_FAILED: (u8, &str) = (11, "Unable to load %1.");
    /// A delete's question (`0x6FDA6A`, buttons `0x304`).
    pub const DELETE: (u8, &str) = (12, "Are you sure you want to delete %1?");
    pub const DELETED: (u8, &str) = (13, "Save game deleted.");
    pub const DELETE_FAILED: (u8, &str) = (14, "Unable to delete %1.");
    /// The library's file for a language (`0x4A95F0`, from the language
    /// switch `0x512360` with `0x7F70D0`): `memcard/LOCALE_` and the
    /// language's name (`0x4FF640`), English's for the ids 9 and 11 to 13
    /// (Chinese among the port's).
    pub fn locale_file(language: crate::language::Language) -> String {
        let id = language.id();
        if id == 9 || (11..=13).contains(&id) {
            "memcard/LOCALE_ENGLISH.loc".to_string()
        } else {
            format!("memcard/LOCALE_{}.loc", language.name())
        }
    }

    /// The ids `main.rs` reads into [`super::Data::memcard`].
    pub const IDS: [(u8, &str); 11] = [
        YES,
        NO,
        CONTINUE,
        OVERWRITE,
        SAVED,
        SAVE_FAILED,
        LOADED,
        LOAD_FAILED,
        DELETE,
        DELETED,
        DELETE_FAILED,
    ];

    /// [`IDS`]' words out of a `.loc` file (`cover_photo::loc_string`).
    pub fn words(loc: &[u8]) -> std::collections::HashMap<u8, String> {
        IDS.iter()
            .filter_map(|&(id, _)| Some((id, crate::cover_photo::loc_string(loc, id)?)))
            .collect()
    }

    /// One of them out of `words` with `name` for its `%1`, its English
    /// where the file lacks it.
    pub fn word(
        words: &std::collections::HashMap<u8, String>,
        (id, english): (u8, &str),
        name: &str,
    ) -> String {
        words
            .get(&id)
            .map_or(english, String::as_str)
            .replace("%1", name)
    }
}

/// A report of the library's on `MC_Main`, its one button Continue
/// (`0x4A35C0` with one: `BUTTON3`, focused).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Card {
    Saved,
    SaveFailed,
    Loaded,
    LoadFailed,
    Deleted,
    DeleteFailed,
}

impl Card {
    /// Its words' id and English (`0x6FD043`, `0x6FD388`, `0x6FD808` and
    /// their failures' `%1`).
    pub fn words(self) -> (u8, &'static str) {
        match self {
            Card::Saved => memcard::SAVED,
            Card::SaveFailed => memcard::SAVE_FAILED,
            Card::Loaded => memcard::LOADED,
            Card::LoadFailed => memcard::LOAD_FAILED,
            Card::Deleted => memcard::DELETED,
            Card::DeleteFailed => memcard::DELETE_FAILED,
        }
    }

    /// The report a failure turns this one into.
    pub fn failed(self) -> Card {
        match self {
            Card::Saved | Card::SaveFailed => Card::SaveFailed,
            Card::Loaded | Card::LoadFailed => Card::LoadFailed,
            Card::Deleted | Card::DeleteFailed => Card::DeleteFailed,
        }
    }
}

/// The profile screen's steps: `0x4E8D30`'s states 1, 2, 3 and 5, the
/// list's pick's question (`0x4BEA30`) and the memory card library's own
/// question and reports (`0x4C6050`), all on `MC_Main.fng`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileStep {
    /// State 1, Create with a profile named:
    /// `SAVELOAD_CONFIRM_LOSE_ANY_CHANGES_TO_THE_PROFILE`.
    Warn,
    /// The list's pick in Load's mode with a profile named (`0x4BEA82`):
    /// [`text::LOAD_LOSE`], the profile in `typed`.
    LoadLose,
    /// The library's delete question ([`memcard::DELETE`]), the profile in
    /// `typed`.
    DeleteAsk,
    /// The library's [`memcard::OVERWRITE`]: the name's file is there.
    Overwrite,
    /// `CREATE_NEW_PROFILE_MENU`: Yes or No, No focused.
    Ask,
    /// The name's box, the Vita's system keyboard over it (ours: the PC
    /// types into the box).
    Entry,
    /// `SAVELOAD_CONFIRM_SAVE_THE_PROFILE` with the name: Yes or No.
    Confirm,
    /// The library's report, Continue alone.
    Done(Card),
    /// `MC_Main`'s own "No profiles were found." (`0x4A3BF0`, kind
    /// `0x3000000`), OK alone.
    NoneFound,
}

/// Where the profile screen was asked from: `0x4A3100`'s flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileOrigin {
    /// After the splash (`MC_Background` -> `MC_Main` `0x121`).
    Boot,
    /// Career's Start New Career (`UI_StartCareer`, `0x4AF090`, `0x21961`).
    Career,
    /// Profile Manager > Create (`0x861`).
    Create,
    /// Profile Manager > Save (`0x4A51`).
    Save,
    /// Profile Manager > Load and Career's Load Game (`0xC11`).
    Load,
    /// Profile Manager > Delete (`0x831`).
    Delete,
}

impl ProfileOrigin {
    /// Its call's flags (`career_carry::SAVE_POINTS`).
    pub const fn flags(self) -> u32 {
        match self {
            ProfileOrigin::Boot => 0x121,
            ProfileOrigin::Career => 0x21961,
            ProfileOrigin::Create => 0x861,
            ProfileOrigin::Save => 0x4A51,
            ProfileOrigin::Load => 0xC11,
            ProfileOrigin::Delete => 0x831,
        }
    }

    /// Whether BACK leaves `MC_Main` from its own questions (`0x4FB8F0` on
    /// `0x911AB364`): not in the modes `0x40`, `0x50` and `0x60` unless
    /// `0x4000` is set. It leaves as No does (`0x8867412D`).
    pub const fn back_leaves(self) -> bool {
        let flags = self.flags();
        !matches!(flags & 0xF0, 0x40 | 0x50 | 0x60) || flags & 0x4000 != 0
    }

    /// Whether a save from it asks the save's question under Autosave:
    /// state 5 goes on to 6 unasked with `0x844AD9` set unless `0x200` is
    /// (`0x4E8D30`).
    pub const fn asks_under_autosave(self) -> bool {
        self.flags() & 0x200 != 0
    }

    /// Whether it runs inside the Profile Manager, the library's `+0xB`
    /// (set at its open, `0x4C58B0`; cleared leaving it, `0x4D9800`): not
    /// the boot's call nor Career's.
    pub const fn in_manager(self) -> bool {
        !matches!(self, ProfileOrigin::Boot | ProfileOrigin::Career)
    }
}

/// How the system keyboard closed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Keyboard {
    /// OK with this text (UTF-16 up to its NUL).
    Accepted(Vec<u16>),
    Cancelled,
    /// The dialog failed or went away without an answer.
    Failed,
}

/// The LAN screens' server list (`UI_PC_LAN_ServerSelect.fng`).
pub const LAN_SERVER_SELECT: &str = "UI_PC_LAN_ServerSelect.fng";
/// Host LAN Server's name box.
pub const LAN_NAME: &str = "UI_PC_LAN.fng";

/// What the LAN screens ask of the loop (ours: `main.rs` runs the session).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanAsk {
    /// List the servers found (the screen opened, or a session left).
    List,
    /// Join the listed server in this row.
    Join(usize),
    /// The name box's text: host under it, or join it as an address.
    Typed(String),
    /// Leave the session hosted or joined, back to the list.
    Leave,
    /// Close the network, the screen left.
    Off,
}

/// What `main.rs` shows on the server list, refreshed each frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LanView {
    /// Over the package's "LAN Server Select" (`None` keeps it).
    pub title: Option<String>,
    /// Over the package's "LAN" corner: the console's address.
    pub corner: Option<String>,
    /// Name and Racers, top to bottom.
    pub rows: Vec<(String, String)>,
    /// How many rows are servers to join (the list's).
    pub servers: usize,
    /// A session is hosted or joined: BACK leaves it.
    pub session: bool,
}

/// `UI_PC_LAN_ServerSelect.fng`'s 15 rows, top to bottom: the names, the
/// racers and the highlight bars (`HIGHLIGHT`, `UNHIGHLIGHT`).
pub const LAN_ROW_NAMES: [u32; 15] = [
    0x5993_1102,
    0x5993_1103,
    0x5993_1104,
    0x5993_1105,
    0x5993_1106,
    0x5993_1107,
    0x5993_1108,
    0x5993_1109,
    0x5993_110A,
    0x8BF5_3172,
    0x8BF5_3173,
    0x8BF5_3174,
    0x8BF5_3175,
    0x8BF5_3176,
    0x8BF5_3177,
];
pub const LAN_ROW_RACERS: [u32; 15] = [
    0xCC1C_741D,
    0xCC1C_741E,
    0xCC1C_741F,
    0xCC1C_7420,
    0xCC1C_7421,
    0xCC1C_7422,
    0xCC1C_7423,
    0xCC1C_7424,
    0xCC1C_7425,
    0x4FAA_F7ED,
    0x4FAA_F7EE,
    0x4FAA_F7EF,
    0x4FAA_F7F0,
    0x4FAA_F7F1,
    0x4FAA_F7F2,
];
pub const LAN_ROW_BARS: [u32; 15] = [
    0x949F_4946,
    0x949F_4947,
    0x949F_4948,
    0x949F_4949,
    0x949F_494A,
    0x949F_494B,
    0x949F_494C,
    0x949F_494D,
    0x949F_494E,
    0x2888_7236,
    0x2888_7237,
    0x2888_7238,
    0x2888_7239,
    0x2888_723A,
    0x2888_723B,
];
/// The list's title ("LAN Server Select") and its corner ("LAN").
pub const LAN_TITLE: u32 = 0x9808_22B3;
pub const LAN_CORNER: u32 = 0x42AD_B44C;
/// `UI_PC_LAN.fng`'s text under the keyboard, and its title's word.
pub const LAN_NAME_TEXT: u32 = 0x5B9D_88B9;
pub const LAN_NAME_TITLE: u32 = 0xA6CC_56CD;

/// What the profile screen asks of the loop this frame (taken once).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProfileRequests {
    /// Open the system keyboard.
    pub keyboard: bool,
    /// The LAN screens' ask, and their name box's keyboard.
    pub lan: Option<LanAsk>,
    pub lan_keyboard: bool,
    /// The lobby's, Create Game's and the room's ask
    /// ([`crate::lan_screens::Ask`]).
    pub lan_game: Option<crate::lan_screens::Ask>,
    /// The name held for the run (`0x502F40` at the entry's Accept).
    pub hold: Option<String>,
    /// The name to write to the save (the confirm's Yes, `0x4D9AB0`).
    pub save: Option<String>,
    /// With `save`: a new profile with a new career (Create with one named,
    /// state 1's Yes, `0x52A460(1)`), not the current career named.
    pub fresh: bool,
    /// With `fresh`: Career's new career, whose state 1 resets the career
    /// alone (`0x532830` at `0x4F38F1`), so the profile's My Cars, race
    /// records and Quick Race choices go on with it into the new profile
    /// (`profiles::Store::keep_for_new_career`); Create's resets the whole
    /// profile (`0x5346F0`) and keeps none.
    pub keeps: bool,
    /// With `save`: another profile of the name (letter case aside, as the
    /// PC's folders) is written over, the library's overwrite question
    /// answered Yes or not asked under Autosave (`0x6FC8FE`'s `0x500`).
    pub overwrite: bool,
    /// The profile to load (the list's pick, Load's Yes).
    pub load: Option<String>,
    /// With `save`, from Career with the library quiet (no "Save
    /// complete." to wait on): written, into the career (`0x461A18EE` to
    /// `UI_StartCareer`, `0x4AF310`: `0x495A30`). A load from Career goes in
    /// at its report's Continue.
    pub enter_career: bool,
    /// Career's Start New Career with its save's question answered No
    /// (`0x8867412D` with `0x1000` and the name held, `0x4FD5FA`:
    /// `0x461A18EE`): the new career kept unsaved under this name, the
    /// profile's snapshot dropped (`0x5032C0`), and into the career with
    /// it; `main.rs` lets go of the active profile and carries the career
    /// (`career_carry::Carry::new_career`).
    pub new_career: Option<String>,
    /// The profile to delete (Delete's Yes).
    pub delete: Option<String>,
    /// A setting changed: the settings file to be written.
    pub settings: bool,
    /// X on a controls page's row: the binding to capture (`main.rs`
    /// waits for the input), the page and the row.
    pub capture: Option<(pause_menu::Page, usize)>,
    /// SQUARE on a driving binding's row: the binding cleared.
    pub clear: Option<(pause_menu::Page, usize)>,
    /// The EA Trax screen's options changed: the music rebound
    /// (`0x479220`).
    pub trax: bool,
    /// The EA Trax screen's audition: the song to play (`0x480C10`).
    pub preview: Option<usize>,
    /// Customize's Delete Tuned Car's Yes (`0x4EF090`): the My Cars slot
    /// to empty; the list is made again from the pool the loop rebuilds.
    pub delete_car: Option<usize>,
    /// The latch of a My Cars change cleared (`0x50E2D0`): BUTTON1 on
    /// Customize's car screen, or its way back to the main menu
    /// (`shop_saves`).
    pub clear_pending: bool,
    /// My Cars saved (`0x4B22C0`'s save point `0x42`: Autosave, or
    /// Prompt's Yes).
    pub save_my_cars: bool,
}

/// A question over Customize's car screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CarQuestion {
    /// No My Cars slot free (`0x4FC2FC`, `0x558570`): OK.
    TooMany,
    /// My Cars are on the card and do not read (ours: the original's are in
    /// the profile, whose load fails instead): the library's words for
    /// that, [`memcard::LOAD_FAILED`], on the same box.
    Unread,
    /// BUTTON1 on a My Cars car (`0x4FCA2F`, `0x558790`): Yes (0) or No
    /// (1), No focused.
    Delete { focus: usize },
    /// The way back to the main menu with a change latched and Gameplay >
    /// Save on Prompt (`0x4B22C0`, `MC_Main`'s state 5,
    /// `SAVELOAD_CONFIRM_SAVE_THE_PROFILE` on `0xB8A7C6CD`): Yes (0) or No
    /// (1), No focused; either goes on to the main menu.
    Save { focus: usize },
}

impl CarQuestion {
    /// Why Customize takes no car: its slots full, or My Cars not read.
    fn no_slot(data: &Data) -> CarQuestion {
        if data.my_cars_unread {
            CarQuestion::Unread
        } else {
            CarQuestion::TooMany
        }
    }
}

/// The pad, as the menus read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Input {
    Up,
    Down,
    Left,
    Right,
    Accept,
    Back,
    Previous,
    Next,
    /// SQUARE: a settings page's defaults, a driving binding cleared (the
    /// pause menu's own).
    Reset,
    /// The PC's Quit action (N90: the help bar's Quit Game, `0x55DE00`, and
    /// Q, `0x558B70`); the port's control for it is ours.
    Quit,
    /// A list's column head tapped, by its column's number.
    Head(u8),
}

/// How the front end ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Into the career, as the boot always went.
    Career,
    /// A Quick Race: its setup, the car's handle and the gearbox.
    QuickRace {
        setup: RaceSetup,
        car: String,
        manual: bool,
    },
    /// Quit Game accepted (`0x55DFA0` sets `0x864F4C`): the runtime ends at
    /// its loop's boundary after its cleanup (`0x5811C0`, `0x580E75`).
    Quit,
    /// Customize's car accepted (session `0x20`): the car's handle, into the
    /// front end's garage (`my_cars`); `quick` when Quick Race's car
    /// screen's BUTTON1 asked it (`0x83898C` 2, `0x4FC1F0`).
    Customize { car: String, quick: bool },
}

/// What a frame's tick asks of the caller.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tick {
    None,
    /// The splash was left 30 s: `UG_LS_IntroFMV.fng`'s movie, then the
    /// splash again.
    Attract,
}

/// What the screens read.
pub struct Data {
    pub tracks: Vec<Track>,
    pub events: Vec<EventTracks>,
    /// The career's done events' hashes.
    pub done: Vec<u32>,
    pub pool: Vec<PoolCar>,
    /// The speed units byte (`0x83AA1A`): 0 miles.
    pub units: u8,
    /// The stored gearbox, the question's default.
    pub manual: bool,
    /// Whether the port holds a region (`track_region::held`).
    pub held: fn(&str) -> bool,
    /// Whether the profile has a name (`career.txt`'s `name=`).
    pub named: bool,
    /// Whether its career has started (`0x86347C`, the save's
    /// `started=`): the opening played.
    pub started: bool,
    /// The profiles on the card (`profiles::Store::list`) and the active
    /// one.
    pub profiles: Vec<String>,
    pub active: Option<String>,
    /// The memory card library's words by id (`memcard/LOCALE_*.loc`,
    /// [`memcard::IDS`]); one missing is its English.
    pub memcard: std::collections::HashMap<u8, String>,
    /// Whether a My Cars slot is free (`0x5165E0`).
    pub my_cars_free: bool,
    /// Whether they are on the card and do not read: no slot is free then,
    /// as a new car would take one in use.
    pub my_cars_unread: bool,
    /// `0x838540`: a My Cars change the front end's garage latched for
    /// Customize's way back to the main menu (`shop_saves`).
    pub my_cars_pending: bool,
    /// The profile's race records (`race_records`), the track screen's
    /// best.
    pub records: crate::race_records::Records,
    /// Each car's two logos by its name, the maker's and the badge
    /// ([`MANUFACTURER_LOGO`], [`CAR_BADGE`]): the textures' hashes, each
    /// [`PLACEHOLDER`]'s when its own is not loaded.
    pub logos: std::collections::HashMap<String, [u32; 2]>,
}

/// `UI_QRCarSelect.fng`'s two logos, which `0x4B2310` binds for the car
/// selected (objects at `+0xC8` and `+0xCC`): `0x511E60`'s maker's
/// (`CARSELECT_MANUFACTURER_`) and badge (`SECONDARY_LOGO_`).
pub const MANUFACTURER_LOGO: u32 = 0x3E01_AD1D;
pub const CAR_BADGE: u32 = 0xB05D_D708;
/// What `0x4B2310` binds for a logo whose texture is not loaded
/// (`0x4901D0` none).
pub const PLACEHOLDER: &str = "GENERICPLACEHOLDER";

/// What the front end remembers between starts (ours: the PC's profile
/// keeps the record, the category and the car; the port a file beside the
/// save). A new one starts the record as a new profile does
/// ([`Settings::initial`]).
///
/// The main menu's and the modes' rows are not the profile's: the original
/// keeps every screen's selection in its screen table (`0x7F7DC8`, seven
/// words a screen, `+0x10`, `0x50B840`), in `.data`, so a start of the game
/// begins at 0 (the main menu's read as Quick Race, `0x4AEE30`, the modes'
/// the first) and the selection lasts while the game runs. The port keeps
/// them in the file across its own restarts into and out of a race, which
/// the original makes in one run, and drops them at a start of its own
/// ([`Menu::new`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Remembered {
    pub settings: Settings,
    /// The car category (`0x83AAC0`).
    pub category: u32,
    /// The selected car's handle (`0x83AAB8`).
    pub car: String,
    /// The main menu's and the modes' selections, from 1 (0 none).
    pub main: u32,
    pub mode: u32,
    /// `UI_StartCareer.fng`'s selection, from 1 (0 none: the first row).
    pub start: u32,
}

impl Default for Remembered {
    fn default() -> Remembered {
        Remembered {
            settings: Settings::initial(),
            category: 0,
            car: String::new(),
            main: 0,
            mode: 0,
            start: 0,
        }
    }
}

impl Remembered {
    pub fn format(&self) -> String {
        format!(
            "{}category={}\ncar={}\nmain={}\nmode={}\nstart={}\n",
            self.settings.format(),
            self.category,
            self.car,
            self.main,
            self.mode,
            self.start
        )
    }

    pub fn parse(text: &str) -> Remembered {
        let value = |key: &str| {
            text.lines().find_map(|line| {
                let (k, v) = line.split_once('=')?;
                (k.trim() == key).then(|| v.trim().to_string())
            })
        };
        let number = |key: &str| value(key).and_then(|v| v.parse::<u32>().ok()).unwrap_or(0);
        Remembered {
            settings: Settings::parse(text),
            category: number("category"),
            car: value("car").unwrap_or_default(),
            main: number("main"),
            mode: number("mode"),
            start: number("start"),
        }
    }
}

/// What [`Menu::sound`] compares: the screen, the prompt, every
/// selection, what is remembered and the refusal's tick.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moment {
    screen: Screen,
    quit: Option<usize>,
    focus: [usize; 12],
    remembered: Remembered,
    notice: Option<u32>,
}

/// Ticks a second of the front end's clock (`0x8651AC`).
pub const TICKS_PER_SECOND: u32 = 4000;
/// How long a refusal stays up (ours), ticks.
pub const NOTICE_TICKS: u32 = 2 * TICKS_PER_SECOND;

/// The front end's state.
pub struct Menu {
    pub screen: Screen,
    /// `UI_StartCareer.fng`'s row, and whether the profile list was opened
    /// by its Load Game (`0xC11` answering `0x461A18EE` to it).
    pub start_row: usize,
    pub start_load: bool,
    pub splash: Splash,
    /// The splash went ready at this tick (its fade-in's start).
    pub ready_at: Option<u32>,
    pub main: usize,
    pub mode: usize,
    pub remembered: Remembered,
    pub tracks: Vec<Row>,
    pub track: TrackScreen,
    pub options: Vec<quick_race::Admitted>,
    pub option: usize,
    pub cars: Vec<usize>,
    pub car: usize,
    /// The question's choice: 0 Manual, 1 Auto.
    pub transmission: usize,
    pub notice: Option<(String, u32)>,
    /// The Quit prompt while it is up (N90, `0x558790`): its focused button,
    /// 0 Quit Game, 1 Cancel.
    pub quit: Option<usize>,
    /// Options > Gameplay's save question on BACK with Save moved
    /// (`pause_menu::SaveAsk`, `0x49C690`): its focused button, 0 Yes, 1 No.
    pub save_question: Option<(pause_menu::SaveAsk, usize)>,
    /// The profile screen: where it was asked from, its focused button (0
    /// Yes, 1 No), the name typed, and what it asks of the loop.
    pub profile_origin: ProfileOrigin,
    pub profile_focus: usize,
    pub typed: Option<String>,
    /// The name this run holds, saved or not.
    pub held_name: Option<String>,
    requests: ProfileRequests,
    /// The LAN server list as `main.rs` last gave it, and its row.
    pub lan: LanView,
    pub lan_row: usize,
    /// The LAN screens past the list: their state and the views `main.rs`
    /// fills (the lobby's games, the room's players).
    pub lan_game: crate::lan_screens::Front,
    /// The Profile Manager's row, the profile list's row and its first row
    /// shown, and whether the name being asked is a new career's.
    pub manager: usize,
    pub profile_row: usize,
    pub fresh: bool,
    /// The question was asked this time (`0x200000`, state 2): a cancelled
    /// name asks it again (`0xC9D30688`).
    pub asked: bool,
    /// The memory card library's options `+0x6C` (`0x6FCC4B`'s table
    /// `0x6FCCCA`, `save_flow::Library`): `0x100` answers its overwrite
    /// question Yes unasked, `0x400` leaves "Save complete." unshown, and
    /// its mode at its last new save (`+6`, `0x4C6500`). A new save under
    /// Autosave sets both bits (`0x6FCC0D`), one without clears both
    /// (`0x6FC8FE`); the Profile Manager clears `0x100` when it opens
    /// (`0x4C58B0`) and sets it again leaving under Autosave (`0x4D9800`).
    /// It lives the run: `main.rs` carries it through the runtime's starts.
    pub card: crate::save_flow::Library,
    /// Autosave as the name's entry found it, before the name was held.
    pub flow_autosave: bool,
    /// The save asked last was a new career's ([`ProfileRequests::fresh`]),
    /// for the confirm a failure's Continue asks again.
    save_fresh: bool,
    /// The main menu's Options: its row, the settings pages' state, the
    /// settings and controls they change.
    pub options_row: usize,
    pub settings_menu: pause_menu::Menu,
    pub settings: pause_menu::Settings,
    /// The tick the Credits opened at, its roll's start.
    pub credits_at: u32,
    /// The EA Trax screen, while it is up.
    pub trax: Option<crate::trax_screen::Page>,
    /// A sound the settings pages chose for the input just taken.
    page_sound: Option<(fe_sounds::Action, fe_sounds::Control)>,
    /// The car screen is Customize's (`front_end` session `0x20`), not
    /// Quick Race's.
    pub customize: bool,
    /// Customize's question while it is up.
    pub car_question: Option<CarQuestion>,
    /// The profile [`CarQuestion::Save`] names; none, `STRING_NO_PROFILE`.
    save_name: Option<String>,
    /// The language question's row ([`crate::language::OFFERED`]'s), and
    /// the screen it gives way to.
    pub language_row: usize,
    after_language: Screen,
}

impl Menu {
    /// The splash at `now`, input ready at once (the port's pad is).
    pub fn new(mut remembered: Remembered, now: u32, at_main: bool) -> Menu {
        // A start of the game (the splash, not a return from a race) finds
        // the screen table as `.data` holds it: no row remembered.
        if !at_main {
            remembered.main = 0;
            remembered.mode = 0;
            remembered.start = 0;
        }
        // The remembered row is the original's place; the menu steps the
        // shown rows.
        let main =
            main_shown_near(front_end::initial_selection(remembered.main).max(1) as usize - 1);
        let mode = remembered.mode.max(1) as usize - 1;
        let mut splash = Splash::new(now, false);
        splash.message(front_end::message::INPUT_READY, now);
        Menu {
            screen: if at_main {
                Screen::Main
            } else {
                Screen::Splash
            },
            start_row: 0,
            start_load: false,
            splash,
            ready_at: None,
            main,
            mode: mode.min(modes_shown().len() - 1),
            remembered,
            tracks: Vec::new(),
            track: TrackScreen {
                index: 0,
                pending: quick_race_tracks::Pending::None,
            },
            options: Vec::new(),
            option: 0,
            cars: Vec::new(),
            car: 0,
            transmission: 0,
            quit: None,
            save_question: None,
            notice: None,
            profile_origin: ProfileOrigin::Boot,
            profile_focus: 1,
            typed: None,
            held_name: None,
            requests: ProfileRequests::default(),
            lan: LanView::default(),
            lan_row: 0,
            lan_game: crate::lan_screens::Front::default(),
            manager: 0,
            profile_row: 0,
            fresh: false,
            asked: false,
            card: crate::save_flow::Library::default(),
            flow_autosave: false,
            save_fresh: false,
            options_row: 0,
            credits_at: 0,
            trax: None,
            settings_menu: pause_menu::Menu::front_end(),
            settings: pause_menu::Settings::new(),
            page_sound: None,
            customize: false,
            car_question: None,
            save_name: None,
            language_row: 0,
            after_language: Screen::Splash,
        }
    }

    /// The first start's language question (ours, [`Screen::Language`]),
    /// before the screen the menu was to open on, on the Language row's
    /// language (the Vita's own until one is chosen). Call once the
    /// settings are in.
    pub fn ask_language(&mut self) {
        self.language_row = self.settings.language().choice().unwrap_or(0);
        self.after_language = self.screen;
        self.screen = Screen::Language;
    }

    /// Customize's car screen (`0x4FC050`'s session `0x20`, then
    /// `UI_QRCarSelect.fng`): from the main menu, or back from the garage.
    pub fn open_customize(&mut self, data: &Data) {
        self.customize = true;
        self.open_cars(data);
    }

    /// Quick Race's car screen, back from the garage its BUTTON1 opened
    /// (`0x83898C` 2), on All Cars and the car worked on (`0x4FC1F0`).
    pub fn open_quick_cars(&mut self, data: &Data) {
        self.customize = false;
        self.open_cars(data);
    }

    /// The help bar's mask over `mask`, the package's: Customize's car
    /// screen without `0x1000` (Customize) and with `0x40000` (Delete Tuned
    /// Car) on a My Cars car (`0x4B2310`); any other screen's as it is.
    pub fn help_mask(&self, data: &Data, mask: u32) -> u32 {
        // A LAN session's screens, Create Game's Quick Race ones too
        // (`0x54E70C`).
        if self.in_lan() {
            // Ours: no Customize on its car screens, where the port has
            // none (the garage is a run of its own, without the session).
            let mask = match self.screen {
                Screen::Cars => mask & !0x1000,
                _ => mask,
            };
            return crate::help_bar::session_mask(mask, crate::lan_screens::SESSION);
        }
        if self.screen != Screen::Cars || !self.customize {
            return mask;
        }
        let mine = self
            .cars
            .get(self.car)
            .is_some_and(|&at| data.pool[at].category == 2);
        mask & !0x1000 | if mine { 0x4_0000 } else { 0 }
    }

    /// Whether a profile is named, the save's or this run's.
    pub fn named(&self, data: &Data) -> bool {
        data.named || self.held_name.is_some()
    }

    /// Career's own screen (`0x4AF110`): its rows built for the profile
    /// and career as they stand, on the row the screen table remembers
    /// (`0x50B8A0`, from 1; none, the first).
    pub fn open_start_career(&mut self) {
        self.start_row = self.remembered.start.max(1) as usize - 1;
        self.start_load = false;
        self.screen = Screen::StartCareer;
    }

    /// `UI_StartCareer`'s rows for the profile and career shown.
    pub fn start_rows(&self, data: &Data) -> Vec<front_end::Row<front_end::StartAction>> {
        front_end::start_rows(self.named(data), data.started)
    }

    /// An Accept on Career's screen (the rows' actions, `0x4AF0C0`,
    /// `0x4AF090`, `0x4AF0E0`).
    fn start_accept(&mut self, data: &Data) -> Option<Exit> {
        use front_end::StartAction;
        let rows = self.start_rows(data);
        let row = rows[self.start_row.min(rows.len() - 1)];
        self.remembered.start = self.start_row.min(rows.len() - 1) as u32 + 1;
        match row.action {
            StartAction::Enter => return Some(Exit::Career),
            // `0x4A3100(0x21961)`, mode `0x60` as Create's: with a profile
            // named state 1, the loss, then the name; with none the question.
            StartAction::NewProfile => {
                self.typed = None;
                self.fresh = false;
                self.asked = false;
                if self.named(data) {
                    self.profile_origin = ProfileOrigin::Career;
                    self.profile_focus = 1;
                    self.screen = Screen::Profile(ProfileStep::Warn);
                } else {
                    self.ask_profile(ProfileOrigin::Career);
                }
            }
            // `0x4A3100(0xC11)`: the list, or "No profiles were found."
            StartAction::Load => {
                self.profile_origin = ProfileOrigin::Load;
                self.start_load = true;
                self.open_list(ListPurpose::Load, data);
            }
        }
        None
    }

    /// The profile screen's question (`0x4A3890`), No focused (`0x52CEA0`).
    fn ask_profile(&mut self, origin: ProfileOrigin) {
        self.profile_origin = origin;
        self.profile_focus = 1;
        self.typed = None;
        self.asked = true;
        self.screen = Screen::Profile(ProfileStep::Ask);
    }

    /// Whether Autosave holds (`0x844AD9`): the setting, which steps onto
    /// Autosave only with a profile named (`options_canon::save_step`).
    fn autosave(&self, data: &Data) -> bool {
        self.settings.get(pause_menu::Key::SaveMode).round() as i32 == 0 && self.named(data)
    }

    /// A name typed, or the confirm's Yes: the save, the library's
    /// overwrite question first where a profile of the name is on the card
    /// and `0x100` is clear (`0x6FD2D5`), "Save complete." after where
    /// `0x400` is.
    fn save_name(&mut self, data: &Data, asked_over: bool) {
        let name = self.typed.clone().unwrap_or_default();
        let exists = data
            .profiles
            .iter()
            .any(|each| each.eq_ignore_ascii_case(&name));
        // State 6 or 7 (`0x4E8D30`): a new save (`0x4D9AB0`) where the
        // call has no `0x4000` and Autosave is not the library's mode at its
        // last, `0x100` left clear; otherwise the profile's file saved
        // (`0x4D9B80`), the bits as they stand. The front end's flows reach
        // state 6 from state 5, or 4 after the overwrite question's No,
        // never through state 4's `+6` and `+8` (`0x100000`).
        self.card
            .save(self.profile_origin.flags(), self.flow_autosave, false);
        if exists && !self.card.auto_yes && !asked_over {
            self.profile_focus = 1;
            self.screen = Screen::Profile(ProfileStep::Overwrite);
            return;
        }
        self.requests.save = Some(name);
        self.requests.fresh = self.fresh;
        self.requests.keeps = self.fresh && self.profile_origin == ProfileOrigin::Career;
        self.requests.overwrite = exists;
        self.save_fresh = self.fresh;
        self.fresh = false;
        if self.card.quiet {
            // Career goes on in once it is written (`0x1000`: `0x461A18EE`).
            self.requests.enter_career = self.profile_origin == ProfileOrigin::Career;
            self.screen = self.profile_return();
        } else {
            self.screen = Screen::Profile(ProfileStep::Done(Card::Saved));
        }
    }

    /// The library's report of an operation `main.rs` could not do
    /// (`card` the one it was): its failure's words, Continue alone. A
    /// save's ("Unable to save %1.", the library's detail 7, `save_flow`)
    /// keeps the name held (`0x502F40`) and the new career it was for:
    /// its Continue asks the confirm again ([`Menu::overwrite_refused`]).
    pub fn card_failed(&mut self, card: Card) {
        self.profile_focus = 1;
        if card.failed() == Card::SaveFailed {
            self.fresh = self.save_fresh;
        }
        self.screen = Screen::Profile(ProfileStep::Done(card.failed()));
    }

    /// The library's save done (`0x4C6270`): outside the Profile Manager
    /// (the library's `+0xB`, set by `0x4C58B0`: not the boot's call nor
    /// Career's) with its mode Autosave, `0x100` set again.
    pub fn card_saved(&mut self) {
        self.card.saved(self.profile_origin.in_manager());
    }

    /// The library's overwrite question answered No, or its "Unable to
    /// save" answered (detail 7, `save_flow::Flow::library_closed`,
    /// `0x4C63C0`'s case 4 for the profile's file): Autosave
    /// off outside the Profile Manager (`0x4C6430`), Gameplay > Save from
    /// Autosave to Prompt; then `MC_Main`'s state 2 (`0xDC12AF2E`), which
    /// with the name held is state 4 (`0x4E8D69`): under Autosave on to
    /// the save without `0x4000` (state 4's) or without `0x200` (state
    /// 5's), else the confirm again, No focused.
    fn overwrite_refused(&mut self, data: &Data) {
        if self.flow_autosave && !self.profile_origin.in_manager() {
            self.flow_autosave = false;
            self.settings.set(pause_menu::Key::SaveMode, 1.0);
            self.requests.settings = true;
        }
        let flags = self.profile_origin.flags();
        if self.flow_autosave && (flags & 0x4000 == 0 || flags & 0x200 == 0) {
            self.save_name(data, false);
        } else {
            self.profile_focus = 1;
            self.screen = Screen::Profile(ProfileStep::Confirm);
        }
    }

    /// What the profile screen asks of the loop since the last call.
    pub fn take_requests(&mut self) -> ProfileRequests {
        std::mem::take(&mut self.requests)
    }

    /// Whether a profile's save, or a new career kept unsaved, is asked
    /// for and not yet taken (Career's Yes and No both exit before their
    /// frame writes it).
    pub fn saving(&self) -> bool {
        self.requests.save.is_some() || self.requests.new_career.is_some()
    }

    /// The system keyboard closed over the name's box: a name of the box's
    /// characters (`0x4FF310` mode 6) held at once (`0xDA5B8712`,
    /// `0x502F40`), then state 5's confirm, which Autosave skips unless the
    /// call asks it (`0x200`, `0x4E8D30`); nothing left after the filter,
    /// the box again (`0x54C7F0` refuses an empty Accept). Cancelled
    /// (`0xC9D30688`): the question again where it was asked (`0x200000`);
    /// otherwise out, Career's to its screen (`0x20000`: `0x5347C0`,
    /// `0x4A31D0`). Failed (ours) as cancelled.
    /// Host LAN Server's keyboard closed: its text asked of the loop, back
    /// to the list either way.
    pub fn lan_keyboard_closed(&mut self, result: Keyboard) {
        use crate::lan_screens::Typing;
        if let Some(typing) = self.lan_game.typing.take() {
            let text = match result {
                Keyboard::Accepted(text) => {
                    let end = text.iter().position(|&u| u == 0).unwrap_or(text.len());
                    String::from_utf16_lossy(&text[..end]).trim().to_string()
                }
                Keyboard::Cancelled | Keyboard::Failed => String::new(),
            };
            match typing {
                // `UI_OLPassword.fng`'s Continue (`0x4BB4E0`): the lobby
                // joins with it (`0x8905384`); BACK, or nothing typed, the
                // lobby again (`0xF7F19667`).
                Typing::Join(game) => {
                    self.screen = Screen::LanLobby;
                    if !text.is_empty() {
                        let password: String = text
                            .chars()
                            .take(crate::lan_screens::PASSWORD_MAX)
                            .collect();
                        self.lan_game
                            .join(game, Some(password), &mut self.requests.lan_game);
                    }
                }
                Typing::Password | Typing::Confirm => {
                    if !text.is_empty() {
                        self.lan_game.typed(typing, &text);
                    }
                }
                // The line to the room or the one player; nothing typed,
                // nothing sent.
                Typing::Chat | Typing::Private(_) => {
                    let text: String = text.chars().take(crate::lan_screens::CHAT_MAX).collect();
                    if !text.is_empty() {
                        let to = match typing {
                            Typing::Private(slot) => Some(slot),
                            _ => None,
                        };
                        self.requests.lan_game = Some(crate::lan_screens::Ask::Chat { to, text });
                    }
                }
            }
            return;
        }
        if self.screen != Screen::LanName {
            return;
        }
        if let Keyboard::Accepted(text) = result {
            let end = text.iter().position(|&u| u == 0).unwrap_or(text.len());
            let text = String::from_utf16_lossy(&text[..end]).trim().to_string();
            if !text.is_empty() {
                self.lan_row = 0;
                self.requests.lan = Some(LanAsk::Typed(text));
            }
        }
        self.screen = Screen::LanServers;
    }

    pub fn keyboard_closed(&mut self, result: Keyboard, data: &Data) {
        if self.screen != Screen::Profile(ProfileStep::Entry) {
            return;
        }
        match result {
            Keyboard::Accepted(text) => match crate::profile_name::from_entry(&text) {
                Some(name) => {
                    // `0x844AD9` as the name found it: an unnamed profile's
                    // is clear, and so is Create's new one: its state 1
                    // resets the whole profile (`0x5346F0`), whose options'
                    // reset (`0x515AA0` on `0x83A9E0`) clears `0x844AD9`
                    // and sets `0x844AD8`, Prompt. The card's setting
                    // stays (ours: one for every profile).
                    let created = self.fresh && self.profile_origin == ProfileOrigin::Create;
                    self.flow_autosave = self.autosave(data) && !created;
                    // A new career's name (state 1's way) is the new
                    // profile's, held once it is made (ours: the current
                    // profile keeps its own until then).
                    if !self.fresh {
                        self.requests.hold = Some(name.clone());
                        self.held_name = Some(name.clone());
                    }
                    self.typed = Some(name);
                    self.profile_focus = 1;
                    if self.flow_autosave && !self.profile_origin.asks_under_autosave() {
                        self.save_name(data, false);
                    } else {
                        self.screen = Screen::Profile(ProfileStep::Confirm);
                    }
                }
                None => self.requests.keyboard = true,
            },
            Keyboard::Cancelled | Keyboard::Failed => {
                self.profile_focus = 1;
                if self.asked {
                    self.screen = Screen::Profile(ProfileStep::Ask);
                } else {
                    self.fresh = false;
                    self.screen = self.profile_return();
                }
            }
        }
    }

    /// A frame at `now`.
    pub fn tick(&mut self, now: u32) -> Tick {
        if let Some((_, at)) = &self.notice {
            if now.wrapping_sub(*at) > NOTICE_TICKS {
                self.notice = None;
            }
        }
        if self.screen != Screen::Splash {
            return Tick::None;
        }
        let mut out = Tick::None;
        for event in self.splash.message(front_end::message::TICK, now) {
            match event {
                SplashEvent::FadeIn => self.ready_at = Some(now),
                SplashEvent::Idle => {
                    // Back to the splash after the intro (ours: its movie
                    // is this install's missing `FMVOpening`).
                    let ready = self.splash.ready;
                    self.splash = Splash::new(now, ready);
                    self.splash.license_mark = now;
                    out = Tick::Attract;
                }
                _ => {}
            }
        }
        out
    }

    fn refuse(&mut self, text: &str, now: u32) {
        self.notice = Some((text.to_string(), now));
    }

    fn settings(&self) -> &Settings {
        &self.remembered.settings
    }

    /// The main menu's highlighted row into the remembered place, the
    /// original's row counted from 1.
    fn remember_main(&mut self) {
        let shown = main_shown();
        self.remembered.main = shown[self.main.min(shown.len() - 1)] as u32 + 1;
    }

    /// The mode screen, its rows built anew (`0x4B2D60`), which clears the
    /// current kind's Lap KO (`quick_race::clear_lap_ko`).
    fn open_modes(&mut self) {
        quick_race::clear_lap_ko(&mut self.remembered.settings);
        self.screen = Screen::Modes;
    }

    /// The track screen, built anew (`0x4E2F30`): the current kind's Lap KO
    /// cleared first (`quick_race::clear_lap_ko`), then the list.
    fn open_tracks(&mut self, data: &Data) {
        quick_race::clear_lap_ko(&mut self.remembered.settings);
        let done = |hash: u32| data.done.contains(&hash);
        let kind = self.settings().kind;
        self.tracks = quick_race_tracks::list(&data.tracks, kind, &data.events, &done);
        let locked: Vec<bool> = self.tracks.iter().map(|row| row.locked).collect();
        let ids: Vec<i16> = self.tracks.iter().map(|row| row.track.id).collect();
        let current = *self.settings().current();
        let (index, track, direction) = quick_race_tracks::initial(
            &locked,
            &ids,
            current.track as i16,
            current.direction,
            false,
        );
        self.track = TrackScreen {
            index,
            pending: quick_race_tracks::Pending::None,
        };
        let row = self.remembered.settings.current_mut();
        row.track = track as u16;
        row.direction = direction;
        self.screen = Screen::Tracks;
    }

    fn selected_track(&self, data: &Data) -> Option<Track> {
        let id = self.settings().current().track as i16;
        data.tracks.iter().find(|t| t.id == id).cloned()
    }

    fn open_options(&mut self, data: &Data) {
        if self.lan_game.flow == crate::lan_screens::Flow::Create {
            return self.open_lan_options(data);
        }
        let track = self
            .selected_track(data)
            .map(|t| t.facts())
            .unwrap_or_default();
        let done = |hash: u32| data.done.contains(&hash);
        let unlocked = quick_race_tracks::unlocked(&data.events, track.id, &done);
        let (rows, _) = quick_race::option_rows(
            &mut self.remembered.settings,
            quick_race::SESSION,
            track,
            unlocked,
        );
        // The first row that takes input (`0x539650(0)`).
        self.option = quick_race::first_option(&rows);
        self.options = rows;
        self.screen = Screen::Options;
    }

    fn open_cars(&mut self, data: &Data) {
        let count = |c: u32| quick_race_cars::count(&data.pool, c);
        let mut category = self.remembered.category;
        if self.customize {
            category = quick_race_cars::customize_category(category, count(2));
        } else if !quick_race_cars::CATEGORY_CYCLE.contains(&category)
            || (matches!(category, 2 | 4 | 8) && count(category) == 0)
        {
            // `0x4EEC90`: a category holding nothing falls back to All Cars.
            category = 3;
        }
        self.remembered.category = category;
        self.cars = quick_race_cars::list(&data.pool, category, 0);
        self.car = quick_race_cars::selected(&data.pool, &self.cars, &self.remembered.car);
        if let Some(&at) = self.cars.get(self.car) {
            self.remembered.car = data.pool[at].handle.clone();
        }
        self.screen = Screen::Cars;
    }

    fn quick_race(&self, data: &Data, manual: bool) -> Option<Exit> {
        let at = *self.cars.get(self.car)?;
        let drift_type = self.selected_track(data).map_or(0, |t| t.drift_type);
        Some(Exit::QuickRace {
            setup: RaceSetup::of(self.settings(), drift_type),
            car: data.pool[at].handle.clone(),
            manual,
        })
    }

    /// One input at `now`.
    pub fn input(&mut self, input: Input, data: &Data, now: u32) -> Option<Exit> {
        use front_end::message as m;
        // The Quit prompt holds the input while it is up (`0x54C050`): its two
        // buttons, BACK its Cancel.
        if let Some(focus) = self.quit {
            match input {
                Input::Left | Input::Right | Input::Up | Input::Down => {
                    self.quit = Some(1 - focus);
                }
                Input::Accept if focus == 0 => return Some(Exit::Quit),
                Input::Accept | Input::Back => self.quit = None,
                _ => {}
            }
            return None;
        }
        // A LAN dialog holds it too (`crate::lan_screens::Dialog`).
        if self.lan_game.dialog.is_some() {
            self.lan_dialog_input(input);
            return None;
        }
        // Gameplay's save question holds it too (`0x49C690`): Yes leaves
        // the page with Save as it is, No and BACK stay on it.
        if let Some((ask, focus)) = self.save_question {
            use crate::fe_screen_sounds::{self as screen, Press, Sound};
            let press = match input {
                Input::Left | Input::Up => Some(Press::Left),
                Input::Right | Input::Down => Some(Press::Right),
                Input::Accept => Some(Press::Accept),
                Input::Back => Some(Press::Back),
                _ => None,
            };
            match input {
                Input::Left | Input::Right | Input::Up | Input::Down => {
                    self.save_question = Some((ask, 1 - focus));
                }
                Input::Accept if focus == 0 => {
                    self.save_question = None;
                    let outcome = self.settings_menu.confirm_back(&mut self.settings);
                    if matches!(
                        outcome,
                        pause_menu::Outcome::Opened(
                            pause_menu::Page::Options | pause_menu::Page::Root
                        )
                    ) {
                        self.screen = Screen::OptionsMain;
                    }
                }
                Input::Accept | Input::Back => self.save_question = None,
                _ => {}
            }
            self.page_sound = match press.and_then(|press| screen::dialog(press, 2, true)) {
                Some(Sound::Menu(action, control)) => Some((action, control)),
                _ => None,
            };
            return None;
        }
        // Customize's question holds the input while it is up.
        if let Some(question) = self.car_question {
            self.car_question_input(question, input, data);
            return None;
        }
        // The prompt opens on any screen past the splash with input (the
        // global Q's gate, `0x558B70`; the splash's help mask is 0), Cancel
        // focused (`0x54C3D0`).
        if input == Input::Quit {
            if !matches!(
                self.screen,
                Screen::Splash | Screen::Transmission | Screen::Profile(_) | Screen::Language
            ) {
                self.quit = Some(1);
            }
            return None;
        }
        match self.screen {
            Screen::Splash => {
                if matches!(input, Input::Accept | Input::Back) {
                    let events = self.splash.message(m::PRESS_ACCEPT, now);
                    if events.contains(&SplashEvent::Advance) {
                        // `MC_Background.fng` is the memory card's, which the
                        // PC's save folder has not: `MC_Main` `0x121`, mode
                        // `0x20` (`0x4F33A0`): with no profile its question,
                        // with one that one loaded (`0x4C5F20`), with two or
                        // more the list to choose from (`0x4A32E0`).
                        self.profile_origin = ProfileOrigin::Boot;
                        self.start_load = false;
                        self.asked = false;
                        let listed = Menu::listed(data);
                        match listed.len() {
                            // Ours: a career named before the profiles'
                            // folders, which is no profile on the card.
                            0 if self.named(data) => self.screen = Screen::Main,
                            0 => self.ask_profile(ProfileOrigin::Boot),
                            1 => {
                                self.typed = Some(listed[0].clone());
                                self.load_now(listed[0].clone());
                            }
                            _ => self.open_list(ListPurpose::Boot, data),
                        }
                    }
                }
            }
            // Each step is remembered as it is made (`0x543D40`: Left and
            // Right write the selection to the screen table, `0x50B8C0`; at
            // a row's end it writes the row it stays on, which the table
            // already holds).
            Screen::Main => match input {
                Input::Left | Input::Right => {
                    let last = main_shown().len() - 1;
                    let at = if input == Input::Left {
                        self.main.saturating_sub(1)
                    } else {
                        (self.main + 1).min(last)
                    };
                    if at != self.main {
                        self.main = at;
                        self.remember_main();
                    }
                }
                Input::Accept => {
                    let at = main_shown()[self.main.min(main_shown().len() - 1)];
                    self.remember_main();
                    let row = front_end::MAIN_ROWS[at];
                    match row.action {
                        // `0x4AED80`: Career's own screen (`0x537980`).
                        MainAction::Career => self.open_start_career(),
                        MainAction::QuickRace => self.open_modes(),
                        MainAction::Customize => self.open_customize(data),
                        // `0x4C58B0` clears the library's `0x100`.
                        MainAction::ProfileManager => {
                            self.card.auto_yes = false;
                            self.screen = Screen::ProfileManager;
                        }
                        // `0x4B6230`: the Options' row of seven.
                        MainAction::Options => self.screen = Screen::OptionsMain,
                        // Session `0x200` and the server list.
                        MainAction::Lan => {
                            self.lan = LanView::default();
                            self.lan_row = 0;
                            self.requests.lan = Some(LanAsk::List);
                            self.screen = Screen::LanServers;
                        }
                        action => {
                            if let Some(text) = front_end::refusal(action) {
                                self.refuse(text, now);
                            }
                        }
                    }
                }
                _ => {}
            },
            // `0x543D40` steps the row and writes the selection to the
            // screen table (`0x50B8C0`); Accept runs the row's action, BACK
            // the main menu (`0x4AF2F7`: `0x537980`).
            Screen::StartCareer => match input {
                Input::Left | Input::Right => {
                    let last = front_end::start_rows(self.named(data), data.started).len() - 1;
                    self.start_row = if input == Input::Left {
                        self.start_row.saturating_sub(1)
                    } else {
                        (self.start_row + 1).min(last)
                    };
                    self.remembered.start = self.start_row as u32 + 1;
                }
                Input::Accept => return self.start_accept(data),
                Input::Back => self.screen = Screen::Main,
                _ => {}
            },
            Screen::Modes => match input {
                Input::Left | Input::Right => {
                    let last = self.modes_rows().len() - 1;
                    let at = if input == Input::Left {
                        self.mode.saturating_sub(1)
                    } else {
                        (self.mode + 1).min(last)
                    };
                    if at != self.mode {
                        self.mode = at;
                        self.remembered.mode = at as u32 + 1;
                    }
                }
                // Create Game's modes (`0x4B2D60` in session `0x200`):
                // the kind into the game's record (`0x850088`; the Quick
                // Race record's own `select_kind` returns at once in an
                // online session), then the tracks.
                Input::Accept if self.lan_game.flow == crate::lan_screens::Flow::Create => {
                    let rows = self.modes_rows();
                    let row = rows[self.mode.min(rows.len() - 1)];
                    self.remembered.settings.kind = row.kind.min(12);
                    self.lan_game.options.kind = row.kind.min(12);
                    if row.kind == kind::OUTRUN {
                        // No track screen: the game draws one of the four
                        // (`0x4B2A80`), here as each race starts
                        // (`lan_outrun::next_track`).
                        let track = crate::lan_outrun::TRACKS[0];
                        self.remembered.settings.current_mut().track = track as u16;
                        self.open_lan_options(data);
                    } else {
                        self.open_tracks(data);
                    }
                }
                Input::Back if self.lan_game.flow == crate::lan_screens::Flow::Create => {
                    self.lan_game.flow = crate::lan_screens::Flow::None;
                    self.open_lan_lobby();
                }
                Input::Accept => {
                    self.remembered.mode = self.mode as u32 + 1;
                    let row = modes_shown()[self.mode.min(modes_shown().len() - 1)];
                    quick_race::select_kind(
                        &mut self.remembered.settings,
                        quick_race::SESSION,
                        row.kind,
                    );
                    // Free Run's own Accept (`0x4B2CF0`) then sets its
                    // track, 4000 forward: Bayview's free roam.
                    if row.kind == kind::FREE_RUN {
                        quick_race::free_run_track(&mut self.remembered.settings);
                    }
                    match quick_race::forward(QrScreen::ModeSelect, row.kind) {
                        QrScreen::TrackSelect => self.open_tracks(data),
                        QrScreen::CarSelect => self.open_cars(data),
                        _ => {}
                    }
                }
                Input::Back => self.screen = Screen::Main,
                _ => {}
            },
            Screen::Tracks => {
                let message = match input {
                    Input::Left => m::LEFT,
                    Input::Right => m::RIGHT,
                    Input::Accept => m::ACCEPT,
                    Input::Back => m::BACK,
                    _ => return None,
                };
                if input == Input::Accept {
                    if let Some(row) = self.tracks.get(self.track.index) {
                        if !row.locked && !(data.held)(&row.track.region) {
                            self.refuse("This track's region is not on the Vita", now);
                            return None;
                        }
                    }
                }
                match self.track.message(message, &self.tracks) {
                    TrackStep::Moved(id, direction) => {
                        let row = self.remembered.settings.current_mut();
                        row.track = id as u16;
                        row.direction = direction;
                    }
                    TrackStep::Dim => match self.track.message(m::NAVIGATE, &self.tracks) {
                        TrackStep::Forward => self.open_options(data),
                        TrackStep::Back => self.open_modes(),
                        _ => {}
                    },
                    _ => {}
                }
            }
            Screen::Options => match input {
                // Greyed rows passed, held at the ends (`0x5390E0`).
                Input::Up => {
                    self.option = quick_race::step_option(&self.options, self.option, false)
                }
                Input::Down => {
                    self.option = quick_race::step_option(&self.options, self.option, true)
                }
                Input::Left | Input::Right => {
                    if let Some(row) = self.options.get(self.option).filter(|row| row.enabled) {
                        let message = if input == Input::Left {
                            m::LEFT
                        } else {
                            m::RIGHT
                        };
                        quick_race::edit(
                            &mut self.remembered.settings,
                            quick_race::SESSION,
                            row.row,
                            message,
                        );
                        // Lap KO enables or disables the laps' row.
                        let ko = self.settings().current().lap_ko != 0;
                        for admitted in &mut self.options {
                            if admitted.row == OptionRow::Laps
                                && self.remembered.settings.kind == kind::CIRCUIT
                            {
                                admitted.enabled = !ko;
                            }
                        }
                    }
                }
                Input::Accept => self.open_cars(data),
                // The track screen built anew (`0x4B2AF0`, `0x4E2F30`).
                Input::Back => self.open_tracks(data),
                _ => {}
            },
            Screen::Cars => match input {
                // A LAN flow's car (`crate::lan_screens::Flow`): Create
                // Game's hosts with it, Select Car's keeps it; Select Car's
                // BACK goes back to LAN Main; no Customize in either.
                Input::Accept
                    if self.lan_game.flow != crate::lan_screens::Flow::None
                        && !self.cars.is_empty() =>
                {
                    self.lan_car_chosen(data);
                }
                Input::Back if self.lan_game.flow == crate::lan_screens::Flow::SelectCar => {
                    self.lan_game.flow = crate::lan_screens::Flow::None;
                    self.screen = Screen::LanMain;
                }
                Input::Reset if self.lan_game.flow != crate::lan_screens::Flow::None => {}
                Input::Left | Input::Right => {
                    let message = if input == Input::Left {
                        m::LEFT
                    } else {
                        m::RIGHT
                    };
                    let (at, moved) = quick_race_cars::step(self.car, self.cars.len(), message);
                    if moved {
                        self.car = at;
                        self.remembered.car = data.pool[self.cars[at]].handle.clone();
                    }
                }
                Input::Previous | Input::Next => {
                    let message = if input == Input::Previous {
                        quick_race_cars::CATEGORY_PREVIOUS
                    } else {
                        quick_race_cars::CATEGORY_NEXT
                    };
                    let count = |c: u32| quick_race_cars::count(&data.pool, c);
                    let category = if self.customize {
                        quick_race_cars::step_customize_category(
                            self.remembered.category,
                            message,
                            count(2),
                        )
                    } else {
                        quick_race_cars::step_category(self.remembered.category, message, &count).0
                    };
                    self.remembered.category = category;
                    self.open_cars(data);
                }
                // `0x4FC2FC`: no My Cars slot free refuses any car, a My
                // Cars car's edit too.
                Input::Accept if self.customize && !data.my_cars_free => {
                    self.car_question = Some(CarQuestion::no_slot(data));
                }
                Input::Accept if self.customize && !self.cars.is_empty() => {
                    let at = self.cars[self.car];
                    return Some(Exit::Customize {
                        car: data.pool[at].handle.clone(),
                        quick: false,
                    });
                }
                // BUTTON1 (`0x4FCA2F`): the latch cleared on any car
                // (`0x4FCA38`), then a My Cars car's Delete Tuned Car.
                Input::Reset if self.customize => {
                    self.requests.clear_pending = true;
                    if self
                        .cars
                        .get(self.car)
                        .is_some_and(|&at| data.pool[at].category == 2)
                    {
                        self.car_question = Some(CarQuestion::Delete { focus: 1 });
                    }
                }
                // BACK (`0x4B22C0`): a change latched is the save point
                // `0x42` before the main menu (`shop_saves`), Autosave
                // saving and Prompt asking; the latch cleared either way.
                Input::Back if self.customize => {
                    let mut latch = data.my_cars_pending;
                    let follows = crate::shop_saves::follows(
                        crate::shop_saves::Leave::CustomizeCars,
                        false,
                        &mut latch,
                    );
                    let mode = crate::savegame::Mode::from_setting(
                        self.settings.get(pause_menu::Key::SaveMode),
                    );
                    let action = crate::savegame::at(mode, crate::savegame::Point::CustomizeCars);
                    match (follows, action) {
                        (
                            crate::shop_saves::Follows::SavePoint(_),
                            crate::savegame::Action::Ask,
                        ) => {
                            self.save_name = data.active.as_deref().map(|key| {
                                crate::profiles::pc_name(key).unwrap_or(key).to_string()
                            });
                            self.car_question = Some(CarQuestion::Save { focus: 1 });
                            return None;
                        }
                        (
                            crate::shop_saves::Follows::SavePoint(_),
                            crate::savegame::Action::Save,
                        ) => self.requests.save_my_cars = true,
                        _ => {}
                    }
                    self.leave_customize();
                }
                // BUTTON1 on Quick Race's car screen (`0x4FC1F0`, session
                // 2): a sponsor's or a career's car refuses it
                // (`0x503590`, `0x516340`), no My Cars slot free the "too
                // many" question (`0x5165E0`), else All Cars remembered
                // and the car into the garage (`0x552CC0(2)`).
                Input::Reset if !self.customize && !self.cars.is_empty() => {
                    let at = self.cars[self.car];
                    if matches!(data.pool[at].category, 4 | 8) {
                        return None;
                    }
                    if !data.my_cars_free {
                        self.car_question = Some(CarQuestion::no_slot(data));
                        return None;
                    }
                    self.remembered.category = 3;
                    return Some(Exit::Customize {
                        car: data.pool[at].handle.clone(),
                        quick: true,
                    });
                }
                Input::Accept if !self.cars.is_empty() => {
                    // Options > Player > Ask for Transmission (`0x83AA6A`).
                    let ask = self.settings.on(pause_menu::Key::AskForTransmission);
                    match quick_race_cars::accept(true, self.settings().kind, ask) {
                        Accept::Start => return self.quick_race(data, data.manual),
                        Accept::AskTransmission => {
                            self.transmission = quick_race_cars::TRANSMISSION_FOCUS;
                            self.screen = Screen::Transmission;
                        }
                        Accept::Wait => {}
                    }
                }
                Input::Back => match quick_race::back(QrScreen::CarSelect, self.settings().kind) {
                    // Each screen built anew (`0x4FA470`): the options'
                    // cursor on their first row again.
                    QrScreen::ModeSelect => self.open_modes(),
                    QrScreen::TrackSelect => self.open_tracks(data),
                    _ => self.open_options(data),
                },
                _ => {}
            },
            Screen::Transmission => match input {
                Input::Up | Input::Down | Input::Left | Input::Right => {
                    self.transmission = 1 - self.transmission.min(1)
                }
                Input::Accept => return self.quick_race(data, self.transmission == 0),
                Input::Back => self.screen = Screen::Cars,
                _ => {}
            },
            Screen::Profile(step) => return self.profile_input(step, input, data),
            // A row disabled is stepped over (`0x51F9F0`, `0x51FAC0`) and
            // refuses Accept (`0x52F510`): Save with none named (`0x4A9360`).
            Screen::ProfileManager => match input {
                Input::Left | Input::Right => {
                    let named = self.named(data);
                    let last = front_end::PROFILE_ROWS.len() - 1;
                    let mut at = self.manager;
                    loop {
                        let next = if input == Input::Left {
                            at.checked_sub(1)
                        } else {
                            (at < last).then_some(at + 1)
                        };
                        let Some(next) = next else { break };
                        at = next;
                        if front_end::profile_row_enabled(front_end::PROFILE_ROWS[at].action, named)
                        {
                            self.manager = at;
                            break;
                        }
                    }
                }
                Input::Accept => self.manager_accept(data),
                // `0x4D9800` on BACK: `0x100` set again under Autosave.
                Input::Back => {
                    if self.autosave(data) {
                        self.card.auto_yes = true;
                    }
                    self.screen = Screen::Main;
                }
                _ => {}
            },
            Screen::ProfileList(purpose) => self.list_input(purpose, input, data),
            Screen::OptionsMain => match input {
                Input::Left => self.options_row = self.options_row.saturating_sub(1),
                Input::Right => {
                    let last = options_rows(self.lan_game.in_options).len() - 1;
                    self.options_row = (self.options_row + 1).min(last)
                }
                Input::Accept => {
                    let rows = options_rows(self.lan_game.in_options);
                    let row = rows[self.options_row.min(rows.len() - 1)];
                    match row.page {
                        Some(page) => {
                            self.settings_menu.open_at(page);
                            self.screen = Screen::OptionsPage;
                        }
                        // `0x4B6230`'s Credits: `Credits.fng` pushed.
                        None if row.label == CREDITS_LABEL => {
                            self.credits_at = now;
                            self.screen = Screen::Credits;
                        }
                        // Its EA GAMES TRAX: `EA_Trax_Jukebox.fng`.
                        None if row.label == TRAX_LABEL => {
                            self.trax = Some(crate::trax_screen::Page::new(
                                crate::trax_screen::options_of(&self.settings),
                            ));
                            self.screen = Screen::Trax;
                        }
                        // Every row opens a page or a screen.
                        None => {}
                    }
                }
                // LAN Main's Options (`0x4BC760`) back to LAN Main.
                Input::Back if self.lan_game.in_options => {
                    self.lan_game.in_options = false;
                    self.options_row = 0;
                    self.screen = Screen::LanMain;
                }
                Input::Back => self.screen = Screen::Main,
                _ => {}
            },
            Screen::OptionsPage => self.page_input(input, now),
            // Back, `Credits.fng`'s one key (its help bar's mask `0x401`).
            Screen::Credits => {
                if input == Input::Back {
                    self.screen = Screen::OptionsMain;
                }
            }
            Screen::Trax => self.trax_input(input, now),
            Screen::LanServers => match input {
                Input::Up => self.lan_row = self.lan_row.saturating_sub(1),
                Input::Down => {
                    self.lan_row = (self.lan_row + 1).min(self.lan.servers.saturating_sub(1))
                }
                Input::Accept if !self.lan.session && self.lan_row < self.lan.servers => {
                    self.requests.lan = Some(LanAsk::Join(self.lan_row));
                }
                // BUTTON1, Host LAN Server: its name box.
                Input::Reset => {
                    self.requests.lan_keyboard = true;
                    self.screen = Screen::LanName;
                }
                Input::Back if self.lan.session => {
                    self.lan_row = 0;
                    self.requests.lan = Some(LanAsk::Leave);
                }
                Input::Back => {
                    self.requests.lan = Some(LanAsk::Off);
                    self.screen = Screen::Main;
                }
                _ => {}
            },
            // The keyboard holds the pad; its answer comes by
            // [`Menu::lan_keyboard_closed`].
            Screen::LanName => {}
            // LAN Main (`0x4BC7B0`): its icons, ACCEPT the row's screen,
            // BACK the question of leaving LAN mode (I: its words the
            // original's, `OL_MSG_LAN_CONFIRM_EXIT` and, hosting,
            // `_SERVER_MODE`).
            Screen::LanMain => {
                use crate::lan_screens::{self as lan, text, Dialog, Flow, MainAction, Then};
                let last = lan::MAIN_ROWS.len() - 1;
                match input {
                    Input::Left => {
                        self.lan_game.main_row = self.lan_game.main_row.saturating_sub(1)
                    }
                    Input::Right => self.lan_game.main_row = (self.lan_game.main_row + 1).min(last),
                    Input::Accept => {
                        match lan::MAIN_ROWS[self.lan_game.main_row.min(last)].action {
                            MainAction::Lobby => self.open_lan_lobby(),
                            MainAction::SelectCar => {
                                self.lan_game.flow = Flow::SelectCar;
                                self.customize = false;
                                self.open_cars(data);
                            }
                            MainAction::Options => {
                                self.lan_game.in_options = true;
                                self.options_row = 0;
                                self.screen = Screen::OptionsMain;
                            }
                        }
                    }
                    Input::Back => {
                        let words = if self.lan_game.hosting {
                            text::CONFIRM_EXIT_SERVER
                        } else {
                            text::CONFIRM_EXIT
                        };
                        self.lan_game.dialog = Some(Dialog::question(words, Then::ExitLan));
                    }
                    _ => {}
                }
            }
            Screen::LanLobby => {
                let warn = self.settings.on(pause_menu::Key::BadConnectionWarning);
                let asks = &mut self.requests.lan_game;
                let step = self.lan_game.lobby_input(input, warn, asks);
                self.lobby_step(step);
            }
            // LEFT and RIGHT the row's value, kept at once; ACCEPT, "Apply
            // Filter", and BACK the lobby, its games asked for by them
            // (`0x4A0C30`).
            Screen::LanFilters => match input {
                Input::Accept | Input::Back => self.open_lan_lobby(),
                _ => self.lan_row_input(input),
            },
            // The keyboard holds the pad; ACCEPT after a cancel opens it
            // again, BACK the lobby.
            Screen::LanPassword => match input {
                Input::Accept if self.lan_game.typing.is_some() => {
                    self.requests.lan_keyboard = true;
                }
                Input::Back => {
                    self.lan_game.typing = None;
                    self.screen = Screen::LanLobby;
                }
                _ => {}
            },
            Screen::LanOptions => self.lan_options_input(input, data),
            // "Chat Here" and Send Private Message open the keyboard.
            Screen::LanRoom => {
                let typing = self.lan_game.typing;
                self.lan_game.room_input(input, &mut self.requests.lan_game);
                if typing.is_none() && self.lan_game.typing.is_some() {
                    self.requests.lan_keyboard = true;
                }
                self.lan_views();
            }
            // BACK to the room (`0x4F26F0`'s and `0x4F2600`'s).
            Screen::LanViewTrack | Screen::LanViewCar => {
                if input == Input::Back {
                    self.lan_game.viewing = None;
                    self.lan_views();
                }
            }
            // Each move shows its language (the row's value, which
            // `main.rs` loads); Accept keeps it and writes the settings
            // file, the answer recorded; BACK has nowhere to go.
            Screen::Language => {
                let last = crate::language::OFFERED.len() - 1;
                match input {
                    Input::Left => self.language_row = self.language_row.saturating_sub(1),
                    Input::Right => self.language_row = (self.language_row + 1).min(last),
                    Input::Accept => {
                        self.screen = self.after_language;
                        self.requests.settings = true;
                    }
                    _ => {}
                }
                self.settings
                    .set(pause_menu::Key::Language, self.language_row as f32);
            }
        }
        None
    }

    /// The Profile Manager's Accept, each row the memory card's flow
    /// (`0x4A3100`): Create `0x861` (mode `0x60`: with a profile named
    /// state 1, the loss, then the name; with none state 2, the question),
    /// Load `0xC11` and Delete `0x831` the list ("No profiles were found."
    /// with none), Save `0x4A51` the save's confirm with the profile's name
    /// (mode `0x50`; the row disabled with none named, `0x4A9360`).
    fn manager_accept(&mut self, data: &Data) {
        use front_end::ProfileAction;
        let action = front_end::PROFILE_ROWS[self.manager].action;
        if !front_end::profile_row_enabled(action, self.named(data)) {
            return;
        }
        self.profile_focus = 1;
        self.fresh = false;
        self.asked = false;
        self.start_load = false;
        match action {
            ProfileAction::Create => {
                self.typed = None;
                if self.named(data) {
                    self.profile_origin = ProfileOrigin::Create;
                    self.screen = Screen::Profile(ProfileStep::Warn);
                } else {
                    self.ask_profile(ProfileOrigin::Create);
                }
            }
            ProfileAction::Load => {
                self.profile_origin = ProfileOrigin::Load;
                self.open_list(ListPurpose::Load, data);
            }
            ProfileAction::Delete => {
                self.profile_origin = ProfileOrigin::Delete;
                self.open_list(ListPurpose::Delete, data);
            }
            ProfileAction::Save => {
                self.profile_origin = ProfileOrigin::Save;
                self.flow_autosave = self.autosave(data);
                self.typed = self.held_name.clone().or_else(|| data.active.clone());
                self.screen = Screen::Profile(ProfileStep::Confirm);
            }
        }
    }

    /// The profiles `MC_List` lists (`0x4E90F1`): a name of fewer than 8
    /// characters with no space; a PC profile's by its own name (ours: the
    /// port's ` (PC)` mark aside).
    pub fn listed(data: &Data) -> Vec<String> {
        data.profiles
            .iter()
            .filter(|name| list_takes(name))
            .cloned()
            .collect()
    }

    /// The profile list (`0x4A32E0`), its first row focused (`0x4D6D50`
    /// and the fill at `0xC98356BA` set no row); with none listed, "No
    /// profiles were found." (`0x4F33A0`, `0x4A3BF0`), OK alone.
    fn open_list(&mut self, purpose: ListPurpose, data: &Data) {
        self.profile_row = 0;
        self.profile_focus = 1;
        self.screen = if Menu::listed(data).is_empty() {
            Screen::Profile(ProfileStep::NoneFound)
        } else {
            Screen::ProfileList(purpose)
        };
    }

    /// The profile list's input (`0x4BEA30` for the pick): Load's, and the
    /// boot's, with a profile named asks the loss first, with none loads at
    /// once; Delete's goes to the library, which asks. BACK leaves to the
    /// screen that asked (`0x8867412D` to `MC_Main`).
    fn list_input(&mut self, purpose: ListPurpose, input: Input, data: &Data) {
        let listed = Menu::listed(data);
        let count = listed.len();
        match input {
            Input::Up => self.profile_row = self.profile_row.saturating_sub(1),
            Input::Down => self.profile_row = (self.profile_row + 1).min(count.saturating_sub(1)),
            Input::Accept => {
                let Some(name) = listed.get(self.profile_row).cloned() else {
                    return;
                };
                self.profile_focus = 1;
                self.typed = Some(name.clone());
                // At boot no profile is held yet in the original (the
                // port's last one is): the pick loads.
                match purpose {
                    ListPurpose::Load if self.named(data) => {
                        self.screen = Screen::Profile(ProfileStep::LoadLose);
                    }
                    ListPurpose::Boot | ListPurpose::Load => self.load_now(name),
                    ListPurpose::Delete => self.screen = Screen::Profile(ProfileStep::DeleteAsk),
                }
            }
            Input::Back => self.screen = self.profile_return(),
            _ => {}
        }
    }

    /// The library's load (`0x4C5F20`, op 6): "Load complete." after.
    fn load_now(&mut self, name: String) {
        self.requests.load = Some(name);
        self.profile_focus = 1;
        self.screen = Screen::Profile(ProfileStep::Done(Card::Loaded));
    }

    /// A settings page's input, the pause menu's own (`pause_menu::Menu::
    /// handle`): out of a top page back to the Options' row; X on a
    /// binding's row asks `main.rs` to wait for its input, SQUARE on a
    /// driving binding's clears it; Save Game Now is not on the page.
    fn page_input(&mut self, input: Input, now: u32) {
        use fe_sounds::{Action, Control};
        use pause_menu::{Outcome, Page};
        let page = self.settings_menu.page();
        let selected = self.settings_menu.selected();
        if input == Input::Reset && matches!(page, Page::Bindings | Page::DragBindings) {
            self.requests.clear = Some((page, selected));
            self.page_sound = Some((Action::Select, Control::Generic));
            return;
        }
        let buttons = pause_menu::Buttons {
            up: input == Input::Up,
            down: input == Input::Down,
            left: input == Input::Left,
            right: input == Input::Right,
            cross: input == Input::Accept,
            square: input == Input::Reset,
            back: input == Input::Back,
        };
        let list_len = match page {
            Page::Bindings | Page::DragBindings => crate::pad_bindings::ACTION_COUNT,
            Page::MenuBindings => crate::pad_bindings::MENU_ACTION_COUNT,
            _ => 0,
        };
        let focused = self.settings_menu.focused_setting();
        let outcome = self
            .settings_menu
            .handle(buttons, &mut self.settings, list_len);
        // A setting row's LEFT, RIGHT and X are its widget's (`UI_Options`,
        // `0x49C690` over `0x556020`), whether the setting changed or not.
        use crate::fe_screen_sounds::{self as screen, Press, Sound};
        let press = [
            (buttons.left, Press::Left),
            (buttons.right, Press::Right),
            (buttons.cross, Press::Accept),
        ]
        .into_iter()
        .find_map(|(on, press)| on.then_some(press));
        if let (Some(key), Some(press), Outcome::Nothing | Outcome::Changed { .. }) =
            (focused, press, &outcome)
        {
            if matches!(outcome, Outcome::Changed { .. }) {
                self.requests.settings = true;
            }
            let widget = screen::setting_widget(key.spec().kind, self.settings.get(key));
            self.page_sound = match screen::widget_menu(press, widget) {
                Some(Sound::Menu(action, control)) => Some((action, control)),
                _ => None,
            };
            return;
        }
        // A page of settings is a widget menu (`0x556020`): UP and DOWN on
        // control 7, every press, held at an end (`0x5390E0`,
        // `Menu::holds_at_ends`) or not.
        let widget_page = screen::widget_page(self.settings_menu.entries(page));
        self.page_sound = match outcome {
            Outcome::Moved | Outcome::Nothing if widget_page && (buttons.up || buttons.down) => {
                let press = if buttons.up { Press::Up } else { Press::Down };
                match screen::widget_menu(press, screen::Widget::Button) {
                    Some(Sound::Menu(action, control)) => Some((action, control)),
                    _ => None,
                }
            }
            Outcome::Nothing => None,
            Outcome::Moved => Some((
                if buttons.up { Action::Up } else { Action::Down },
                Control::Generic,
            )),
            Outcome::Opened(Page::Options | Page::Root) => {
                self.screen = Screen::OptionsMain;
                Some((Action::Back, Control::Generic))
            }
            Outcome::Opened(_) => Some((
                if buttons.back {
                    Action::Back
                } else {
                    Action::Select
                },
                Control::Generic,
            )),
            Outcome::Changed { key, .. } => {
                self.requests.settings = true;
                let control = match key.spec().kind {
                    pause_menu::Kind::Slider { .. } => Control::Slider,
                    _ => Control::Toggle,
                };
                let action = if buttons.cross {
                    Action::Select
                } else if buttons.left {
                    Action::Left
                } else {
                    Action::Right
                };
                Some((action, control))
            }
            Outcome::PageReset(_) => {
                self.requests.settings = true;
                Some((Action::Select, Control::Generic))
            }
            Outcome::Picked { page, index } => {
                if matches!(
                    page,
                    Page::Bindings | Page::DragBindings | Page::MenuBindings
                ) {
                    self.requests.capture = Some((page, index));
                }
                Some((Action::Select, Control::Generic))
            }
            // Not on the front end's Gameplay page (`Menu::front_end`).
            Outcome::SaveNow => {
                self.refuse("Save Game Now: the career's, in the game", now);
                Some((Action::Wrong, Control::Generic))
            }
            // Save moved on Gameplay (`0x49C690`): its question, opened on
            // No (`0x54C3D0`), with no sound of its own.
            Outcome::AskSave(ask) => {
                self.save_question = Some((ask, 1));
                None
            }
            // The pause's alone (`Menu::front_end`).
            Outcome::Marked { .. } | Outcome::Resume | Outcome::NewCareer | Outcome::Exit => None,
        };
    }

    /// The menu as an input finds it, for [`Menu::sound`].
    pub fn moment(&self) -> Moment {
        Moment {
            screen: self.screen,
            quit: self.quit,
            focus: [
                self.main,
                self.mode,
                self.track.index,
                self.option,
                self.car,
                self.transmission,
                self.profile_focus,
                self.manager,
                self.profile_row,
                self.options_row,
                self.language_row,
                self.start_row,
            ],
            remembered: self.remembered.clone(),
            notice: self.notice.as_ref().map(|(_, at)| *at),
        }
    }

    /// The front end's sound for `input` (item 38, `fe_sounds`), the menu
    /// `before` it and whether it ended the front end: a refusal WRONG, a
    /// screen or a race opened SELECT, a screen left BACK, the splash's
    /// press START, the Quit prompt's opening nothing, a move its
    /// direction on the screen's control; nothing when nothing changed.
    /// Which control a screen is, is ours, as the runtime pages' are: the
    /// main menu's, the modes' and the tracks' icon rows `ICONSCROLLER`,
    /// the cars' `CARSEL` (`0x50CF40`'s own LEFT and RIGHT), the options'
    /// choices `TOGGLE`, the rest `GENERIC`.
    pub fn sound(
        &mut self,
        before: &Moment,
        input: Input,
        exited: bool,
    ) -> Option<(fe_sounds::Action, fe_sounds::Control)> {
        use fe_sounds::{Action, Control};
        // A settings page chose its own (the pause menu's controls).
        if let Some(sound) = self.page_sound.take() {
            return Some(sound);
        }
        let after = self.moment();
        if after.notice.is_some() && after.notice != before.notice {
            return Some((Action::Wrong, Control::Generic));
        }
        if exited {
            return Some((Action::Select, Control::Generic));
        }
        match (before.quit, after.quit) {
            // The help bar's Quit opens its question with no sound
            // (`0x55DE00`'s bit 1; `fe_screen_sounds`).
            (None, Some(_)) => return None,
            (Some(_), None) if input == Input::Back => {
                return Some((Action::Back, Control::Generic))
            }
            (Some(_), None) => return Some((Action::Select, Control::Generic)),
            _ => {}
        }
        if after.screen != before.screen {
            return Some(match (before.screen, input) {
                (Screen::Splash, _) => (Action::Start, Control::Generic),
                (_, Input::Back) => (Action::Back, Control::Generic),
                _ => (Action::Select, Control::Generic),
            });
        }
        // Quick Race's track, car and options screens
        // (`fe_screen_sounds::quick_race_select`, `quick_race_options`):
        // a press on the screen it leaves its screen as it was.
        if before.quit.is_none() && after.quit.is_none() {
            use crate::fe_screen_sounds::{self as screen, Press, Sound};
            let press = match input {
                Input::Up => Press::Up,
                Input::Down => Press::Down,
                Input::Left => Press::Left,
                Input::Right => Press::Right,
                Input::Accept => Press::Accept,
                Input::Back => Press::Back,
                Input::Previous => Press::Previous,
                Input::Next => Press::Next,
                Input::Reset | Input::Quit | Input::Head(_) => Press::Ready,
            };
            let sound = match after.screen {
                Screen::Tracks | Screen::Cars => Some(screen::quick_race_select(press)),
                Screen::Options => {
                    let active = self.options.get(self.option).is_some_and(|row| row.enabled);
                    Some(screen::quick_race_options(press, active))
                }
                Screen::LanOptions | Screen::LanFilters => {
                    let active = self
                        .lan_game
                        .option_rows
                        .get(self.lan_game.option)
                        .is_some_and(|row| row.enabled);
                    Some(screen::quick_race_options(press, active))
                }
                _ => None,
            };
            if let Some(sound) = sound.filter(|_| press != Press::Ready) {
                return match sound {
                    Some(Sound::Menu(action, control)) => Some((action, control)),
                    _ => None,
                };
            }
        }
        if after == *before {
            return None;
        }
        let control = match (after.quit, after.screen, input) {
            (Some(_), ..) => Control::Generic,
            (
                None,
                Screen::Main
                | Screen::StartCareer
                | Screen::Modes
                | Screen::ProfileManager
                | Screen::OptionsMain
                | Screen::Language
                | Screen::LanMain,
                _,
            ) => Control::IconScroller,
            _ => Control::Generic,
        };
        let action = match input {
            Input::Up => Action::Up,
            Input::Down => Action::Down,
            Input::Left => Action::Left,
            Input::Right => Action::Right,
            Input::Accept => Action::Select,
            Input::Back => Action::Back,
            Input::Previous => Action::LTrigger,
            Input::Next => Action::RTrigger,
            Input::Reset | Input::Quit | Input::Head(_) => return None,
        };
        Some((action, control))
    }

    /// `0x4F3780`'s answers: Yes is `BUTTON1`, a report's one button its
    /// Accept. BACK (`0x4FB8F0` on `0x911AB364`) leaves `MC_Main` as No
    /// does (`0x8867412D`), only from its own questions (the library's
    /// hold it, `+0x18`) and only where the call lets it
    /// ([`ProfileOrigin::back_leaves`]).
    fn profile_input(&mut self, step: ProfileStep, input: Input, data: &Data) -> Option<Exit> {
        let library = matches!(
            step,
            ProfileStep::DeleteAsk | ProfileStep::Overwrite | ProfileStep::Done(_)
        );
        let one_button = matches!(step, ProfileStep::Done(_) | ProfileStep::NoneFound);
        let yes = match input {
            Input::Up | Input::Down | Input::Left | Input::Right => {
                if !one_button {
                    self.profile_focus = 1 - self.profile_focus.min(1);
                }
                return None;
            }
            Input::Accept => one_button || self.profile_focus == 0,
            Input::Back if !library && self.profile_origin.back_leaves() => false,
            _ => return None,
        };
        match step {
            // State 1: Yes, a new career and the name for it (`0x52A460(1)`,
            // state 3); No, out.
            ProfileStep::Warn if yes => {
                self.fresh = true;
                self.screen = Screen::Profile(ProfileStep::Entry);
                self.requests.keyboard = true;
            }
            ProfileStep::Warn => self.screen = self.profile_return(),
            // Kind `0x6000000`: Yes, the load (`+0x10` 6); No, out.
            ProfileStep::LoadLose if yes => {
                let name = self.typed.clone().unwrap_or_default();
                self.load_now(name);
            }
            ProfileStep::LoadLose => self.screen = self.profile_return(),
            // The library's: Yes, deleted (`0x4A99A0`); No, out (`0x4C63C0`
            // op 7: `0x8867412D`).
            ProfileStep::DeleteAsk if yes => {
                self.requests.delete = self.typed.clone();
                self.screen = Screen::Profile(ProfileStep::Done(Card::Deleted));
            }
            ProfileStep::DeleteAsk => self.screen = self.profile_return(),
            // State 2: Yes, the name (`0x556490`); No, out with no profile
            // (`0x55DDA0`), and from Career no career started (`0x4AF2C0`).
            ProfileStep::Ask if yes => {
                self.screen = Screen::Profile(ProfileStep::Entry);
                self.requests.keyboard = true;
            }
            ProfileStep::Ask => self.screen = self.profile_return(),
            // The keyboard holds the input while it is up.
            ProfileStep::Entry => {}
            // State 5: Yes writes it (state 6, `0x4D9AB0`); No leaves it
            // named in memory, unsaved, and from Career goes on in with it
            // (`0x1000`, `0x4FD5F5`: `0x461A18EE`).
            ProfileStep::Confirm | ProfileStep::Overwrite if yes => {
                self.save_name(data, step == ProfileStep::Overwrite);
            }
            // Career's new career (state 1's way, its snapshot taken and the
            // career reset at the Yes, `0x4F38D9`, `0x4F38F1`) with its
            // name held at the Accept (`0x502F40`): No keeps the new career
            // in memory, unsaved, the snapshot dropped (`0x461A18EE`:
            // `0x5032C0`), and goes in with it. Create's (`0x861`, no
            // `0x1000`) restores the snapshot (`0x5347C0`): the profile as
            // it was, nothing kept.
            ProfileStep::Confirm if self.fresh && self.profile_origin == ProfileOrigin::Career => {
                self.fresh = false;
                let name = self.typed.clone().unwrap_or_default();
                self.held_name = Some(name.clone());
                self.requests.new_career = Some(name);
                self.screen = self.profile_return();
                return Some(Exit::Career);
            }
            // The library's overwrite question's No: the confirm again, or
            // the save again where Autosave holds (`Menu::overwrite_refused`).
            ProfileStep::Overwrite => self.overwrite_refused(data),
            ProfileStep::Confirm => {
                let fresh = std::mem::take(&mut self.fresh);
                self.screen = self.profile_return();
                if self.profile_origin == ProfileOrigin::Career && !fresh {
                    return Some(Exit::Career);
                }
            }
            ProfileStep::Done(card) => return self.card_continue(card, data),
            ProfileStep::NoneFound => self.screen = self.profile_return(),
        }
        None
    }

    /// A report's Continue: where the call goes when the library is done.
    /// A load from Career goes in (`0x461A18EE`, `0x4AF310`), and a save
    /// from it; a delete reopens the list (`0x4A99A0`: `0x5A051729`, mode
    /// `0x30` again); a save's failure asks the confirm again; the rest
    /// out.
    fn card_continue(&mut self, card: Card, data: &Data) -> Option<Exit> {
        // Into the career from Career's screen, which stays under it should
        // the career's save refuse to load (`main.rs`'s check).
        let into = match card {
            Card::Loaded => self.profile_origin == ProfileOrigin::Load && self.start_load,
            Card::Saved => self.profile_origin == ProfileOrigin::Career,
            _ => false,
        };
        if into {
            self.screen = self.profile_return();
            return Some(Exit::Career);
        }
        match card {
            Card::Deleted => {
                self.open_list(ListPurpose::Delete, data);
                None
            }
            // Detail 7 (`0x6FD1FA`): `0x4C63C0`'s case 4, as the overwrite
            // question's No.
            Card::SaveFailed => {
                self.overwrite_refused(data);
                None
            }
            _ => {
                self.screen = self.profile_return();
                None
            }
        }
    }

    /// Where the profile screen goes when it ends: the main menu from the
    /// boot, Career's own screen from it, the Profile Manager from its rows.
    fn profile_return(&self) -> Screen {
        match self.profile_origin {
            ProfileOrigin::Boot => Screen::Main,
            // The memory card's flow back to the screen that asked it.
            ProfileOrigin::Career => Screen::StartCareer,
            ProfileOrigin::Load if self.start_load => Screen::StartCareer,
            ProfileOrigin::Create
            | ProfileOrigin::Save
            | ProfileOrigin::Load
            | ProfileOrigin::Delete => Screen::ProfileManager,
        }
    }

    /// The EA Trax screen's keys (`0x56B1C0`): the arrows, either trigger
    /// the order, SQUARE (PAD_BUTTON1) Grab, X the audition, Back to
    /// Options. A change goes into the settings, to be written, and the
    /// music is rebound.
    fn trax_input(&mut self, input: Input, now: u32) {
        use crate::trax_screen::{Key, Outcome};
        let key = match input {
            Input::Up => Key::Up,
            Input::Down => Key::Down,
            Input::Left => Key::Left,
            Input::Right => Key::Right,
            Input::Previous => Key::LTrigger,
            Input::Next => Key::RTrigger,
            Input::Reset => Key::Grab,
            Input::Accept => Key::Preview,
            Input::Back => Key::Back,
            Input::Quit | Input::Head(_) => return,
        };
        let ms = now as f32 * 1000.0 / TICKS_PER_SECOND as f32;
        let Some(page) = self.trax.as_mut() else {
            self.screen = Screen::OptionsMain;
            return;
        };
        let grabbing = page.grabbing;
        let outcome = page.input(key, ms);
        self.page_sound = crate::trax_screen::sound(key, grabbing, outcome);
        match outcome {
            Outcome::Changed => {
                crate::trax_screen::keep(&page.options, &mut self.settings);
                self.requests.settings = true;
                self.requests.trax = true;
            }
            Outcome::Preview(song) => self.requests.preview = Some(song),
            Outcome::Done => {
                self.trax = None;
                self.screen = Screen::OptionsMain;
            }
            Outcome::Moved | Outcome::Nothing => {}
        }
    }

    /// A refusal on the screen for two seconds, from the loop (a profile's
    /// folder that could not be written, a name taken).
    pub fn notify(&mut self, text: &str, now: u32) {
        self.refuse(text, now);
    }

    /// The package the screen draws, by name.
    pub fn package(&self) -> &'static str {
        package_of(self.screen)
    }

    /// The row an icon screen's row slides to, its current one: the slide
    /// (`feng::scroller::Slide`) puts it at the centre. v77.1's Profile
    /// Manager and Options slid by the car screen's row, so their first
    /// icon stayed at the centre whichever row was current.
    pub fn slide_target(&self) -> usize {
        match self.screen {
            Screen::Main => self.main,
            Screen::StartCareer => self.start_row,
            Screen::Modes => self.mode,
            Screen::Tracks => self.track.index,
            Screen::ProfileManager => self.manager,
            Screen::OptionsMain => self.options_row,
            Screen::Language => self.language_row,
            Screen::LanMain => self.lan_game.main_row,
            Screen::LanViewTrack => 0,
            _ => self.car,
        }
    }

    /// What the screen's package is told, `ms` its clock, `slide` the icon
    /// row's slide in rows (0 the first at the centre), `strings` the
    /// language and `car_name` a car's shown name.
    #[allow(clippy::too_many_arguments)]
    pub fn changes(
        &self,
        package: &Package,
        fonts: &std::collections::HashMap<u32, feng::Font>,
        data: &Data,
        ms: f32,
        slide: f32,
        strings: &crate::language::Strings,
        label: &dyn Fn(&str) -> Option<String>,
        car_name: &dyn Fn(&PoolCar) -> String,
    ) -> Changes {
        let word = |hash: u32, english: &str| {
            strings
                .get(hash)
                .map_or_else(|| english.to_string(), str::to_string)
        };
        let word = &word;
        // An icon option's label (`0x51F670(icon, label, 0)`, drawn on
        // `ICON_TITLE` by its hash): the file's text, the package's own
        // where a file lacks it, for which the port's row takes nothing.
        let icon_label = |hash: u32| strings.get(hash).unwrap_or_default().to_string();
        // The row's offset: the slide in rows by the row's spacing, the
        // template's width and 40 (`0x543A90`; N90: 158 on the main menu).
        // Until 2026-10-14 the rows were handed over as the offset itself, so
        // the main menu's row moved a pixel a row and stood with its first
        // icon at the centre (the first v74 run).
        let slide = feng::row_offset(package, slide);
        match self.screen {
            Screen::Splash => {
                let mut changes = Changes::default();
                let since = self
                    .ready_at
                    .map(|at| ms - at as f32 * 1000.0 / TICKS_PER_SECOND as f32);
                for object in front_end::SPLASH_FADE {
                    let change = changes.by_hash.entry(object).or_default();
                    match since {
                        Some(since) => change.script = Some((FADE_IN, since.max(0.0))),
                        None => change.hidden = Some(true),
                    }
                }
                changes.by_hash.entry(SPLASH_PRESS).or_default().script =
                    Some((feng::SCRIPT_INIT, ms % 800.0));
                changes
            }
            Screen::Main => {
                let rows: Vec<IconRow> = main_shown()
                    .into_iter()
                    .map(|at| &front_end::MAIN_ROWS[at])
                    .map(|row| IconRow {
                        icon: row.icon,
                        label: icon_label(row.label),
                    })
                    .collect();
                feng::icon_screen(package, &rows, self.main, slide, None, ms)
            }
            // `0x4AF110`: the rows, and the title given Career's label
            // (`0x537B80`).
            Screen::StartCareer => {
                let rows: Vec<IconRow> = self
                    .start_rows(data)
                    .iter()
                    .map(|row| IconRow {
                        icon: row.icon,
                        label: icon_label(row.label),
                    })
                    .collect();
                let mut changes =
                    feng::icon_screen(package, &rows, self.start_row, slide, None, ms);
                changes
                    .by_hash
                    .entry(front_end::START_TITLE_OBJECT)
                    .or_default()
                    .text = Some(strings.resolve(front_end::START_TITLE).to_string());
                changes
            }
            Screen::Modes => {
                let rows: Vec<IconRow> = self
                    .modes_rows()
                    .iter()
                    .map(|row| IconRow {
                        icon: row.icon,
                        label: icon_label(row.label),
                    })
                    .collect();
                let mut changes = feng::icon_screen(package, &rows, self.mode, slide, None, ms);
                if self.lan_game.flow == crate::lan_screens::Flow::Create {
                    lan_title(&mut changes, crate::lan_screens::text::MODES_TITLE, strings);
                }
                changes
            }
            Screen::Tracks => {
                // Each row's icon by its place, the lock or the mode's own
                // (`0x4984B0`): the strip shows the rows either side.
                let kind = self.settings().kind;
                let rows: Vec<IconRow> = self
                    .tracks
                    .iter()
                    .map(|row| IconRow {
                        icon: quick_race_tracks::icon(&row.track, row.locked, kind),
                        // The track's name as the panel's (`0x516280`):
                        // nothing where a file lacks it.
                        label: label(&format!("TRACK_NAME_{}", row.track.id)).unwrap_or_default(),
                    })
                    .collect();
                let mut changes =
                    feng::icon_screen(package, &rows, self.track.index, slide, None, ms);
                if let Some(row) = self.tracks.get(self.track.index) {
                    let shown = (kind, &row.track, row.direction != 0);
                    track_panel(&mut changes, shown, data, strings, label);
                    feng::padlock(&mut changes, row.locked);
                }
                if self.lan_game.flow == crate::lan_screens::Flow::Create {
                    lan_title(
                        &mut changes,
                        crate::lan_screens::text::TRACKS_TITLE,
                        strings,
                    );
                }
                changes
            }
            Screen::Options => {
                let settings = self.settings();
                let rows: Vec<ListRow> = self
                    .options
                    .iter()
                    .map(|admitted| {
                        ListRow {
                            // A label: nothing where the file lacks it.
                            name: strings
                                .get(admitted.row.label())
                                .unwrap_or_default()
                                .to_string(),
                            value: quick_race::value_text(admitted.row, settings, &|h| {
                                Some(word(h, "")).filter(|w| !w.is_empty())
                            }),
                            arrows: admitted.enabled,
                            slider: None,
                            ours: false,
                            greyed: !admitted.enabled,
                            value_colour: None,
                            skip: !admitted.enabled,
                        }
                    })
                    .collect();
                let first = self.option.saturating_sub(feng::list::VISIBLE - 1);
                let mut changes =
                    feng::options_list(package, fonts, &rows, self.option, first, None, None, ms);
                // A local session's title (`0x4EF4CD`), a label: the
                // package's own where the file lacks it.
                changes
                    .by_hash
                    .entry(quick_race::HEADER_TEXT)
                    .or_default()
                    .text = strings.get(quick_race::OPTIONS_TITLE).map(str::to_string);
                changes
            }
            Screen::Cars | Screen::Transmission => {
                let rows: Vec<IconRow> = self
                    .cars
                    .iter()
                    .map(|&at| IconRow {
                        icon: 0,
                        label: car_name(&data.pool[at]),
                    })
                    .collect();
                let mut changes = feng::icon_screen(package, &rows, self.car, slide, None, ms);
                // Labels (`0x4B2832`): the package's own where the file
                // lacks one.
                let category = quick_race_cars::category_label(self.remembered.category);
                for object in CAR_FILTERS {
                    changes.by_hash.entry(object).or_default().text =
                        strings.get(category).map(str::to_string);
                }
                // The selected car's two logos (`0x4B2310`, `0x511E60`).
                let logos = self
                    .cars
                    .get(self.car)
                    .and_then(|&at| data.logos.get(&data.pool.get(at)?.name));
                car_logos(&mut changes, logos);
                // Customize's (`0x4B2310`, session `0x20`): its title, and
                // the button line hidden on a stock car, a My Cars car's
                // Delete Tuned Car.
                if self.customize {
                    changes
                        .by_hash
                        .entry(quick_race_cars::HEADER_TEXT)
                        .or_default()
                        .text = strings
                        .get(quick_race_cars::CUSTOMIZE_TITLE)
                        .map(str::to_string);
                    let mine = self
                        .cars
                        .get(self.car)
                        .is_some_and(|&at| data.pool[at].category == 2);
                    if mine {
                        changes
                            .by_hash
                            .entry(quick_race_cars::BUTTON_LINE)
                            .or_default()
                            .text = strings
                            .get(quick_race_cars::DELETE_TUNED_CAR)
                            .map(str::to_string);
                    } else {
                        for object in [quick_race_cars::BUTTON_LINE, quick_race_cars::BUTTON_GLYPH]
                        {
                            changes.by_hash.entry(object).or_default().hidden = Some(true);
                        }
                    }
                }
                // "Race Mode:" (`OL_CARMODE_GROUP` `0x2043ABA0` and its
                // `RACEMODE_DATA` `0xA9205BD8`) is not filled: its `INIT`
                // chains to `HIDE` and no code of the original names either
                // hash or name, so the PC never shows it.
                changes
            }
            Screen::Profile(step) => self.profile_changes(step, data, strings, ms),
            Screen::ProfileManager => {
                let rows: Vec<IconRow> = front_end::PROFILE_ROWS
                    .iter()
                    .map(|row| IconRow {
                        icon: row.icon,
                        label: icon_label(row.label),
                    })
                    .collect();
                feng::icon_screen(package, &rows, self.manager, slide, None, ms)
            }
            Screen::OptionsMain => {
                let rows: Vec<IconRow> = options_rows(self.lan_game.in_options)
                    .iter()
                    .map(|row| IconRow {
                        icon: row.icon,
                        label: icon_label(row.label),
                    })
                    .collect();
                feng::icon_screen(package, &rows, self.options_row, slide, None, ms)
            }
            // `CREATE_BUTTON` and `HEADER_TEXT_02` both `0x7F6CBC`'s word,
            // Delete's in its mode (`0x30`), Load's at boot too (`0x4D6D50`).
            Screen::ProfileList(purpose) => {
                let title = match purpose {
                    ListPurpose::Boot | ListPurpose::Load => text::LIST_LOAD,
                    ListPurpose::Delete => text::LIST_DELETE,
                };
                let title = word(title.0, title.1);
                mc_list_changes(
                    package,
                    &Menu::listed(data),
                    self.profile_row,
                    &title,
                    &title,
                    ms,
                )
            }
            // `main.rs` draws the settings pages (their rows are its).
            Screen::OptionsPage => Changes::default(),
            // The template hidden where it stands; `main.rs` rolls the lines.
            Screen::Credits => {
                let mut changes = Changes::default();
                changes.object(crate::credits::AREA).hidden = Some(true);
                changes
            }
            Screen::Language => language_changes(package, self.language_row, slide, label, ms),
            // The list's handle along its bar by the cursor (`0x542CA0`'s
            // `ScrollBar`; the share is ours, as `feng::scroll_tab`'s).
            Screen::Trax => match &self.trax {
                Some(page) => {
                    let mut changes =
                        page.changes(&|hash| Some(word(hash, "")).filter(|w| !w.is_empty()), ms);
                    feng::scroll_tab(&mut changes, package, page.cursor, page.options.rows.len());
                    changes
                }
                None => Changes::default(),
            },
            Screen::LanServers => lan_changes(&self.lan, self.lan_row, ms),
            Screen::LanName => {
                let mut changes = Changes::default();
                changes.by_hash.entry(LAN_NAME_TEXT).or_default().text = Some(String::new());
                changes
            }
            Screen::LanMain => {
                let rows: Vec<IconRow> = crate::lan_screens::MAIN_ROWS
                    .iter()
                    .map(|row| IconRow {
                        icon: row.icon,
                        label: icon_label(row.label),
                    })
                    .collect();
                let mut changes =
                    feng::icon_screen(package, &rows, self.lan_game.main_row, slide, None, ms);
                crate::lan_screens::main_title(&mut changes, strings);
                changes
            }
            Screen::LanLobby => {
                let game = &self.lan_game;
                let mut changes = crate::lan_screens::lobby_changes(
                    &game.lobby,
                    &game.order,
                    game.lobby_row,
                    game.lobby_button,
                    strings,
                    label,
                    ms,
                );
                let games = game.lobby.games.len();
                crate::lan_screens::list_bar(&mut changes, package, games, game.lobby_row);
                changes
            }
            // `0x4D1810`: its header `PASSWORD`, its entry's name
            // `ENTER_PASSWORD`, the entry blank under the keyboard.
            Screen::LanPassword => {
                let mut changes = Changes::default();
                if let Some(title) = strings.get(crate::lan_screens::PASSWORD_TITLE) {
                    changes.object("Header_text").text = Some(title.to_string());
                }
                changes.object("option_name").text = strings
                    .get(crate::lan_screens::Typing::Join(0).title())
                    .map(str::to_string);
                changes.object("option_data").text = Some(String::new());
                changes
            }
            Screen::LanOptions | Screen::LanFilters => {
                let settings = self.settings();
                let options = &self.lan_game.options;
                let rows: Vec<ListRow> = self
                    .lan_game
                    .option_rows
                    .iter()
                    .map(|admitted| ListRow {
                        name: strings
                            .get(admitted.row.label())
                            .unwrap_or_default()
                            .to_string(),
                        value: crate::lan_screens::value_text(
                            admitted.row,
                            settings,
                            options,
                            strings,
                        ),
                        arrows: admitted.enabled && !admitted.row.typed(),
                        slider: None,
                        ours: false,
                        greyed: !admitted.enabled,
                        value_colour: None,
                        skip: !admitted.enabled,
                    })
                    .collect();
                let selected = self.lan_game.option;
                let first = selected.saturating_sub(feng::list::VISIBLE - 1);
                let mut changes =
                    feng::options_list(package, fonts, &rows, selected, first, None, None, ms);
                // The online title (`0x4EF3F0`, session `0x200`); the
                // filter's its package's own label.
                if self.screen == Screen::LanOptions {
                    changes
                        .by_hash
                        .entry(quick_race::HEADER_TEXT)
                        .or_default()
                        .text = strings
                        .get(crate::lan_screens::text::OPTIONS_TITLE)
                        .map(str::to_string);
                }
                changes
            }
            Screen::LanRoom => {
                use crate::lan_screens as lan;
                let game = &self.lan_game;
                if let Some(font) = feng::font_of(package, lan::room::CHAT, fonts) {
                    let width = |text: &str| font.text_width(text);
                    game.chat.lay(strings, lan::CHAT_WIDTH, &width);
                }
                let mut changes = lan::room_changes(
                    &game.room,
                    game.room_row,
                    strings,
                    label,
                    ms,
                    &game.chat,
                    game.room_menu.is_some(),
                );
                game.chat.bar(&mut changes, package);
                changes
            }
            // The track screen on the game's one track (`0x4F26F0`).
            Screen::LanViewTrack => {
                let room = &self.lan_game.room;
                let track = data.tracks.iter().find(|t| t.id == room.track as i16);
                let row = track.map(|track| IconRow {
                    icon: quick_race_tracks::icon(track, false, room.kind),
                    label: label(&format!("TRACK_NAME_{}", track.id)).unwrap_or_default(),
                });
                let mut changes = feng::icon_screen(package, row.as_slice(), 0, slide, None, ms);
                if let Some(track) = track {
                    let shown = (room.kind, track, room.reverse);
                    track_panel(&mut changes, shown, data, strings, label);
                }
                feng::padlock(&mut changes, false);
                lan_title(
                    &mut changes,
                    crate::lan_screens::text::TRACKS_TITLE,
                    strings,
                );
                changes
            }
            Screen::LanViewCar => {
                let Some((player, look)) = self.lan_game.viewed() else {
                    return Changes::default();
                };
                let mut changes = crate::lan_screens::view_car_changes(package, player, look);
                car_logos(&mut changes, data.logos.get(&look.model));
                changes
            }
        }
    }

    /// `MC_Main.fng` at a step ([`mc_main_changes`]), the name typed and
    /// the button focused.
    pub fn profile_changes(
        &self,
        step: ProfileStep,
        data: &Data,
        strings: &crate::language::Strings,
        ms: f32,
    ) -> Changes {
        mc_main_changes(
            step,
            self.typed.as_deref(),
            self.profile_focus,
            &data.memcard,
            strings,
            ms,
        )
    }

    /// Customize's question: OK closes the refusal; Yes deletes (`0x4EF090`:
    /// the row out, the highlight on the next, left when it was the last;
    /// fewer than two rows, All Cars made again), No and BACK keep it.
    fn car_question_input(&mut self, question: CarQuestion, input: Input, data: &Data) {
        match (question, input) {
            (CarQuestion::TooMany | CarQuestion::Unread, Input::Accept | Input::Back) => {
                self.car_question = None
            }
            (
                CarQuestion::Delete { focus },
                Input::Left | Input::Right | Input::Up | Input::Down,
            ) => {
                self.car_question = Some(CarQuestion::Delete { focus: 1 - focus });
            }
            (CarQuestion::Delete { focus: 0 }, Input::Accept) => {
                self.car_question = None;
                let Some(slot) = self.cars.get(self.car).and_then(|&at| data.pool[at].slot) else {
                    return;
                };
                let rows = self.cars.len();
                if rows < 2 {
                    self.remembered.category = 3;
                }
                let next = if self.car + 1 < rows {
                    self.car + 1
                } else {
                    self.car.saturating_sub(1)
                };
                if let Some(&at) = self.cars.get(next).filter(|_| next != self.car) {
                    self.remembered.car = data.pool[at].handle.clone();
                }
                self.requests.delete_car = Some(slot);
            }
            (CarQuestion::Delete { .. }, Input::Accept | Input::Back) => self.car_question = None,
            (CarQuestion::Save { focus }, Input::Left | Input::Right | Input::Up | Input::Down) => {
                self.car_question = Some(CarQuestion::Save { focus: 1 - focus });
            }
            // `MC_Main` in mode `0x40` (the save point `0x42`): BACK does not
            // leave it (`0x4FB8F0`).
            (CarQuestion::Save { focus }, Input::Accept) => {
                self.car_question = None;
                self.requests.save_my_cars = focus == 0;
                self.leave_customize();
            }
            _ => {}
        }
    }

    /// Customize's car screen left for the main menu, the latch cleared
    /// (`0x4B22C0` -> `0x50E2D0`).
    fn leave_customize(&mut self) {
        self.requests.clear_pending = true;
        self.customize = false;
        self.screen = Screen::Main;
    }

    /// Customize's question: the refusal's OK, or the delete's Yes and No.
    /// Its package, as every question's here, by its body's length
    /// (`generic_dialog::sized`: each is asked with the empty string).
    pub fn car_question_changes(
        &self,
        strings: &crate::language::Strings,
        memcard: &std::collections::HashMap<u8, String>,
        ms: f32,
    ) -> Option<Changes> {
        let question = self.car_question?;
        let mut changes = Changes::default();
        changes.by_hash.entry(DIALOG_TITLE).or_default().hidden = Some(true);
        match question {
            CarQuestion::TooMany | CarQuestion::Unread => {
                // `0x558570`'s body, the default string where a file lacks
                // it (`0x558583`).
                let body = if question == CarQuestion::TooMany {
                    strings.resolve(quick_race_cars::TOO_MANY_CARS).to_string()
                } else {
                    let my_cars = strings.resolve(quick_race_cars::category_label(2));
                    memcard::word(memcard, memcard::LOAD_FAILED, my_cars)
                };
                changes.by_hash.entry(DIALOG_TEXT).or_default().text = Some(body);
                for object in [DIALOG_YES, DIALOG_NO, DIALOG_YES_BOX, DIALOG_NO_BOX] {
                    changes.by_hash.entry(object).or_default().hidden = Some(true);
                }
                let ok = changes.by_hash.entry(DIALOG_OK).or_default();
                if let Some(text) = strings.get(OK_LABEL) {
                    ok.text = Some(text.to_string());
                }
                ok.script = Some((HIGHLIGHT, ms % 1200.0));
                changes.by_hash.entry(DIALOG_OK_BOX).or_default().script = Some((HIGHLIGHT, 0.0));
            }
            CarQuestion::Delete { focus } => {
                // `0x558790`'s body (`0x5587A3`).
                changes.by_hash.entry(DIALOG_TEXT).or_default().text =
                    Some(strings.resolve(quick_race_cars::CONFIRM_DELETE).to_string());
                changes.by_hash.entry(DIALOG_OK).or_default().hidden = Some(true);
                let buttons = [
                    (DIALOG_YES, dialog_label(strings, YES_LABEL)),
                    (DIALOG_NO, dialog_label(strings, NO_LABEL)),
                ];
                two_buttons(&mut changes, buttons, focus, ms);
            }
            CarQuestion::Save { focus } => {
                use crate::profile_name::{CONFIRM, CONFIRM_TEXT, NO_PROFILE, NO_PROFILE_TEXT};
                let name = self.save_name.clone().unwrap_or_else(|| {
                    strings
                        .get(NO_PROFILE)
                        .map_or_else(|| NO_PROFILE_TEXT.to_string(), str::to_string)
                });
                changes.by_hash.entry(DIALOG_TEXT).or_default().text = Some(
                    strings
                        .get(CONFIRM)
                        .map_or_else(|| CONFIRM_TEXT.to_string(), str::to_string)
                        .replacen("%s", &name, 1),
                );
                changes.by_hash.entry(DIALOG_OK).or_default().hidden = Some(true);
                let buttons = [
                    (DIALOG_YES, dialog_label(strings, YES_LABEL)),
                    (DIALOG_NO, dialog_label(strings, NO_LABEL)),
                ];
                two_buttons(&mut changes, buttons, focus, ms);
            }
        }
        Some(changes)
    }

    /// The transmission question's changes on its generic dialog:
    /// "Transmission:" (`0x497D50`'s text, `0x558790`'s body: the default
    /// string where a file lacks it), Manual and Auto (the buttons'
    /// labels, `0x54C3D0`), the choice highlighted.
    pub fn transmission_changes(&self, strings: &crate::language::Strings, ms: f32) -> Changes {
        let mut changes = Changes::default();
        changes.by_hash.entry(DIALOG_TEXT).or_default().text = Some(
            strings
                .resolve(quick_race_cars::TRANSMISSION_TEXT)
                .to_string(),
        );
        changes.by_hash.entry(DIALOG_TITLE).or_default().hidden = Some(true);
        changes.by_hash.entry(DIALOG_OK).or_default().hidden = Some(true);
        let buttons = [
            (
                DIALOG_YES,
                dialog_label(strings, quick_race_cars::MANUAL_LABEL),
            ),
            (
                DIALOG_NO,
                dialog_label(strings, quick_race_cars::AUTO_LABEL),
            ),
        ];
        two_buttons(&mut changes, buttons, self.transmission, ms);
        changes
    }
}

impl Menu {
    /// The Quit prompt's changes on its generic dialog (N90,
    /// `0x558680`, `0x54C3D0`): its question, Quit Game and Cancel, the
    /// focused one highlighted; none while it is down. The question is
    /// `0x558790`'s body, the default string where a file lacks it; the
    /// buttons' labels leave the package's own text there.
    pub fn quit_changes(&self, strings: &crate::language::Strings, ms: f32) -> Option<Changes> {
        let focus = self.quit?;
        let mut changes = Changes::default();
        changes.by_hash.entry(DIALOG_TEXT).or_default().text =
            Some(strings.resolve(QUIT_QUESTION).to_string());
        changes.by_hash.entry(DIALOG_TITLE).or_default().hidden = Some(true);
        changes.by_hash.entry(DIALOG_OK).or_default().hidden = Some(true);
        let buttons = [
            (DIALOG_YES, dialog_label(strings, QUIT_GAME)),
            (DIALOG_NO, dialog_label(strings, QUIT_CANCEL)),
        ];
        two_buttons(&mut changes, buttons, focus, ms);
        Some(changes)
    }
}

impl Menu {
    /// Gameplay's save question on its generic dialog (`0x49C690`
    /// over `0x558790`): its text, Yes and No, the focused one highlighted.
    pub fn save_question_changes(
        &self,
        strings: &crate::language::Strings,
        ms: f32,
    ) -> Option<Changes> {
        let (ask, focus) = self.save_question?;
        let mut changes = Changes::default();
        // `0x558790`'s body (`0x5587A3`).
        changes.by_hash.entry(DIALOG_TEXT).or_default().text =
            Some(strings.resolve(ask.body()).to_string());
        changes.by_hash.entry(DIALOG_TITLE).or_default().hidden = Some(true);
        changes.by_hash.entry(DIALOG_OK).or_default().hidden = Some(true);
        let buttons = [
            (DIALOG_YES, dialog_label(strings, YES_LABEL)),
            (DIALOG_NO, dialog_label(strings, NO_LABEL)),
        ];
        two_buttons(&mut changes, buttons, focus, ms);
        Some(changes)
    }
}

/// The LAN screens past the server list (item 203, [`crate::lan_screens`]).
impl Menu {
    /// A LAN session's screen, Create Game's and Select Car's Quick Race
    /// screens with them: their help bar drops `0x4000` (`0x54E70C`).
    pub fn in_lan(&self) -> bool {
        use crate::lan_screens::Flow;
        matches!(
            self.screen,
            Screen::LanMain
                | Screen::LanLobby
                | Screen::LanPassword
                | Screen::LanOptions
                | Screen::LanFilters
                | Screen::LanRoom
                | Screen::LanViewTrack
                | Screen::LanViewCar
        ) || (self.lan_game.flow != Flow::None
            && matches!(
                self.screen,
                Screen::Modes | Screen::Tracks | Screen::Cars | Screen::Transmission
            ))
    }

    /// What the session did: on a server, LAN Main; in a room, the room;
    /// a refusal or a room closed, its message, then the lobby or LAN Main;
    /// the server lost, its message, then the list.
    pub fn lan_event(&mut self, event: crate::lan_screens::Event) {
        use crate::lan_screens::{text, Dialog, Event, Flow, Then};
        match event {
            Event::Connected { hosting } => {
                self.lan_game.hosting = hosting;
                // A reconnection under a page already past the server list
                // (a console back from a race into its room, its session
                // resumed): the page stays (ours; run 2026-12-21 was thrown
                // to LAN Main while the server still seated it).
                let in_session = matches!(
                    self.screen,
                    Screen::LanMain
                        | Screen::LanLobby
                        | Screen::LanPassword
                        | Screen::LanOptions
                        | Screen::LanFilters
                        | Screen::LanRoom
                        | Screen::LanViewTrack
                        | Screen::LanViewCar
                ) || self.lan_game.flow == crate::lan_screens::Flow::Create;
                if in_session {
                    return;
                }
                self.lan_game.dialog = None;
                self.lan_game.main_row = 0;
                self.screen = Screen::LanMain;
            }
            Event::InRoom => {
                // Another room's lines left behind.
                if self.screen != Screen::LanRoom {
                    self.lan_game.chat.clear();
                }
                self.lan_game.viewing = None;
                self.lan_game.dialog = None;
                self.lan_game.flow = Flow::None;
                self.lan_game.room_row = 0;
                self.lan_game.room_menu = None;
                self.screen = Screen::LanRoom;
            }
            Event::Refused(key) => {
                self.lan_game.flow = Flow::None;
                self.lan_game.dialog = Some(Dialog::ok(key, Then::Lobby));
            }
            Event::RoomClosed(key) => {
                self.lan_game.room_menu = None;
                self.lan_game.viewing = None;
                self.lan_views();
                self.lan_game.dialog = Some(Dialog::ok(key, Then::Main));
            }
            Event::ServerLost => {
                self.lan_game = crate::lan_screens::Front {
                    dialog: Some(Dialog::ok(text::SERVER_LOST, Then::Servers)),
                    car: self.lan_game.car.clone(),
                    options: self.lan_game.options.clone(),
                    ..Default::default()
                };
                self.lan_views();
            }
            Event::Chat(line) => self.lan_game.chat.heard(line),
        }
    }

    /// The room as the session has it now (`Front::set_room`), and the
    /// view over it opened once its car has come, or closed with its player.
    pub fn lan_room(&mut self, view: crate::lan_screens::RoomView) {
        self.lan_game.set_room(view);
        self.lan_views();
    }

    /// The room or the view its player menu opened over it.
    fn lan_views(&mut self) {
        use crate::lan_screens::Viewing;
        if matches!(
            self.screen,
            Screen::LanRoom | Screen::LanViewTrack | Screen::LanViewCar
        ) {
            self.screen = match self.lan_game.viewing {
                Some(Viewing::Track) => Screen::LanViewTrack,
                Some(Viewing::Car(_)) if self.lan_game.viewed().is_some() => Screen::LanViewCar,
                _ => Screen::LanRoom,
            };
        }
    }

    /// The track whose map the screen shows: the track screen's selected
    /// row, View Track Map's the game's.
    pub fn map_track(&self) -> Option<i16> {
        match self.screen {
            Screen::Tracks => self.tracks.get(self.track.index).map(|row| row.track.id),
            Screen::LanViewTrack => Some(self.lan_game.room.track as i16),
            _ => None,
        }
    }

    /// The session slot whose car View Car shows on the platform.
    pub fn lan_viewed_slot(&self) -> Option<u8> {
        (self.screen == Screen::LanViewCar)
            .then(|| self.lan_game.viewed())
            .flatten()
            .map(|(player, _)| player.slot)
    }

    /// Back from a LAN race whose server was lost (item 203: the race's
    /// "The connection has been lost", the client reset, `0x588FB0`): the
    /// server list searching again, the loss's notice over it.
    pub fn lan_lost_from_race(&mut self) {
        self.lan = LanView::default();
        self.lan_row = 0;
        self.requests.lan = Some(LanAsk::List);
        self.screen = Screen::LanServers;
        self.lan_event(crate::lan_screens::Event::ServerLost);
    }

    /// The keyboard's title for what it types: Host LAN Server's box, or
    /// a password's (`crate::lan_screens::Typing::title`).
    pub fn lan_keyboard_label(&self) -> u32 {
        self.lan_game
            .typing
            .map_or(LAN_NAME_TITLE, crate::lan_screens::Typing::title)
    }

    /// The lobby, its games asked (`0x4BB3F0` at its constructor).
    fn open_lan_lobby(&mut self) {
        self.lan_game.lobby_row = 0;
        self.lan_game.lobby_button = 0;
        self.lan_game.order = Default::default();
        self.lan_game.lobby.games.clear();
        self.requests.lan_game = Some(crate::lan_screens::Ask::Games);
        self.screen = Screen::LanLobby;
    }

    /// Create Game (`0x4FAA00`): the host (`0x850084` 0), the Quick Race
    /// screens from the modes (`0x4EF1B0`'s table, `PC_OL_Lobby.fng` to
    /// `PC_OL_GameRoom.fng`).
    fn open_lan_create(&mut self) {
        self.lan_game.flow = crate::lan_screens::Flow::Create;
        self.customize = false;
        self.open_modes();
        self.mode = self.mode.min(self.modes_rows().len() - 1);
    }

    /// What a press on the lobby asked for past it.
    fn lobby_step(&mut self, step: Option<crate::lan_screens::LobbyStep>) {
        use crate::lan_screens::{LobbyStep, Typing};
        match step {
            Some(LobbyStep::Create) => self.open_lan_create(),
            Some(LobbyStep::Password(game)) => {
                self.lan_game.typing = Some(Typing::Join(game));
                self.requests.lan_keyboard = true;
                self.screen = Screen::LanPassword;
            }
            Some(LobbyStep::Filter) => {
                self.lan_game.open_filters();
                self.screen = Screen::LanFilters;
            }
            Some(LobbyStep::Back) => self.screen = Screen::LanMain,
            None => {}
        }
    }

    /// The mode screen's rows: a LAN game's (`0x4B2D60` in session
    /// `0x200`, Outrun in Free Run's place) or Quick Race's.
    fn modes_rows(&self) -> Vec<quick_race::ModeRow> {
        if self.lan_game.flow == crate::lan_screens::Flow::Create {
            quick_race::mode_rows(crate::lan_screens::SESSION).to_vec()
        } else {
            modes_shown()
        }
    }

    /// Create Game's options (`0x4B41C0`), built anew as the original's.
    fn open_lan_options(&mut self, data: &Data) {
        let track = self
            .selected_track(data)
            .map(|t| t.facts())
            .unwrap_or_default();
        let done = |hash: u32| data.done.contains(&hash);
        let unlocked = quick_race_tracks::unlocked(&data.events, track.id, &done);
        let rows = crate::lan_screens::option_rows(
            &mut self.remembered.settings,
            &mut self.lan_game.options,
            track,
            unlocked,
        );
        self.lan_game.option = crate::lan_screens::step_option(&rows, 0, None);
        self.lan_game.option_rows = rows;
        self.screen = Screen::LanOptions;
    }

    fn lan_options_input(&mut self, input: Input, data: &Data) {
        use crate::lan_screens::{self as lan, text, Dialog, Then, Typing};
        let row = self.lan_game.option_rows.get(self.lan_game.option).copied();
        match input {
            Input::Up | Input::Down | Input::Left | Input::Right => self.lan_row_input(input),
            Input::Accept => match row {
                Some(row) if row.enabled && row.row.typed() => {
                    self.lan_game.typing = Some(if row.row == lan::OptionRow::EnterPassword {
                        Typing::Password
                    } else {
                        Typing::Confirm
                    });
                    self.requests.lan_keyboard = true;
                }
                _ if !lan::options_ready(&self.lan_game.options) => {
                    self.lan_game.dialog = Some(Dialog::ok(text::PASSWORDS_DIFFER, Then::Stay));
                }
                _ => self.open_cars(data),
            },
            // `0x4B2AF0`: an outrun's from the modes.
            Input::Back if self.settings().kind == kind::OUTRUN => self.open_modes(),
            Input::Back => self.open_tracks(data),
            _ => {}
        }
    }

    /// UP, DOWN, LEFT and RIGHT on Create Game's options or the filter's.
    fn lan_row_input(&mut self, input: Input) {
        use crate::lan_screens as lan;
        let at = self.lan_game.option;
        match input {
            Input::Up | Input::Down => {
                self.lan_game.option =
                    lan::step_option(&self.lan_game.option_rows, at, Some(input == Input::Down));
            }
            Input::Left | Input::Right => {
                let row = self.lan_game.option_rows.get(at).copied();
                if let Some(row) = row.filter(|row| row.enabled) {
                    lan::edit(
                        &mut self.remembered.settings,
                        &mut self.lan_game.options,
                        &mut self.lan_game.option_rows,
                        row.row,
                        input == Input::Right,
                    );
                }
            }
            _ => {}
        }
    }

    /// The car screen's Accept in a LAN flow: Create Game's hosts the game
    /// ("Creating game...", `0x4E4320`), Select Car's keeps the car and
    /// goes back to LAN Main.
    fn lan_car_chosen(&mut self, data: &Data) {
        use crate::lan_screens::{text, Ask, Dialog, Flow, GameSetup};
        let Some(&at) = self.cars.get(self.car) else {
            return;
        };
        let handle = data.pool[at].handle.clone();
        match self.lan_game.flow {
            Flow::Create => {
                self.requests.lan_game = Some(Ask::Create(GameSetup::of(
                    &self.remembered.settings,
                    &self.lan_game.options,
                    &handle,
                )));
                self.lan_game.dialog = Some(Dialog::wait(text::CREATING, None));
            }
            Flow::SelectCar => {
                self.lan_game.car = Some(handle.clone());
                self.requests.lan_game = Some(Ask::Car(handle));
                self.lan_game.flow = Flow::None;
                self.screen = Screen::LanMain;
            }
            Flow::None => {}
        }
    }

    /// A press on a LAN dialog: OK or Yes goes where it says, No and BACK
    /// close it; a wait takes nothing.
    fn lan_dialog_input(&mut self, input: Input) {
        use crate::lan_screens::{Ask, Then};
        let Some(dialog) = self.lan_game.dialog.as_mut() else {
            return;
        };
        let Some(answer) = dialog.input(input) else {
            return;
        };
        let then = dialog.then;
        self.lan_game.dialog = None;
        if !answer {
            return;
        }
        match then {
            Then::Stay => {}
            Then::StopViewing => self.lan_game.viewing = None,
            Then::LeaveRoom => {
                self.requests.lan_game = Some(Ask::LeaveRoom);
                self.lan_game.room_menu = None;
                self.screen = Screen::LanMain;
            }
            Then::ExitLan => {
                self.lan_row = 0;
                self.lan_game.hosting = false;
                self.requests.lan = Some(LanAsk::Leave);
                self.screen = Screen::LanServers;
            }
            Then::Main => self.screen = Screen::LanMain,
            Then::Lobby => self.screen = Screen::LanLobby,
            Then::Join(game) => {
                let step = self.lan_game.join_step(game, &mut self.requests.lan_game);
                self.lobby_step(step);
            }
            Then::Servers => {
                self.lan_row = 0;
                self.screen = Screen::LanServers;
            }
        }
    }

    /// The package a LAN dialog names (`0x526C40`), a slow join's question's
    /// (`0x4F1620`); the others' goes by their text (`generic_dialog::sized`).
    pub fn lan_dialog_package(&self) -> Option<&'static str> {
        self.lan_game
            .dialog
            .as_ref()
            .filter(|dialog| dialog.large())
            .map(|_| crate::generic_dialog::LARGE)
    }

    /// A LAN dialog on its generic dialog: its text, OK, Yes and No or no
    /// button (a wait).
    pub fn lan_dialog_changes(
        &self,
        strings: &crate::language::Strings,
        ms: f32,
    ) -> Option<Changes> {
        use crate::lan_screens::{text, Buttons, Dialog};
        // The room's "Starting Game Session..." while the session starts
        // (`0x37C873AF`).
        let starting = (self.screen == Screen::LanRoom && self.lan_game.room.starting_ms.is_some())
            .then(|| Dialog::wait(text::STARTING, None));
        let dialog = self.lan_game.dialog.as_ref().or(starting.as_ref())?;
        let mut changes = Changes::default();
        changes.by_hash.entry(DIALOG_TEXT).or_default().text = Some(dialog.body(strings));
        changes.by_hash.entry(DIALOG_TITLE).or_default().hidden = Some(true);
        match dialog.buttons {
            Buttons::Wait => {
                for object in [
                    DIALOG_OK,
                    DIALOG_YES,
                    DIALOG_NO,
                    DIALOG_OK_BOX,
                    DIALOG_YES_BOX,
                    DIALOG_NO_BOX,
                ] {
                    changes.by_hash.entry(object).or_default().hidden = Some(true);
                }
            }
            Buttons::Ok | Buttons::Cancel => {
                let label = if dialog.buttons == Buttons::Cancel {
                    text::CANCEL
                } else {
                    OK_LABEL
                };
                for object in [DIALOG_YES, DIALOG_NO, DIALOG_YES_BOX, DIALOG_NO_BOX] {
                    changes.by_hash.entry(object).or_default().hidden = Some(true);
                }
                let ok = changes.by_hash.entry(DIALOG_OK).or_default();
                if let Some(text) = strings.get(label) {
                    ok.text = Some(text.to_string());
                }
                ok.script = Some((HIGHLIGHT, ms % 1200.0));
                changes.by_hash.entry(DIALOG_OK_BOX).or_default().script = Some((HIGHLIGHT, 0.0));
            }
            Buttons::YesNo => {
                changes.by_hash.entry(DIALOG_OK).or_default().hidden = Some(true);
                let buttons = [
                    (DIALOG_YES, dialog_label(strings, YES_LABEL)),
                    (DIALOG_NO, dialog_label(strings, NO_LABEL)),
                ];
                two_buttons(&mut changes, buttons, dialog.focus, ms);
            }
        }
        Some(changes)
    }

    /// The room's player menu over it: its package
    /// (`UI_OLGameRoom_host.fng` or `_client.fng`) and changes.
    pub fn lan_overlay_changes(
        &self,
        strings: &crate::language::Strings,
    ) -> Option<(&'static str, Changes)> {
        use crate::lan_screens::{self as lan};
        if self.screen != Screen::LanRoom {
            return None;
        }
        let (slot, row) = self.lan_game.room_menu?;
        let host = self.lan_game.room.host;
        let rows = lan::menu_rows(host, self.lan_game.room.kind, slot == self.lan_game.room.me);
        let package = if host {
            lan::HOST_MENU
        } else {
            lan::CLIENT_MENU
        };
        Some((package, lan::menu_changes(host, &rows, row, strings)))
    }

    /// The player menu's scroll bar, on its package.
    pub fn lan_overlay_bar(&self, package: &Package, changes: &mut Changes) {
        use crate::lan_screens::{self as lan};
        if let Some((slot, row)) = self.lan_game.room_menu {
            let room = &self.lan_game.room;
            let rows = lan::menu_rows(room.host, room.kind, slot == room.me).len();
            lan::list_bar(changes, package, rows, row);
        }
    }
}

/// The track screen's panel (`0x4CE170`) for one track: its race type,
/// distance, record and name; Quick Race's and Create Game's selected row,
/// and View Track Map's one track.
fn track_panel(
    changes: &mut Changes,
    (kind, track, reverse): (u32, &Track, bool),
    data: &Data,
    strings: &crate::language::Strings,
    label: &dyn Fn(&str) -> Option<String>,
) {
    // The race type's own words (`0x4988C0`), fetched with
    // the default string.
    let mode = strings.resolve(quick_race::type_label(kind)).to_string();
    changes.by_hash.entry(TRACK_TYPE).or_default().text = Some(mode);
    changes
        .by_hash
        .entry(quick_race_tracks::object::LENGTH)
        .or_default()
        .text = Some(quick_race_tracks::length_text(
        track.length,
        data.units,
        &|hash| strings.resolve(hash).to_string(),
    ));
    // The race's record (`0x4CE170`): the profile's best
    // of the track and the row's direction.
    changes.by_hash.entry(TRACK_RECORD_LABEL).or_default().text = Some(
        strings
            .get(quick_race_tracks::record_label(kind))
            .unwrap_or_default()
            .to_string(),
    );
    changes
        .by_hash
        .entry(quick_race_tracks::object::RECORD_VALUE)
        .or_default()
        .text = Some(quick_race_tracks::record_text(
        kind,
        track,
        reverse,
        &data.records,
    ));
    // `0x4CE170`: the name over the panel, `TRACK_NAME_<id>`
    // or, the row's direction set, `REVERSE_TRACK_NAME_<id>`
    // (`0x516280`), set as a label (`0x50C900`), where the
    // package's "Option title" stood: a file lacking it
    // leaves the package's text, not the record's name;
    // "Track Number DEBUG" hidden (`0x50CA00`), not
    // written with the row's place and count.
    let key = if reverse {
        format!("REVERSE_TRACK_NAME_{}", track.id)
    } else {
        format!("TRACK_NAME_{}", track.id)
    };
    changes.by_hash.entry(TRACK_NAME).or_default().text = label(&key);
    changes.by_hash.entry(TRACK_NUMBER).or_default().hidden = Some(true);
}

/// A car's two logos ([`MANUFACTURER_LOGO`], [`CAR_BADGE`]).
fn car_logos(changes: &mut Changes, logos: Option<&[u32; 2]>) {
    if let Some(&[maker, badge]) = logos {
        for (object, texture) in [(MANUFACTURER_LOGO, maker), (CAR_BADGE, badge)] {
            let change = changes.by_hash.entry(object).or_default();
            change.texture = Some(texture);
            change.colour = Some([255, 255, 255, 255]);
        }
    }
}

/// A LAN session's title in a Quick Race screen, set as a label
/// (`0x50C900`): the package's own where the file lacks it.
fn lan_title(changes: &mut Changes, title: u32, strings: &crate::language::Strings) {
    let header = changes.by_hash.entry(quick_race::HEADER_TEXT).or_default();
    header.text = strings.get(title).map(str::to_string);
}

/// A dialog button's label (`0x54C3D0` through `0x495460`, `0x50C900`):
/// the file's text, or `None` where it lacks the key, which leaves the
/// package's own text as the original's labels do.
fn dialog_label(strings: &crate::language::Strings, key: u32) -> Option<String> {
    strings.get(key).map(str::to_string)
}

/// A generic dialog with two buttons (`0x54C3D0`): the single
/// button's box hidden with its label (`BUTTON3`, which the run 0254
/// screenshot showed drawn across the two), each label with its box
/// highlighted or not, the focused label pulsing, as `race_results`'s.
fn two_buttons(changes: &mut Changes, buttons: [(u32, Option<String>); 2], focus: usize, ms: f32) {
    changes.by_hash.entry(DIALOG_OK_BOX).or_default().hidden = Some(true);
    for (at, ((object, text), frame)) in buttons
        .into_iter()
        .zip([DIALOG_YES_BOX, DIALOG_NO_BOX])
        .enumerate()
    {
        let focused = at == focus;
        let change = changes.by_hash.entry(object).or_default();
        if text.is_some() {
            change.text = text;
        }
        change.script = Some(if focused {
            (HIGHLIGHT, ms % 1200.0)
        } else {
            (UNHIGHLIGHT, 0.0)
        });
        changes.by_hash.entry(frame).or_default().script =
            Some((if focused { HIGHLIGHT } else { UNHIGHLIGHT }, 0.0));
    }
}

/// The dialogs' OK (`0x639`).
pub const OK_LABEL: u32 = 0x639;

/// The Quit prompt's language (N90): the question, Quit Game and Cancel.
pub const QUIT_QUESTION: u32 = 0x9DE6_B485;
pub const QUIT_GAME: u32 = 0x1C10_1778;
pub const QUIT_CANCEL: u32 = 0x5413_89E5;

/// `FadeIn`, the splash's two objects' script.
pub const FADE_IN: u32 = 0x5B0D_9106;
/// "Please press START to begin".
pub const SPLASH_PRESS: u32 = 0xC4DF_3FF2;
/// The track screen's race type, record label and its number.
pub const TRACK_TYPE: u32 = 0x15E1_351B;
pub const TRACK_RECORD_LABEL: u32 = 0x3622_7EE9;
pub const TRACK_NUMBER: u32 = 0x53C9_56C4;
/// The track screen's name, `TRACK_NAME` ("Option title" in the package).
pub const TRACK_NAME: u32 = 0xF601_F2D4;
/// The track screen's map, 261 across: `TRACK_MAP`, behind (z 200, alpha
/// 200), and [`TRACK_MAP_IMAGE`] at the same place in front (z 10).
pub const TRACK_MAP: u32 = 0xFFC8_509E;
/// The map's image in front, the object the track's own `TRACKMAP<id>` is
/// bound to (`0x4CDD40`; `0x4E0440` binds `TRACKMAP%d` to `0x90FE80F3` the
/// same way, `0x537A60` then `0x50C990`). Bound to [`TRACK_MAP`] behind it until
/// 2026-11-30, the city's outline in front stayed over the track's map
/// (run 0286's screenshots).
pub const TRACK_MAP_IMAGE: u32 = 0x90FE_80F3;
/// The car screen's two filter texts.
pub const CAR_FILTERS: [u32; 2] = [0x3E81_DE59, 0xD999_B6E7];
/// The questions' smallest package, whose text, title and buttons the
/// larger ones (`generic_dialog`) name alike.
pub const DIALOG_PACKAGE: &str = "GenericDialog_SMALL.fng";
/// The profile list (`0x4A32E0`), the main menu's Options and the settings
/// pages' list, out of `FrontB.lzc`.
pub const MC_LIST: &str = "MC_List.fng";
pub const OPTIONS_MAIN: &str = "UI_OptionsMain.fng";
pub const OPTIONS_LIST: &str = "UI_Options.fng";
/// The language question's package (`FRONTEND/FrontB.lzc`).
pub const LANGUAGE_SELECT: &str = "LS_LangSelect.fng";
/// Its title's art, `LS_Select_Language_English.tga` (256 by 32), hidden by
/// its `INIT` and shown by its `SHOW`.
pub const LANGUAGE_TITLE_ART: u32 = 0xEF44_572B;
pub const DIALOG_TEXT: u32 = 0x1E26_40FA;
pub const DIALOG_TITLE: u32 = 0x426C_7B4D;
pub const DIALOG_OK: u32 = 0xDA47_3D31;
pub const DIALOG_YES: u32 = 0xDA47_3D2F;
pub const DIALOG_NO: u32 = 0xDA47_3D30;
/// The buttons' boxes: Yes's, No's and the single button's (`BUTTON1` to
/// `BUTTON3`).
pub const DIALOG_YES_BOX: u32 = 0xB8A7_C6CC;
pub const DIALOG_NO_BOX: u32 = 0xB8A7_C6CD;
pub const DIALOG_OK_BOX: u32 = 0xB8A7_C6CE;
pub const HIGHLIGHT: u32 = 0x249D_B7B7;
pub const UNHIGHLIGHT: u32 = 0x7AB5_521A;

/// `MC_Main.fng` at a step, `typed` the name and `focus` the button (0
/// Yes, 1 No): the title (`SAVELOAD_TITLE_PC`, `0x4BEBE0` and `0x5446A0`;
/// the entry's `CREATE_PROFILE_TITLE`, `0x5446F0`), the question in
/// `MESSAGE_BLURB` with Yes and No (`0x4A3890`; the library's by its own
/// words, `0x4A35C0`), a report with its one button (`0x4A39C0`,
/// `0x4A35C0`: `BUTTON3`), or the name's box (`PC_NAME_ENTRY`, its text
/// the typed name or `NAME`, `0x556490`). The package's other buttons and
/// its memory card text are the consoles' (hidden). The original sets the
/// title, the questions, Yes, No and OK as labels (`0x50C900`): a language
/// file lacking one leaves the package's own text. State 5's confirm is
/// fetched with the default string and the name (`0x4A3C10`: `0x4FFA80`).
/// The library's words are its locale's (`memcard`), the name for `%1`.
pub fn mc_main_changes(
    step: ProfileStep,
    typed: Option<&str>,
    focus: usize,
    memcard: &std::collections::HashMap<u8, String>,
    strings: &crate::language::Strings,
    ms: f32,
) -> Changes {
    let mut changes = Changes::default();
    for object in MC_SPARE_BUTTONS {
        changes.by_hash.entry(object).or_default().hidden = Some(true);
    }
    let label = |hash: u32| strings.get(hash).map(str::to_string);
    let entry = step == ProfileStep::Entry;
    changes.by_hash.entry(MC_HEADER).or_default().text = label(if entry {
        CREATE_PROFILE_TITLE
    } else {
        SAVELOAD_TITLE_PC
    });
    // `PC_NAME_ENTRY`'s `Init` chains to `HIDE`: the original runs its
    // `Show` for the entry (`0x4A2FF0`, `0x5564C5`) and `Hide` after
    // (`0x5446C8`).
    let name_entry = changes.by_hash.entry(MC_NAME_ENTRY).or_default();
    name_entry.hidden = Some(!entry);
    name_entry.script = Some((feng::feng_hash(if entry { "SHOW" } else { "HIDE" }), 0.0));
    // The box's text: the name typed, else `LABEL_NAME_CAPS` fetched with
    // the default string, none on Korean (`0x5446F0`: `0x4FF9D0`, then
    // `0x783FE5` where `0x7F70D0` is 8).
    changes.by_hash.entry(MC_NAME_TEXT).or_default().text = Some(match typed {
        Some(name) => name.to_string(),
        None if crate::language::current() == crate::language::Language::Korean => String::new(),
        None => strings
            .resolve(crate::profile_name::INITIAL_LABEL)
            .to_string(),
    });
    let typed = typed.unwrap_or("");
    // The library formats `%1` with the profile's name (`0x8ADA40`).
    let card = |line: (u8, &str)| memcard::word(memcard, line, typed);
    let yes_no = || Some((label(YES_LABEL), label(NO_LABEL)));
    let (blurb, labels) = match step {
        ProfileStep::Ask => (label(CREATE_NEW_PROFILE_MENU), yes_no()),
        ProfileStep::Warn => (label(text::LOSE_CHANGES.0), yes_no()),
        ProfileStep::LoadLose => (label(text::LOAD_LOSE.0), yes_no()),
        ProfileStep::Confirm => (
            Some(
                strings
                    .resolve(crate::profile_name::CONFIRM)
                    .replacen("%s", typed, 1),
            ),
            yes_no(),
        ),
        ProfileStep::DeleteAsk => (
            Some(card(memcard::DELETE)),
            Some((Some(card(memcard::YES)), Some(card(memcard::NO)))),
        ),
        ProfileStep::Overwrite => (
            Some(card(memcard::OVERWRITE)),
            Some((Some(card(memcard::YES)), Some(card(memcard::NO)))),
        ),
        ProfileStep::Done(report) => (Some(card(report.words())), None),
        ProfileStep::NoneFound => (label(text::NONE_FOUND.0), None),
        ProfileStep::Entry => (None, None),
    };
    let blurb_change = changes.by_hash.entry(MC_BLURB).or_default();
    match blurb {
        Some(text) => blurb_change.text = Some(text),
        None if step == ProfileStep::Entry => blurb_change.hidden = Some(true),
        None => {}
    }
    let pulse = (HIGHLIGHT, ms % 1200.0);
    let rest = (UNHIGHLIGHT, 0.0);
    let labels = labels.map(|(yes, no)| [yes, no]);
    for (at, (text, frame)) in MC_BUTTONS.into_iter().zip(MC_BUTTON_FRAMES).enumerate() {
        let script = if at == focus { pulse } else { rest };
        let change = changes.by_hash.entry(text).or_default();
        if let Some(labels) = &labels {
            change.text = labels[at].clone();
        }
        change.hidden = labels.is_none().then_some(true);
        change.script = Some(script);
        let change = changes.by_hash.entry(frame).or_default();
        change.hidden = labels.is_none().then_some(true);
        change.script = Some(script);
    }
    // The one button: `BUTTON3` and its frame (`0x4A39C0`'s index 2),
    // focused; `OK` (`0x639`, a label) for `MC_Main`'s own, the library's
    // Continue for its reports.
    let one = match step {
        ProfileStep::Done(_) => Some(Some(card(memcard::CONTINUE))),
        ProfileStep::NoneFound => Some(label(OK_LABEL)),
        _ => None,
    };
    if let Some(text) = one {
        let change = changes.by_hash.entry(MC_SPARE_BUTTONS[0]).or_default();
        change.hidden = Some(false);
        change.text = text;
        change.script = Some(pulse);
        let change = changes.by_hash.entry(MC_SPARE_BUTTONS[4]).or_default();
        change.hidden = Some(false);
        change.script = Some(pulse);
    }
    changes
}

/// The profile screen (`FRONTEND/FrontB.lzc`'s `MC_Main.fng`).
pub const MC_MAIN: &str = "MC_Main.fng";

/// Every package the boot's front end loads out of `FrontB.lzc`
/// (`main.rs`'s `run_front_end`): each screen's ([`package_of`]), the
/// transmission's question and the song's card. v77 left the jukebox's out,
/// and its page drew nothing.
pub const BOOT_PACKAGES: [&str; 30] = [
    front_end::SPLASH,
    front_end::MAIN,
    front_end::START_CAREER,
    quick_race::MODE_SELECT,
    quick_race::TRACK_SELECT,
    quick_race::MODE_OPTIONS,
    quick_race::CAR_SELECT,
    DIALOG_PACKAGE,
    // The questions' larger sizes (`generic_dialog::sized`).
    crate::generic_dialog::MED,
    crate::generic_dialog::LARGE,
    MC_MAIN,
    front_end::PROFILE_MANAGER,
    MC_LIST,
    OPTIONS_MAIN,
    OPTIONS_LIST,
    crate::credits::PACKAGE,
    crate::trax_screen::PACKAGE,
    crate::chyron::FE_PACKAGE,
    LANGUAGE_SELECT,
    LAN_SERVER_SELECT,
    LAN_NAME,
    crate::lan_screens::LAN_MAIN,
    crate::lan_screens::LOBBY,
    crate::lan_screens::FILTERS,
    crate::lan_screens::PASSWORD,
    crate::lan_screens::ROOM,
    crate::lan_screens::HOST_MENU,
    crate::lan_screens::CLIENT_MENU,
    crate::lan_screens::VIEW_TRACK,
    crate::lan_screens::VIEW_CAR,
];

/// The icons the screens' icon rows name from outside their packages, out
/// of the game's texture packs: the main menu's, Quick Race's modes' and
/// tracks', the Profile Manager's and Options'. v77 uploaded only the first
/// two, and the last two rows drew blank; v91.3's track strip drew blank
/// for want of its tracks'.
pub fn row_icons() -> impl Iterator<Item = u32> {
    front_end::MAIN_ROWS
        .iter()
        .map(|row| row.icon)
        .chain(quick_race::MODE_ROWS.iter().map(|row| row.icon))
        .chain([quick_race::OUTRUN_ROW.icon])
        .chain(quick_race_tracks::icons())
        .chain(front_end::PROFILE_ROWS.iter().map(|row| row.icon))
        .chain(
            [
                front_end::START_RESUME,
                front_end::start_new(front_end::StartAction::Enter),
                front_end::START_LOAD,
            ]
            .into_iter()
            .map(|row| row.icon),
        )
        .chain(OPTIONS_ROWS.iter().map(|row| row.icon))
        .chain([LAN_OPTIONS_ROW.icon])
        .chain(crate::lan_screens::MAIN_ROWS.iter().map(|row| row.icon))
        .chain(crate::language::OFFERED.iter().flat_map(|language| {
            [
                feng::feng_hash(language.label()),
                feng::feng_hash(language.select_art()),
            ]
        }))
}

/// What `UI_Options.fng` holds that the main menu's options screen hides on
/// every page (`0x4B8470`, through `0x50CA00`): the consoles' colour
/// calibration, its logo, blurb and backing (over the lower rows of every
/// v77.1 page), and the player strip's "Player 1", "Player Select" and
/// button text. The PC's page cases show none of them again.
pub const OPTIONS_PAGE_HIDDEN: [u32; 7] = [
    0x010C_BA23,
    0x97B7_1DDE,
    // "Player 1".
    0x7326_E44C,
    // "Player Select".
    0xC90D_C4AB,
    // `ColorCal_Logo`, `ColorCal_Blurb`, `Colour_Calibration_Backing`.
    0xE54C_30BE,
    0x8E1B_EA84,
    0x608B_B8C8,
];

/// [`OPTIONS_PAGE_HIDDEN`] into a page's changes.
pub fn hide_options_page_extras(changes: &mut Changes) {
    for hash in OPTIONS_PAGE_HIDDEN {
        changes.by_hash.entry(hash).or_default().hidden = Some(true);
    }
}

/// The language question (`LS_LangSelect.fng`) on its row: the offered
/// languages' flags in the icon row, the highlighted one's `LANG_*` text
/// under it (an icon option's label, nothing where a file lacks it: every
/// file holds the nine), the title's art shown, Korean's own on Korean at
/// its 128 by 32.
pub fn language_changes(
    package: &Package,
    row: usize,
    slide: f32,
    label: &dyn Fn(&str) -> Option<String>,
    ms: f32,
) -> Changes {
    let rows: Vec<IconRow> = crate::language::OFFERED
        .iter()
        .map(|language| IconRow {
            icon: feng::feng_hash(language.label()),
            label: label(language.label()).unwrap_or_default(),
        })
        .collect();
    let mut changes = feng::icon_screen(package, &rows, row, slide, None, ms);
    let language = crate::language::OFFERED[row.min(rows.len() - 1)];
    let art = changes.by_hash.entry(LANGUAGE_TITLE_ART).or_default();
    art.script = Some((feng::feng_hash("SHOW"), 0.0));
    art.hidden = Some(false);
    if language == crate::language::Language::Korean {
        art.texture = Some(feng::feng_hash(language.select_art()));
        art.size = Some([128.0, 32.0]);
    }
    changes
}

/// The package a screen draws, by name.
pub fn package_of(screen: Screen) -> &'static str {
    match screen {
        Screen::Splash => front_end::SPLASH,
        Screen::Main => front_end::MAIN,
        Screen::StartCareer => front_end::START_CAREER,
        Screen::Modes => quick_race::MODE_SELECT,
        Screen::Tracks => quick_race::TRACK_SELECT,
        Screen::Options => quick_race::MODE_OPTIONS,
        Screen::Cars | Screen::Transmission => quick_race::CAR_SELECT,
        Screen::Profile(_) => MC_MAIN,
        Screen::ProfileManager => front_end::PROFILE_MANAGER,
        Screen::ProfileList(_) => MC_LIST,
        Screen::OptionsMain => OPTIONS_MAIN,
        Screen::OptionsPage => OPTIONS_LIST,
        Screen::Credits => crate::credits::PACKAGE,
        Screen::Trax => crate::trax_screen::PACKAGE,
        Screen::Language => LANGUAGE_SELECT,
        Screen::LanServers => LAN_SERVER_SELECT,
        Screen::LanName => LAN_NAME,
        Screen::LanMain => crate::lan_screens::LAN_MAIN,
        Screen::LanLobby => crate::lan_screens::LOBBY,
        Screen::LanPassword => crate::lan_screens::PASSWORD,
        Screen::LanOptions => quick_race::MODE_OPTIONS,
        Screen::LanFilters => crate::lan_screens::FILTERS,
        Screen::LanRoom => crate::lan_screens::ROOM,
        Screen::LanViewTrack => crate::lan_screens::VIEW_TRACK,
        Screen::LanViewCar => crate::lan_screens::VIEW_CAR,
    }
}
/// `MESSAGE_BLURB`, `HEADER_TEXT_02`, `PC_NAME_ENTRY` and its text
/// (`CONDUITMDITC_TT21I`).
pub const MC_BLURB: u32 = 0x1E26_40FA;
pub const MC_HEADER: u32 = 0x426C_7B4D;
pub const MC_NAME_ENTRY: u32 = 0x6042_A783;
pub const MC_NAME_TEXT: u32 = 0x5B9D_88B9;
/// `BUTTON1` (Yes) and `BUTTON2` (No), and their frames.
pub const MC_BUTTONS: [u32; 2] = [0xB8A7_C6CC, 0xB8A7_C6CD];
pub const MC_BUTTON_FRAMES: [u32; 2] = [0xB100_0CC6, 0xB100_0CC7];
/// `BUTTON3` to `BUTTON6` and their frames: `BUTTON3` a message's one
/// button (`0x4A39C0`, `0x4A35C0` with one), the rest the consoles'.
pub const MC_SPARE_BUTTONS: [u32; 8] = [
    0xB8A7_C6CE,
    0xB8A7_C6CF,
    0xB8A7_C6D0,
    0xB8A7_C6D1,
    0xB100_0CC8,
    0xB100_0CC9,
    0xB100_0CCA,
    0xB100_0CCB,
];
/// The texts: the question, the titles, Yes and No (`0x4A3890`'s
/// `0xF770`, `0x61C`).
pub const CREATE_NEW_PROFILE_MENU: u32 = 0x02B6_41C0;
pub const SAVELOAD_TITLE_PC: u32 = 0xB19F_8B41;
pub const CREATE_PROFILE_TITLE: u32 = 0xF54C_C524;
pub const YES_LABEL: u32 = 0x0000_F770;
pub const NO_LABEL: u32 = 0x0000_061C;

/// `MC_List.fng`'s row slots, the `n` of each `OPTION_NAME_n`, top to
/// bottom by their stored place.
pub fn mc_list_slots(package: &Package) -> Vec<usize> {
    let mut slots: Vec<(f32, usize)> = (1..=12)
        .filter(|n| !package.named(&format!("OPTION_NAME_{n}")).is_empty())
        .map(|n| {
            let ([_, y], _) =
                feng::master(package, &format!("OPTION_NAME_{n}"), ([0.0; 2], [0.0; 2]));
            (y, n)
        })
        .collect();
    slots.sort_by(|a, b| a.0.total_cmp(&b.0));
    slots.into_iter().map(|(_, n)| n).collect()
}

impl Menu {
    /// Where a front touch's tap steps from on the screen up (`fe_touch`):
    /// its selection on a row that runs across (icons, buttons). A
    /// question's two buttons first (the Quit prompt, a LAN dialog, the
    /// transmission's, the profile screen's), any direction toggling them.
    /// None where [`Menu::touch_rows`] has the screen's rows from elsewhere
    /// or a tap reaches none: the name's box, and the settings pages, whose
    /// list `main.rs` draws.
    pub fn touch_selection(&self) -> Option<usize> {
        if let Some(focus) = self.quit {
            return Some(focus);
        }
        if let Some(dialog) = &self.lan_game.dialog {
            return Some(dialog.focus);
        }
        if let Some((_, focus)) = self.save_question {
            return Some(focus);
        }
        match self.car_question {
            Some(CarQuestion::Delete { focus } | CarQuestion::Save { focus }) => {
                return Some(focus)
            }
            Some(CarQuestion::TooMany | CarQuestion::Unread) => return Some(0),
            None => {}
        }
        match self.screen {
            Screen::Transmission => Some(self.transmission),
            Screen::Profile(ProfileStep::Entry) => None,
            Screen::Profile(_) => Some(self.profile_focus),
            Screen::Main => Some(self.main),
            Screen::Modes => Some(self.mode),
            Screen::Tracks => Some(self.track.index),
            Screen::Cars => Some(self.car),
            Screen::ProfileManager => Some(self.manager),
            Screen::StartCareer => Some(self.start_row),
            Screen::OptionsMain => Some(self.options_row),
            Screen::Language => Some(self.language_row),
            Screen::LanMain => Some(self.lan_game.main_row),
            Screen::Splash
            | Screen::Options
            | Screen::ProfileList(_)
            | Screen::OptionsPage
            | Screen::Credits
            | Screen::Trax
            | Screen::LanServers
            | Screen::LanName
            | Screen::LanLobby
            | Screen::LanPassword
            | Screen::LanOptions
            | Screen::LanFilters
            | Screen::LanRoom
            | Screen::LanViewTrack
            | Screen::LanViewCar => None,
        }
    }

    /// A question on `GenericDialog_SMALL.fng` as drawn into `quads` (the
    /// Quit prompt, the transmission's, a LAN dialog): Yes the first
    /// button, No the second, or the single OK, its label with its box,
    /// each pressed by a tap. A wait, with no button, takes none.
    pub fn dialog_targets(
        &self,
        dialog: &Package,
        quads: &[feng::Quad],
    ) -> Vec<([f32; 4], crate::fe_touch::Tap)> {
        use crate::fe_touch::{hashes_rect, Tap};
        [
            ([DIALOG_YES, DIALOG_YES_BOX], 0),
            ([DIALOG_NO, DIALOG_NO_BOX], 1),
            ([DIALOG_OK, DIALOG_OK_BOX], 0),
        ]
        .into_iter()
        .filter_map(|(objects, index)| {
            Some((
                hashes_rect(dialog, quads, &objects)?,
                Tap::Row {
                    index,
                    accept: true,
                },
            ))
        })
        .collect()
    }

    /// [`Menu::dialog_targets`] from the button focused: in place of the
    /// screen's own rows, which a question under it holds.
    pub fn dialog_rows(
        &self,
        dialog: &Package,
        quads: &[feng::Quad],
    ) -> Vec<crate::fe_touch::Rows> {
        vec![crate::fe_touch::Rows {
            targets: self.dialog_targets(dialog, quads),
            selected: self.touch_selection().unwrap_or(0),
            axis: crate::fe_touch::Axis::Across,
        }]
    }

    /// The rows a front touch taps on the screen up, as [`Menu::changes`]
    /// drew it into `quads`; `drawn` those its own drawer laid out
    /// (`fe_touch::take_frame`). None under a question, whose own rows are
    /// [`Menu::dialog_rows`]. The splash takes a tap anywhere as its Press
    /// Start (ours: the PC's splash, `0x4C5580`, reads no mouse).
    pub fn touch_rows(
        &self,
        package: &Package,
        quads: &[feng::Quad],
        drawn: Vec<crate::fe_touch::Rows>,
    ) -> Vec<crate::fe_touch::Rows> {
        use crate::fe_touch::{Axis, Rows, Tap};
        use crate::lan_touch;
        if self.quit.is_some()
            || self.lan_game.dialog.is_some()
            || self.save_question.is_some()
            || self.car_question.is_some()
        {
            return Vec::new();
        }
        match self.screen {
            Screen::Splash => vec![Rows::everywhere(Tap::Row {
                index: 0,
                accept: true,
            })],
            // The lists as their drawers laid them out: a profile's row
            // pressed; an option's (`feng::options_list`) made current, its
            // arrows stepping it (the screen's Accept is its Continue,
            // whichever row is up), a password's pressed, a greyed one
            // passed over.
            Screen::ProfileList(_) | Screen::Options | Screen::LanOptions | Screen::LanFilters => {
                drawn
            }
            Screen::Trax => self
                .trax
                .iter()
                .map(|page| page.touch_rows(package, quads))
                .collect(),
            Screen::LanServers => vec![lan_touch::servers(
                package,
                quads,
                self.lan.rows.len(),
                self.lan.servers,
                self.lan_row,
            )],
            Screen::LanLobby => lan_touch::lobby(package, quads, &self.lan_game),
            Screen::LanRoom => vec![lan_touch::room(package, quads, &self.lan_game)],
            _ => self
                .touch_selection()
                .map(|selected| Rows {
                    targets: self.touch_targets(package, quads),
                    selected,
                    axis: Axis::Across,
                })
                .into_iter()
                .collect(),
        }
    }

    /// The room's player menu's rows, over the room's.
    pub fn lan_overlay_rows(
        &self,
        overlay: &Package,
        quads: &[feng::Quad],
    ) -> Vec<crate::fe_touch::Rows> {
        vec![crate::lan_touch::room_menu(overlay, quads, &self.lan_game)]
    }

    /// The front touch's targets on the screen as [`Menu::changes`] drew it
    /// into `quads` (`fe_touch::icon_targets`), for the screens
    /// [`Menu::touch_selection`] names.
    pub fn touch_targets(
        &self,
        package: &Package,
        quads: &[feng::Quad],
    ) -> Vec<([f32; 4], crate::fe_touch::Tap)> {
        use crate::fe_touch::{hash_targets, icon_targets, Tap};
        // The questions over a screen take the tap: their own package's
        // buttons (`Menu::dialog_targets`).
        if self.quit.is_some()
            || self.save_question.is_some()
            || self.screen == Screen::Transmission
        {
            return Vec::new();
        }
        if let Screen::Profile(step) = self.screen {
            if step == ProfileStep::Entry {
                return Vec::new();
            }
            let row = |index| Tap::Row {
                index,
                accept: true,
            };
            // A report's one button (`BUTTON3`): its Accept where it is.
            if matches!(step, ProfileStep::Done(_) | ProfileStep::NoneFound) {
                return hash_targets(
                    package,
                    quads,
                    &[(
                        &[MC_SPARE_BUTTONS[0], MC_SPARE_BUTTONS[4]],
                        row(self.profile_focus),
                    )],
                );
            }
            return hash_targets(
                package,
                quads,
                &[
                    (&[MC_BUTTONS[0], MC_BUTTON_FRAMES[0]], row(0)),
                    (&[MC_BUTTONS[1], MC_BUTTON_FRAMES[1]], row(1)),
                ],
            );
        }
        match self.touch_selection() {
            None => Vec::new(),
            Some(_) => icon_targets(package, quads),
        }
    }
}

/// The longest name `MC_List` lists (`0x4E9108`: `cmp eax, 8; jge`),
/// the entry's own 7.
pub const LIST_NAME_MAX: usize = 7;

/// Whether `MC_List` lists a profile (`0x4E90F1`): no space (`0x43DDF0`
/// with `0x20`) and no longer than the original lists
/// ([`LIST_NAME_MAX`]), or for the port's own profiles than its box and
/// files allow (ours: `profile_name::NAME_MAX`, 15; the Author kept the
/// longer names on 2026-12-13). A PC profile is taken by its own
/// name, the port's ` (PC)` mark aside, at the original's length.
pub fn list_takes(name: &str) -> bool {
    let (own, most) = match crate::profiles::pc_name(name) {
        Some(pc) => (pc, LIST_NAME_MAX),
        None => (name, crate::profile_name::NAME_MAX),
    };
    own.chars().count() <= most && !own.contains(' ')
}

/// `MC_List.fng` filled with the profiles (`0x4D6D50`): its rows,
/// `OPTION_NAME_n` and `OPTION_DATA_n` where they stand in the package, top
/// to bottom, from the window's first row; the focused one highlighted
/// (`HIGHLIGHT` pulsing, the rest `UNHIGHLIGHT`), the rows past the
/// profiles hidden; the title (`CREATE_BUTTON`) and the header
/// (`HEADER_TEXT_02`). Each row's data is empty (`0x4D70E0` with `""`,
/// `0x4D6CF0`).
pub fn mc_list_changes(
    package: &Package,
    names: &[String],
    selected: usize,
    title: &str,
    header: &str,
    ms: f32,
) -> Changes {
    // The open the original's code starts (`0x4E9137`: the Event Handler's
    // `CALL`, which broadcasts [`MC_LIST_OPEN`]): the frame, its title bar,
    // its arrows and the scroll bar fade in. The handler's `Init` chains to
    // nothing, so the package's rest leaves every one at alpha 0 and v78
    // drew the names alone on the backdrop (run 0268's screenshot).
    let mut changes = Changes::default();
    feng::deliver_held(&mut changes, package, MC_LIST_OPEN);
    let slots = mc_list_slots(package);
    let first = crate::pause_menu::menu_window_start(selected, names.len(), slots.len());
    feng::touch_layout::set(
        package,
        feng::touch_layout::Rows::List {
            slots: slots.clone(),
            first,
            selected,
            steps: vec![false; names.len()],
            greyed: Vec::new(),
        },
    );
    let highlight = feng::feng_hash("HIGHLIGHT");
    let unhighlight = feng::feng_hash("UNHIGHLIGHT");
    for (slot, &n) in slots.iter().enumerate() {
        let index = first + slot;
        let row = names.get(index);
        let script = if index == selected {
            (highlight, ms.rem_euclid(1200.0))
        } else {
            (unhighlight, 0.0)
        };
        let name = changes.object(&format!("OPTION_NAME_{n}"));
        name.hidden = Some(row.is_none());
        name.text = row.cloned();
        name.script = Some(script);
        let value = changes.object(&format!("OPTION_DATA_{n}"));
        value.hidden = Some(row.is_none());
        value.text = Some(String::new());
        value.script = Some(script);
        let backing = changes.object(&format!("OPTION_BACKING_{n}"));
        backing.hidden = Some(row.is_none());
        backing.script = Some(if index == selected {
            (highlight, 0.0)
        } else {
            (unhighlight, 0.0)
        });
    }
    changes.by_hash.entry(MC_LIST_TITLE).or_default().text = Some(title.to_string());
    changes.by_hash.entry(MC_LIST_HEADER).or_default().text = Some(header.to_string());
    changes
}

/// The server list as `main.rs` gave it ([`LanView`]): each row's name and
/// racers, the rows past the list hidden, the highlighted row's bar and
/// text `HIGHLIGHT`ed while there are servers to pick; the title and the
/// corner over the package's own when given.
pub fn lan_changes(view: &LanView, row: usize, ms: f32) -> Changes {
    let mut changes = Changes::default();
    let highlight = feng::feng_hash("HIGHLIGHT");
    let unhighlight = feng::feng_hash("UNHIGHLIGHT");
    let first = crate::pause_menu::menu_window_start(row, view.rows.len(), LAN_ROW_NAMES.len());
    for slot in 0..LAN_ROW_NAMES.len() {
        let index = first + slot;
        let shown = view.rows.get(index);
        let lit = index == row && index < view.servers;
        let script = if lit {
            (highlight, ms.rem_euclid(1200.0))
        } else {
            (unhighlight, 0.0)
        };
        for (object, text) in [
            (LAN_ROW_NAMES[slot], shown.map(|r| r.0.clone())),
            (LAN_ROW_RACERS[slot], shown.map(|r| r.1.clone())),
        ] {
            let change = changes.by_hash.entry(object).or_default();
            change.hidden = Some(shown.is_none());
            change.text = text;
            change.script = Some(script);
        }
        let bar = changes.by_hash.entry(LAN_ROW_BARS[slot]).or_default();
        bar.script = Some(if lit {
            (highlight, 0.0)
        } else {
            (unhighlight, 0.0)
        });
    }
    if let Some(title) = &view.title {
        changes.by_hash.entry(LAN_TITLE).or_default().text = Some(title.clone());
    }
    if let Some(corner) = &view.corner {
        changes.by_hash.entry(LAN_CORNER).or_default().text = Some(corner.clone());
    }
    changes
}

/// The message `MC_List.fng`'s `CALL` sends its own package at 0 ms.
pub const MC_LIST_OPEN: u32 = 0xBDFD_2DF9;

/// `MC_List.fng`'s title (`CREATE_BUTTON`) and its header.
const MC_LIST_TITLE: u32 = 0x48D4_FCAE;
const MC_LIST_HEADER: u32 = 0x426C_7B4D;

#[cfg(test)]
mod tests {
    use super::*;

    fn english() -> Option<crate::language::Strings> {
        std::fs::read("../nfsu2/LANGUAGES/English.bin")
            .ok()
            .map(|bytes| crate::language::Strings::parse_wide(&bytes))
    }

    /// The Quit prompt draws two buttons: the single button's box hidden
    /// with its label, each box scripted with its label (run 0254's
    /// screenshot: the single box across the two).
    #[test]
    fn the_quit_prompt_hides_the_single_buttons_box() {
        let Some(english) = english() else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.quit = Some(1);
        let changes = menu.quit_changes(&english, 0.0).unwrap();
        let at = |hash: u32| changes.by_hash.get(&hash).cloned().unwrap_or_default();
        assert_eq!(at(DIALOG_OK).hidden, Some(true));
        assert_eq!(at(DIALOG_OK_BOX).hidden, Some(true));
        assert_eq!(at(DIALOG_YES_BOX).script.map(|s| s.0), Some(UNHIGHLIGHT));
        assert_eq!(at(DIALOG_NO_BOX).script.map(|s| s.0), Some(HIGHLIGHT));
        assert_eq!(at(DIALOG_NO).text.as_deref(), Some("Cancel"));
        let transmission = menu.transmission_changes(&english, 0.0);
        assert_eq!(
            transmission
                .by_hash
                .get(&DIALOG_OK_BOX)
                .and_then(|c| c.hidden),
            Some(true)
        );
    }

    /// Every screen's package is among the boot's, and each is in
    /// `FrontB.lzc` (v77's jukebox page drew nothing: its package was not
    /// loaded).
    #[test]
    fn every_screen_has_its_package_loaded() {
        let screens = [
            Screen::Splash,
            Screen::Main,
            Screen::Modes,
            Screen::Tracks,
            Screen::Options,
            Screen::Cars,
            Screen::Transmission,
            Screen::Profile(ProfileStep::Entry),
            Screen::ProfileManager,
            Screen::ProfileList(ListPurpose::Load),
            Screen::OptionsMain,
            Screen::OptionsPage,
            Screen::Credits,
            Screen::Trax,
            Screen::Language,
            Screen::LanServers,
            Screen::LanName,
            Screen::LanMain,
            Screen::LanLobby,
            Screen::LanPassword,
            Screen::LanOptions,
            Screen::LanFilters,
            Screen::LanRoom,
            Screen::LanViewTrack,
            Screen::LanViewCar,
        ];
        for screen in screens {
            let package = package_of(screen);
            assert!(
                BOOT_PACKAGES.contains(&package),
                "{screen:?}'s {package} is not loaded at boot"
            );
        }
        let Some(frontb) = feng::rest_check::bundle(front_end::BUNDLE) else {
            return;
        };
        let names: Vec<String> = feng::packages(&frontb)
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        for package in BOOT_PACKAGES {
            assert!(
                names.iter().any(|name| name.eq_ignore_ascii_case(package)),
                "{package} is not in FrontB.lzc"
            );
        }
    }

    /// Every icon the track strip can show is among those the boot uploads
    /// (v91.3's strip drew an empty frame: none were asked).
    #[test]
    fn the_track_strip_s_icons_are_uploaded() {
        let uploaded: Vec<u32> = row_icons().collect();
        for hash in quick_race_tracks::icons() {
            assert!(uploaded.contains(&hash), "{hash:08X} not uploaded");
        }
        let base = data().tracks[0].clone();
        let track = |location| Track {
            location,
            ..base.clone()
        };
        for (location, locked, kind) in [
            (0, false, 0),
            (4, false, 1),
            (5, false, 2),
            (5, false, 10),
            (9, false, 0),
            (1, true, 0),
        ] {
            let icon = quick_race_tracks::icon(&track(location), locked, kind);
            assert!(uploaded.contains(&icon), "{icon:08X} not uploaded");
        }
    }

    /// Every icon row's icon is in the packs the boot reads (v77's Profile
    /// Manager and Options rows drew blank: their icons were never asked).
    #[test]
    fn every_row_icon_is_in_the_boots_packs() {
        let (Some(frontb), Some(globala), Some(globalb)) = (
            feng::rest_check::bundle(front_end::BUNDLE),
            feng::rest_check::bundle("GLOBAL/GLOBALA.BUN"),
            feng::rest_check::bundle("GLOBAL/GLOBALB.BUN"),
        ) else {
            return;
        };
        let mut packs = feng::texture_packs(&frontb);
        packs.extend(feng::texture_packs(&globala));
        packs.extend(feng::texture_packs(&globalb));
        let missing: Vec<String> = row_icons()
            .filter(|&hash| feng::pack_texture(&packs, hash).is_none())
            .map(|hash| format!("{hash:08X}"))
            .collect();
        assert!(missing.is_empty(), "icons in no pack: {missing:?}");
        assert!(row_icons().any(|hash| hash == OPTIONS_ROWS[0].icon));
        assert!(row_icons().any(|hash| hash == front_end::PROFILE_ROWS[0].icon));
        // The mode screen's in every session it opens in, a LAN game's
        // Outrun with them.
        for session in [quick_race::SESSION, crate::lan_screens::SESSION] {
            for row in quick_race::mode_rows(session) {
                assert!(row_icons().any(|hash| hash == row.icon), "{row:?}");
            }
        }
    }

    /// A settings page in `UI_Options.fng` as the boot draws it: no colour
    /// calibration and no "Player 1" (`0x4B8470`), and every row's backing
    /// at one x, across the panel (v77.1: the calibration box over the
    /// lower rows, the bars stepped 10 a row and off the panel's left).
    #[test]
    fn the_options_pages_draw_as_the_pc_hides_them() {
        let (Some(package), Some((fonts, strings))) = (
            feng::rest_check::package(front_end::BUNDLE, OPTIONS_LIST),
            feng::rest_check::fonts_and_strings(),
        ) else {
            return;
        };
        let rows: Vec<ListRow> = (0..9)
            .map(|i| ListRow {
                name: format!("Row {i}"),
                value: "On".into(),
                arrows: true,
                slider: (i < 2).then_some(0.5),
                ours: false,
                greyed: false,
                value_colour: None,
                skip: false,
            })
            .collect();
        for selected in [0usize, 4, 8] {
            let first = selected.saturating_sub(feng::list::VISIBLE - 1);
            let mut changes =
                feng::options_list(&package, &fonts, &rows, selected, first, None, None, 0.0);
            hide_options_page_extras(&mut changes);
            let quads = feng::quads(&package, &changes, &fonts, &strings);
            // Nothing drawn of the hidden objects or their children.
            let mut hidden: Vec<usize> = (0..package.objects.len())
                .filter(|&index| OPTIONS_PAGE_HIDDEN.contains(&package.objects[index].hash))
                .collect();
            let mut at = 0;
            while at < hidden.len() {
                hidden.extend(package.objects[hidden[at]].children.clone());
                at += 1;
            }
            assert!(hidden.len() >= 4, "the calibration and the player text");
            assert!(
                !quads.iter().any(|quad| hidden.contains(&quad.object)),
                "a hidden object drew"
            );
            // The backings at one x, the focused one's quads on the panel.
            let xs: Vec<f32> = (1..=feng::list::VISIBLE)
                .filter_map(|n| {
                    changes
                        .by_hash
                        .get(&feng::feng_hash(&format!("OPTION_BACKING_{n}")))?
                        .position
                })
                .map(|[x, _]| x)
                .collect();
            assert_eq!(xs.len(), feng::list::VISIBLE);
            assert!(xs.iter().all(|&x| (x - xs[0]).abs() < 0.01), "{xs:?}");
            assert!(xs[0].abs() < 20.0, "{xs:?}");
        }
    }

    /// The rows the port cannot run are not shown (a ruling of 2026-11-30):
    /// the main menu without Online; Quick Race shows its seven,
    /// Free Run last since its run was built; a selection remembered on a
    /// row taken off comes back on the nearest shown one.
    /// The main menu's Customize (session `0x20`): its car screen lists the
    /// stock cars and My Cars, Accept takes the car into the garage, no free
    /// slot refuses it, and BUTTON1 asks to delete a My Cars car, No
    /// focused; Yes asks the loop to empty its slot.
    #[test]
    fn customize_takes_a_car_and_deletes_a_tuned_one() {
        let mut data = data();
        data.pool
            .push(quick_race_cars::my_car(4, Some(3), "RX8", true));
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = main_shown()
            .iter()
            .position(|&at| front_end::MAIN_ROWS[at].action == MainAction::Customize)
            .unwrap();
        assert_eq!(menu.input(Input::Accept, &data, 1), None);
        assert_eq!((menu.screen, menu.customize), (Screen::Cars, true));
        assert_eq!(menu.remembered.category, 3);
        // All Cars: the base car (the stock RX8 is locked) and the tuned
        // RX8, in the pool's order.
        let handles: Vec<&str> = menu
            .cars
            .iter()
            .map(|&at| data.pool[at].handle.as_str())
            .collect();
        assert_eq!(handles, ["stock:PEUGOT", "mine:4"]);
        assert_eq!(
            menu.input(Input::Accept, &data, 2),
            Some(Exit::Customize {
                car: "stock:PEUGOT".to_string(),
                quick: false,
            })
        );
        data.my_cars_free = false;
        assert_eq!(menu.input(Input::Accept, &data, 3), None);
        assert_eq!(menu.car_question, Some(CarQuestion::TooMany));
        menu.input(Input::Accept, &data, 4);
        assert_eq!(menu.car_question, None);
        // My Cars on the card and not read: the library's words for it.
        data.my_cars_unread = true;
        assert_eq!(menu.input(Input::Accept, &data, 4), None);
        assert_eq!(menu.car_question, Some(CarQuestion::Unread));
        if let Some(strings) = english() {
            let words = |memcard: &std::collections::HashMap<u8, String>| {
                let changes = menu.car_question_changes(&strings, memcard, 0.0).unwrap();
                changes.by_hash[&DIALOG_TEXT].text.clone().unwrap()
            };
            assert_eq!(words(&Default::default()), "Unable to load My Cars.");
            let german = [(memcard::LOAD_FAILED.0, "%1: nein.".to_string())];
            assert_eq!(words(&german.into()), "My Cars: nein.");
        }
        menu.input(Input::Back, &data, 4);
        assert_eq!(menu.car_question, None);
        // SQUARE on a stock car does nothing; on the tuned car it asks.
        menu.input(Input::Reset, &data, 5);
        assert_eq!(menu.car_question, None);
        menu.input(Input::Right, &data, 6);
        menu.input(Input::Reset, &data, 8);
        assert_eq!(menu.car_question, Some(CarQuestion::Delete { focus: 1 }));
        menu.input(Input::Accept, &data, 9);
        assert_eq!(menu.take_requests().delete_car, None);
        menu.input(Input::Reset, &data, 10);
        menu.input(Input::Left, &data, 11);
        menu.input(Input::Accept, &data, 12);
        assert_eq!(menu.take_requests().delete_car, Some(4));
        // The last row deleted, the highlight goes left.
        assert_eq!(menu.remembered.car, "stock:PEUGOT");
        // BACK to the main menu.
        menu.input(Input::Back, &data, 13);
        assert_eq!((menu.screen, menu.customize), (Screen::Main, false));
    }

    /// Customize's way back to the main menu (`0x4B22C0`): a change the
    /// garage latched (`0x838540`) is the save point `0x42`, Autosave
    /// saving, Prompt asking `SAVELOAD_CONFIRM_SAVE_THE_PROFILE` with No
    /// focused, Off nothing; no latch, nothing; the latch cleared every
    /// way (`0x50E2D0`), and by BUTTON1 on any car (`0x4FCA38`).
    #[test]
    fn customizes_back_is_the_latched_save_point() {
        use pause_menu::Key;
        let mut data = data();
        data.active = Some("Racer".to_string());
        let open = |mode: f32, pending: bool, data: &mut Data| {
            data.my_cars_pending = pending;
            let mut menu = Menu::new(Remembered::default(), 1, true);
            menu.settings.set(Key::SaveMode, mode);
            menu.open_customize(data);
            menu.take_requests();
            menu
        };
        for (mode, pending, saves) in [
            (0.0, true, true),
            (2.0, true, false),
            (0.0, false, false),
            (1.0, false, false),
        ] {
            let mut menu = open(mode, pending, &mut data);
            menu.input(Input::Back, &data, 1);
            assert_eq!(menu.car_question, None, "{mode} {pending}");
            assert_eq!((menu.screen, menu.customize), (Screen::Main, false));
            let requests = menu.take_requests();
            assert_eq!(requests.save_my_cars, saves, "{mode} {pending}");
            assert!(requests.clear_pending, "{mode} {pending}");
        }
        // Prompt: asked, No focused; BACK leaves nothing in `MC_Main`'s
        // mode `0x40` (`0x4FB8F0`).
        let mut menu = open(1.0, true, &mut data);
        menu.input(Input::Back, &data, 1);
        menu.input(Input::Left, &data, 2);
        menu.input(Input::Back, &data, 3);
        assert_eq!(menu.car_question, Some(CarQuestion::Save { focus: 0 }));
        // No goes on unsaved, Yes saves.
        for (moves, answer, saves) in [(0, Input::Accept, false), (1, Input::Accept, true)] {
            let mut menu = open(1.0, true, &mut data);
            menu.input(Input::Back, &data, 1);
            assert_eq!(menu.car_question, Some(CarQuestion::Save { focus: 1 }));
            assert_eq!(menu.screen, Screen::Cars);
            assert!(!menu.take_requests().clear_pending);
            let changes = menu
                .car_question_changes(
                    &crate::language::Strings::default(),
                    &Default::default(),
                    0.0,
                )
                .unwrap();
            let text = changes.by_hash[&DIALOG_TEXT].text.clone().unwrap();
            assert_eq!(
                text,
                "Are you sure you want to save^the profile named Racer?"
            );
            for _ in 0..moves {
                menu.input(Input::Left, &data, 2);
            }
            menu.input(answer, &data, 3);
            assert_eq!(menu.car_question, None);
            assert_eq!((menu.screen, menu.customize), (Screen::Main, false));
            let requests = menu.take_requests();
            assert_eq!(requests.save_my_cars, saves, "{moves} {answer:?}");
            assert!(requests.clear_pending);
        }
        // BUTTON1 on a stock car clears the latch and asks nothing.
        let mut menu = open(1.0, true, &mut data);
        menu.input(Input::Reset, &data, 1);
        assert_eq!(menu.car_question, None);
        assert!(menu.take_requests().clear_pending);
    }

    /// Quick Race's car screen's BUTTON1 (`0x4FC1F0`, `0x83898C` 2): the
    /// car into the garage with All Cars remembered, the "too many"
    /// question with no slot free; Customize's help bar without Customize,
    /// with Delete Tuned Car on a My Cars car (`0x4B2310`).
    #[test]
    fn quick_races_button1_customizes_the_car() {
        let mut data = data();
        data.pool
            .push(quick_race_cars::my_car(4, Some(3), "RX8", true));
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.remembered.category = 1;
        menu.open_quick_cars(&data);
        assert_eq!((menu.screen, menu.customize), (Screen::Cars, false));
        assert_eq!(menu.help_mask(&data, 0x1405), 0x1405);
        let car = data.pool[menu.cars[menu.car]].handle.clone();
        assert_eq!(
            menu.input(Input::Reset, &data, 2),
            Some(Exit::Customize { car, quick: true })
        );
        assert_eq!(menu.remembered.category, 3);
        data.my_cars_free = false;
        menu.open_quick_cars(&data);
        assert_eq!(menu.input(Input::Reset, &data, 3), None);
        assert_eq!(menu.car_question, Some(CarQuestion::TooMany));
        menu.input(Input::Accept, &data, 4);
        menu.open_customize(&data);
        menu.remembered.car = "stock:PEUGOT".to_string();
        menu.open_customize(&data);
        assert_eq!(menu.help_mask(&data, 0x1405), 0x405);
        menu.remembered.car = "mine:4".to_string();
        menu.open_customize(&data);
        assert_eq!(menu.help_mask(&data, 0x1405), 0x4_0405);
    }

    /// The main menu's LAN: the server list opens and asks for the list;
    /// X on a listed server asks to join it, SQUARE (BUTTON1) opens Host LAN
    /// Server's name box, its text asked of the loop; BACK leaves a session
    /// and then the screen.
    #[test]
    fn a_race_s_lost_server_lands_on_the_server_list() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.lan_lost_from_race();
        assert_eq!(menu.screen, Screen::LanServers);
        assert_eq!(menu.take_requests().lan, Some(LanAsk::List));
        assert_eq!(
            menu.lan_game.dialog.as_ref().map(|d| d.text),
            Some(crate::lan_screens::text::SERVER_LOST)
        );
        menu.input(Input::Accept, &data, 1);
        assert_eq!(menu.lan_game.dialog, None);
        assert_eq!(menu.screen, Screen::LanServers);
    }

    #[test]
    fn lan_games_are_created_joined_and_left() {
        use crate::lan_screens::{self as lan, Ask, Event, LobbyGame};
        let data = data();
        let typed = |text: &str| Keyboard::Accepted(format!("{text}\0").encode_utf16().collect());
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.screen = Screen::LanServers;
        // On a server: LAN Main, its Lobby asking the games.
        menu.lan_event(Event::Connected { hosting: false });
        assert_eq!(menu.screen, Screen::LanMain);
        assert!(menu.in_lan());
        menu.input(Input::Accept, &data, 1);
        assert_eq!(menu.screen, Screen::LanLobby);
        assert_eq!(menu.take_requests().lan_game, Some(Ask::Games));
        // Create Game: the LAN modes, the tracks, the online options, the
        // car.
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.screen, Screen::Modes);
        assert!(menu.modes_rows().len() >= 5);
        assert!(menu
            .modes_rows()
            .iter()
            .all(|row| row.kind != kind::FREE_RUN));
        // Outrun, in Free Run's place: no tracks, its two rows in the
        // options (`0x4B2A80`), Back to the modes (`0x4B2AF0`).
        let outrun = menu
            .modes_rows()
            .iter()
            .position(|r| r.kind == kind::OUTRUN);
        menu.mode = outrun.expect("Outrun is offered");
        menu.input(Input::Accept, &data, 3);
        assert_eq!(menu.screen, Screen::LanOptions);
        assert!([4091, 4092, 4093, 4094].contains(&menu.settings().current().track));
        // The mode is the filter's too: its own games are the ones listed.
        assert_eq!(menu.lan_game.options.kind, kind::OUTRUN);
        assert_eq!(
            menu.lan_game.option_rows[3].row,
            lan::OptionRow::OutrunPoints
        );
        menu.input(Input::Back, &data, 3);
        assert_eq!(menu.screen, Screen::Modes);
        menu.mode = 0;
        menu.input(Input::Accept, &data, 3);
        assert_eq!(menu.screen, Screen::Tracks);
        assert_eq!(menu.lan_game.options.kind, kind::CIRCUIT);
        menu.input(Input::Accept, &data, 4);
        assert_eq!(menu.screen, Screen::LanOptions);
        assert_eq!(menu.lan_game.option_rows[0].row, lan::OptionRow::Passworded);
        // A password asked and not typed: refused, then typed twice.
        menu.input(Input::Right, &data, 5);
        menu.input(Input::Accept, &data, 6);
        assert_eq!(
            menu.lan_game.dialog.as_ref().map(|d| d.text),
            Some(lan::text::PASSWORDS_DIFFER)
        );
        menu.input(Input::Accept, &data, 7);
        assert_eq!(menu.lan_game.dialog, None);
        for (step, typing) in [(8, lan::Typing::Password), (9, lan::Typing::Confirm)] {
            menu.input(Input::Down, &data, step);
            menu.input(Input::Accept, &data, step);
            assert_eq!(menu.lan_game.typing, Some(typing));
            assert!(menu.take_requests().lan_keyboard);
            assert_eq!(menu.lan_keyboard_label(), typing.title());
            menu.lan_keyboard_closed(typed("secret"));
        }
        menu.input(Input::Down, &data, 10);
        menu.input(Input::Accept, &data, 11);
        assert_eq!(menu.screen, Screen::Cars);
        menu.input(Input::Accept, &data, 12);
        let Some(Ask::Create(setup)) = menu.take_requests().lan_game else {
            panic!("no create");
        };
        assert_eq!((setup.kind, setup.track), (kind::CIRCUIT, 4011));
        assert_eq!(setup.options.password, "secret");
        assert_eq!(setup.car, data.pool[menu.cars[menu.car]].handle);
        // "Creating game..." holds the pad until the room.
        menu.input(Input::Back, &data, 13);
        assert_eq!(menu.screen, Screen::Cars);
        menu.lan_event(Event::InRoom);
        assert_eq!(menu.screen, Screen::LanRoom);
        assert_eq!(menu.lan_game.flow, lan::Flow::None);
        // A reconnection under the room (back from a race) keeps it.
        menu.lan_event(Event::Connected { hosting: false });
        assert_eq!(menu.screen, Screen::LanRoom);
        // "Chat Here", the last row: the keyboard, the line asked, the line
        // heard kept.
        menu.take_requests();
        menu.input(Input::Down, &data, 14);
        menu.input(Input::Accept, &data, 14);
        assert!(menu.take_requests().lan_keyboard);
        assert_eq!(menu.lan_game.typing, Some(crate::lan_screens::Typing::Chat));
        menu.lan_keyboard_closed(typed("  hi all "));
        assert_eq!(
            menu.take_requests().lan_game,
            Some(Ask::Chat {
                to: None,
                text: "hi all".into()
            })
        );
        menu.lan_event(Event::Chat(lan::ChatLine {
            name: "Host".into(),
            text: "hi all".into(),
            private: false,
            sent: true,
        }));
        let strings = crate::language::Strings::default();
        menu.lan_game.chat.lay(&strings, 100.0, &|_| 0.0);
        assert_eq!(menu.lan_game.chat.text(), "Host> hi all");
        // A player's menu: View Track Map and BACK, View Car once its car
        // has come; the room's chat is kept under both.
        let mut room = menu.lan_game.room.clone();
        room.track = 4021;
        room.players = vec![lan::RoomPlayer {
            slot: 2,
            ..lan::RoomPlayer::default()
        }];
        menu.lan_room(room.clone());
        menu.lan_game.room_row = 1;
        menu.input(Input::Accept, &data, 14);
        menu.input(Input::Accept, &data, 14);
        assert_eq!(menu.screen, Screen::LanViewTrack);
        assert_eq!(
            (menu.map_track(), menu.lan_viewed_slot()),
            (Some(4021), None)
        );
        assert!(menu.in_lan());
        menu.input(Input::Back, &data, 14);
        assert_eq!((menu.screen, menu.map_track()), (Screen::LanRoom, None));
        menu.input(Input::Accept, &data, 14);
        menu.input(Input::Down, &data, 14);
        menu.input(Input::Accept, &data, 14);
        assert_eq!(menu.screen, Screen::LanRoom);
        assert!(menu.lan_dialog_changes(&strings, 0.0).is_some());
        room.players[0].look = Some(lan::CarLook::default());
        menu.lan_room(room.clone());
        assert_eq!(menu.screen, Screen::LanViewCar);
        assert_eq!(menu.lan_viewed_slot(), Some(2));
        assert!(menu.lan_dialog_changes(&strings, 0.0).is_none());
        menu.input(Input::Back, &data, 14);
        assert_eq!(menu.screen, Screen::LanRoom);
        assert_eq!(menu.lan_game.chat.text(), "Host> hi all");
        // Out of the room: the question, Yes, LAN Main.
        menu.input(Input::Back, &data, 14);
        menu.input(Input::Left, &data, 15);
        menu.input(Input::Accept, &data, 16);
        assert_eq!(menu.take_requests().lan_game, Some(Ask::LeaveRoom));
        assert_eq!(menu.screen, Screen::LanMain);
        // The filter: Sprint, kept by BACK as by ACCEPT; the lobby again.
        menu.input(Input::Accept, &data, 17);
        assert!(menu.lan_game.lobby.games.is_empty());
        for _ in 0..3 {
            menu.input(Input::Right, &data, 17);
        }
        for (leave, kept) in [(Input::Back, kind::SPRINT), (Input::Accept, kind::DRAG)] {
            menu.input(Input::Accept, &data, 17);
            assert_eq!(menu.screen, Screen::LanFilters);
            assert!(menu.in_lan());
            menu.input(Input::Right, &data, 17);
            menu.take_requests();
            menu.input(leave, &data, 17);
            assert_eq!(menu.screen, Screen::LanLobby);
            assert_eq!(menu.take_requests().lan_game, Some(Ask::Games));
            assert_eq!(menu.lan_game.options.kind, kept);
            for _ in 0..3 {
                menu.input(Input::Right, &data, 17);
            }
        }
        for _ in 0..3 {
            menu.input(Input::Left, &data, 17);
        }
        // A locked game: the warning, its password, the join, the refusal,
        // the lobby.
        menu.lan_game.lobby.games = vec![LobbyGame {
            id: 6,
            name: "Garage".into(),
            password: true,
            ..LobbyGame::default()
        }];
        menu.input(Input::Right, &data, 18);
        menu.input(Input::Accept, &data, 18);
        assert_eq!(menu.screen, Screen::LanLobby);
        assert_eq!(
            menu.lan_dialog_package(),
            Some(crate::generic_dialog::LARGE)
        );
        menu.input(Input::Left, &data, 18);
        menu.input(Input::Accept, &data, 19);
        assert_eq!(menu.screen, Screen::LanPassword);
        assert!(menu.take_requests().lan_keyboard);
        menu.lan_keyboard_closed(typed("secret"));
        assert_eq!(menu.screen, Screen::LanLobby);
        assert_eq!(
            menu.take_requests().lan_game,
            Some(Ask::Join {
                game: 6,
                password: Some("secret".into())
            })
        );
        menu.lan_event(Event::Refused(lan::text::WRONG_PASSWORD));
        menu.input(Input::Accept, &data, 20);
        assert_eq!(menu.screen, Screen::LanLobby);
        assert_eq!(menu.lan_game.dialog, None);
        // Select Car keeps its car; Options comes back; BACK leaves LAN.
        menu.input(Input::Back, &data, 21);
        menu.input(Input::Right, &data, 22);
        menu.input(Input::Accept, &data, 23);
        assert_eq!(menu.screen, Screen::Cars);
        assert_eq!(menu.help_mask(&data, 0x1405), 0x405);
        menu.input(Input::Accept, &data, 24);
        assert!(matches!(menu.take_requests().lan_game, Some(Ask::Car(_))));
        assert_eq!(menu.screen, Screen::LanMain);
        menu.input(Input::Right, &data, 25);
        menu.input(Input::Accept, &data, 26);
        assert_eq!(menu.screen, Screen::OptionsMain);
        // LAN Options, the sixth and last icon in LAN (`0x4B6230`).
        assert_eq!(options_rows(true).len(), 6);
        assert_eq!(options_rows(false).len(), OPTIONS_ROWS.len());
        for _ in 0..8 {
            menu.input(Input::Right, &data, 26);
        }
        assert_eq!(menu.options_row, 5);
        menu.input(Input::Left, &data, 26);
        menu.input(Input::Back, &data, 27);
        assert_eq!(menu.screen, Screen::LanMain);
        menu.input(Input::Back, &data, 28);
        assert_eq!(
            menu.lan_game.dialog.as_ref().map(|d| d.text),
            Some(lan::text::CONFIRM_EXIT)
        );
        menu.input(Input::Left, &data, 29);
        menu.input(Input::Accept, &data, 30);
        assert_eq!(menu.take_requests().lan, Some(LanAsk::Leave));
        assert_eq!(menu.screen, Screen::LanServers);
        // A LAN screen's help bar has no EA Messenger (`0x54E70C`).
        menu.screen = Screen::LanLobby;
        assert_eq!(menu.help_mask(&data, 0x4401), 0x401);
    }

    #[test]
    fn lan_lists_joins_hosts_and_leaves() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = main_shown()
            .iter()
            .position(|&at| front_end::MAIN_ROWS[at].action == MainAction::Lan)
            .unwrap();
        menu.input(Input::Accept, &data, 1);
        assert_eq!(menu.screen, Screen::LanServers);
        assert_eq!(menu.take_requests().lan, Some(LanAsk::List));
        // Nothing listed: X asks nothing.
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.take_requests().lan, None);
        menu.lan = LanView {
            rows: vec![("One".into(), "1".into()), ("Two".into(), "3".into())],
            servers: 2,
            ..LanView::default()
        };
        menu.input(Input::Down, &data, 3);
        menu.input(Input::Down, &data, 4);
        assert_eq!(menu.lan_row, 1);
        menu.input(Input::Accept, &data, 5);
        assert_eq!(menu.take_requests().lan, Some(LanAsk::Join(1)));
        // Host LAN Server: the box, then the typed text.
        menu.input(Input::Reset, &data, 6);
        assert_eq!(menu.screen, Screen::LanName);
        assert!(menu.take_requests().lan_keyboard);
        let typed: Vec<u16> = "1.2.3.4:9900\0".encode_utf16().collect();
        menu.lan_keyboard_closed(Keyboard::Accepted(typed));
        assert_eq!(menu.screen, Screen::LanServers);
        assert_eq!(
            menu.take_requests().lan,
            Some(LanAsk::Typed("1.2.3.4:9900".into()))
        );
        // Cancelled: back to the list, nothing asked.
        menu.input(Input::Reset, &data, 7);
        menu.take_requests();
        menu.lan_keyboard_closed(Keyboard::Cancelled);
        assert_eq!(menu.screen, Screen::LanServers);
        assert_eq!(menu.take_requests().lan, None);
        // In a session BACK leaves it; listing, BACK closes the screen.
        menu.lan.session = true;
        menu.input(Input::Back, &data, 8);
        assert_eq!(menu.take_requests().lan, Some(LanAsk::Leave));
        assert_eq!(menu.screen, Screen::LanServers);
        menu.lan.session = false;
        menu.input(Input::Back, &data, 9);
        assert_eq!(menu.take_requests().lan, Some(LanAsk::Off));
        assert_eq!(menu.screen, Screen::Main);
        // The list's rows: the second highlighted, the rest hidden.
        let view = LanView {
            title: Some("Hosting Garage".into()),
            rows: vec![("One".into(), "1".into()), ("Two".into(), "3".into())],
            servers: 2,
            ..LanView::default()
        };
        let changes = lan_changes(&view, 1, 0.0);
        let name = |slot: usize| &changes.by_hash[&LAN_ROW_NAMES[slot]];
        assert_eq!(name(1).text.as_deref(), Some("Two"));
        assert_eq!(
            changes.by_hash[&LAN_ROW_RACERS[1]].text.as_deref(),
            Some("3")
        );
        assert_eq!(name(2).hidden, Some(true));
        assert_eq!(
            changes.by_hash[&LAN_ROW_BARS[1]].script.map(|s| s.0),
            Some(feng::feng_hash("HIGHLIGHT"))
        );
        assert_eq!(
            changes.by_hash[&LAN_TITLE].text.as_deref(),
            Some("Hosting Garage")
        );
    }

    #[test]
    fn rows_that_only_refuse_are_not_shown() {
        let shown: Vec<MainAction> = main_shown()
            .into_iter()
            .map(|at| front_end::MAIN_ROWS[at].action)
            .collect();
        assert_eq!(
            shown,
            [
                MainAction::Career,
                MainAction::QuickRace,
                MainAction::Lan,
                MainAction::Customize,
                MainAction::ProfileManager,
                MainAction::Options
            ]
        );
        assert_eq!(modes_shown(), quick_race::MODE_ROWS);
        assert_eq!(
            modes_shown().last().map(|row| row.kind),
            Some(kind::FREE_RUN)
        );
        for (remembered, want) in [
            (0, 1),
            (1, 0),
            (3, 1),
            (4, 2),
            (5, 3),
            (6, 4),
            (7, 5),
            (99, 5),
        ] {
            let menu = Menu::new(
                Remembered {
                    main: remembered,
                    ..Remembered::default()
                },
                1,
                true,
            );
            assert_eq!(menu.main, want, "remembered {remembered}");
        }
        let menu = Menu::new(
            Remembered {
                mode: 7,
                ..Remembered::default()
            },
            1,
            true,
        );
        assert_eq!(menu.mode, modes_shown().len() - 1);
    }

    /// The main menu's and the modes' rows as the original's screen table
    /// keeps them (`0x7F7DC8 +0x10`, `.data`): every step written
    /// (`0x543D40` -> `0x50B8C0`), kept across the port's restarts into and
    /// out of a race, gone at a start of the game (Quick Race highlighted,
    /// `0x4AEE30`; the first mode).
    #[test]
    fn the_rows_are_remembered_as_the_screen_table() {
        let data = data();
        let kept = Remembered {
            main: 1,
            mode: 5,
            ..Remembered::default()
        };
        // A start of the game: the splash, then Quick Race and Circuit.
        let menu = Menu::new(kept.clone(), 1, false);
        assert_eq!((menu.main, menu.mode), (1, 0));
        assert_eq!((menu.remembered.main, menu.remembered.mode), (0, 0));
        // Back from a race: Career and the fifth mode as they were left.
        let mut menu = Menu::new(kept, 1, true);
        assert_eq!((menu.main, menu.mode), (0, 4));
        // A step is remembered without an Accept: Right to Quick Race, in,
        // Right to the sixth mode and Back out.
        menu.input(Input::Right, &data, 2);
        assert_eq!(menu.remembered.main, 2);
        menu.input(Input::Accept, &data, 3);
        assert_eq!(menu.screen, Screen::Modes);
        menu.input(Input::Right, &data, 4);
        assert_eq!(menu.remembered.mode, 6);
        menu.input(Input::Back, &data, 5);
        assert_eq!(menu.screen, Screen::Main);
        // LAN's place (the fourth of the original's seven) after a step
        // right past the hidden Online, then Customize's.
        menu.input(Input::Right, &data, 6);
        assert_eq!(menu.remembered.main, 4);
        menu.input(Input::Right, &data, 7);
        assert_eq!(menu.remembered.main, 5);
        let back = Menu::new(menu.remembered.clone(), 8, true);
        assert_eq!((back.main, back.mode), (3, 5));
    }

    /// Each icon screen slides to its own current row (v77.1's Profile
    /// Manager and Options kept their first icon at the centre).
    #[test]
    fn each_icon_screen_slides_to_its_own_row() {
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = 2;
        menu.mode = 3;
        menu.manager = 1;
        menu.options_row = 4;
        menu.car = 5;
        for (screen, want) in [
            (Screen::Main, 2),
            (Screen::Modes, 3),
            (Screen::ProfileManager, 1),
            (Screen::OptionsMain, 4),
            (Screen::Cars, 5),
        ] {
            menu.screen = screen;
            assert_eq!(menu.slide_target(), want, "{screen:?}");
        }
    }

    fn data() -> Data {
        let track = |id: i16, flags: u32, region: &str| Track {
            id,
            name: format!("({id})"),
            region: region.to_string(),
            location: 0,
            drift_type: 0,
            sprint: false,
            reverse: false,
            disabled: 0,
            flags,
            length: 1000,
            default_ticks: [0; 2],
            default_scores: [0; 2],
        };
        Data {
            tracks: vec![
                track(4011, 1, "L4RA"),
                track(4012, 1, "L4RA"),
                track(4401, 2, "L4RD"),
            ],
            events: vec![EventTracks {
                hash: 7,
                slots: vec![(4011, 2), (4401, 2), (4012, 0)],
            }],
            done: Vec::new(),
            pool: quick_race_cars::stock_pool(
                &[(0, "PEUGOT".to_string()), (3, "RX8".to_string())],
                &|_, _| false,
                &|_| true,
            ),
            units: 0,
            manual: true,
            held: |region| region != "L4RD",
            named: true,
            started: false,
            profiles: Vec::new(),
            active: None,
            memcard: Default::default(),
            my_cars_free: true,
            my_cars_unread: false,
            my_cars_pending: false,
            records: Default::default(),
            logos: [("RX8".to_string(), [0x11, 0x22])].into_iter().collect(),
        }
    }

    fn utf16(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// A splash left ready at `now`.
    fn past_splash(menu: &mut Menu, data: &Data) {
        menu.tick(16_002);
        menu.tick(17_000);
        menu.input(Input::Accept, data, 17_001);
    }

    /// No profile named: the splash goes to the question (`MC_Main` `0x121`)
    /// with No focused; Yes opens the keyboard, a cancel asks again, a name
    /// of nothing but refused characters reopens the keyboard, a name goes
    /// to the confirm held at once (Autosave clear: none named), and the
    /// confirm's Yes writes it with the library's "Save complete.", whose
    /// Continue goes to the main menu, named.
    #[test]
    fn a_new_profile_is_asked_after_the_splash() {
        let data = Data {
            named: false,
            ..data()
        };
        let mut menu = Menu::new(Remembered::default(), 1, false);
        past_splash(&mut menu, &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Ask));
        assert_eq!(menu.profile_focus, 1, "No focused");
        assert_eq!(menu.take_requests(), ProfileRequests::default());
        // The Quit prompt does not open over it.
        menu.input(Input::Quit, &data, 17_002);
        assert_eq!(menu.quit, None);
        menu.input(Input::Left, &data, 17_003);
        assert_eq!(menu.profile_focus, 0);
        menu.input(Input::Accept, &data, 17_004);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Entry));
        assert!(menu.take_requests().keyboard);
        // The pad does nothing while the keyboard is up.
        assert_eq!(menu.input(Input::Accept, &data, 17_005), None);
        menu.keyboard_closed(Keyboard::Cancelled, &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Ask));
        assert_eq!(menu.profile_focus, 1);
        menu.input(Input::Up, &data, 17_006);
        menu.input(Input::Accept, &data, 17_007);
        menu.take_requests();
        menu.keyboard_closed(Keyboard::Accepted(utf16("!!")), &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Entry));
        assert!(menu.take_requests().keyboard, "the box again");
        menu.keyboard_closed(Keyboard::Accepted(utf16("Player!99ABCDEFGHI")), &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(
            menu.typed.as_deref(),
            Some("Player99ABCDEFG"),
            "15 of the box's characters (ours; the original's 7)"
        );
        let requests = menu.take_requests();
        assert_eq!(requests.hold.as_deref(), Some("Player99ABCDEFG"));
        assert_eq!(requests.save, None);
        assert_eq!(menu.profile_focus, 1, "No focused");
        menu.input(Input::Left, &data, 17_008);
        assert_eq!(menu.input(Input::Accept, &data, 17_009), None);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Done(Card::Saved)));
        let requests = menu.take_requests();
        assert_eq!(requests.save.as_deref(), Some("Player99ABCDEFG"));
        assert!(!requests.overwrite);
        // The report's one button: any direction stays, Accept goes on.
        menu.input(Input::Left, &data, 17_010);
        assert_eq!(menu.input(Input::Back, &data, 17_011), None);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Done(Card::Saved)));
        assert_eq!(menu.input(Input::Accept, &data, 17_012), None);
        assert_eq!(menu.screen, Screen::Main);
        assert!(menu.named(&data));
        // Career's screen, its first row now Start New Career into it.
        menu.main = 0;
        assert_eq!(menu.input(Input::Accept, &data, 17_013), None);
        assert_eq!(menu.screen, Screen::StartCareer);
        assert_eq!(menu.input(Input::Accept, &data, 17_014), Some(Exit::Career));
    }

    /// Career unnamed: its screen's Start New Career asks first
    /// (`0x4AF090`); No leaves no career started, back on Career's screen
    /// (`0x4AF2C0`); the confirm's No holds the name unsaved and goes in
    /// (`0x1000`: `0x461A18EE`); the confirm's Yes writes it, and the
    /// report's Continue goes in. BACK does nothing in Career's mode
    /// (`0x60`).
    #[test]
    fn career_asks_for_a_profile_when_none_is_named() {
        let data = Data {
            named: false,
            ..data()
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = 0;
        assert_eq!(menu.input(Input::Accept, &data, 1), None);
        assert_eq!(menu.screen, Screen::StartCareer);
        assert_eq!(menu.start_row, 0);
        assert_eq!(menu.input(Input::Accept, &data, 2), None);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Ask));
        assert_eq!(menu.profile_origin, ProfileOrigin::Career);
        menu.input(Input::Back, &data, 3);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Ask), "BACK");
        assert_eq!(menu.input(Input::Accept, &data, 3), None, "No: no career");
        assert_eq!(menu.screen, Screen::StartCareer);
        menu.input(Input::Accept, &data, 4);
        menu.input(Input::Left, &data, 5);
        menu.input(Input::Accept, &data, 6);
        menu.keyboard_closed(Keyboard::Accepted(utf16("Racer1")), &data);
        // The confirm's No: held, unsaved, into the career.
        assert_eq!(menu.input(Input::Accept, &data, 7), Some(Exit::Career));
        let requests = menu.take_requests();
        assert_eq!(
            (requests.hold.as_deref(), requests.save),
            (Some("Racer1"), None)
        );
        // From Career, the confirm's Yes writes it; Continue goes in.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = 0;
        menu.input(Input::Accept, &data, 1);
        menu.input(Input::Accept, &data, 2);
        menu.input(Input::Left, &data, 3);
        menu.input(Input::Accept, &data, 4);
        menu.keyboard_closed(Keyboard::Accepted(utf16("Racer2")), &data);
        menu.input(Input::Left, &data, 5);
        assert_eq!(menu.input(Input::Accept, &data, 6), None);
        assert_eq!(menu.take_requests().save.as_deref(), Some("Racer2"));
        assert_eq!(menu.input(Input::Accept, &data, 7), Some(Exit::Career));
        // A cancelled name where the question was not asked: Career's
        // screen (`0x20000`).
        let named = data_named();
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 1.0);
        menu.open_start_career();
        menu.start_row = 1;
        menu.input(Input::Accept, &named, 1);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Warn));
        yes(&mut menu, &named);
        menu.keyboard_closed(Keyboard::Cancelled, &named);
        assert_eq!(menu.screen, Screen::StartCareer);
    }

    fn data_named() -> Data {
        Data {
            started: true,
            ..data()
        }
    }

    /// A named profile never sees the question: the splash goes to the main
    /// menu, Career to its screen and its first row in.
    #[test]
    fn a_named_profile_is_never_asked() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, false);
        past_splash(&mut menu, &data);
        assert_eq!(menu.screen, Screen::Main);
        menu.main = 0;
        assert_eq!(menu.input(Input::Accept, &data, 17_002), None);
        assert_eq!(menu.screen, Screen::StartCareer);
        assert_eq!(menu.input(Input::Accept, &data, 17_003), Some(Exit::Career));
    }

    /// `UI_StartCareer`'s rows as `0x4AF110` builds them, read against the
    /// executable: the three rows' vtables (`0x790CB8`, `0x790CC0`,
    /// `0x790CC8`) and their actions' calls, the icons and labels pushed to
    /// `0x51F670`, the profile test (`0x502FE0` on `0x83A9E0`: `+0x20`, the
    /// named flag `0x83AA00`), the career's flag `0x86347C`, the title and
    /// the labels' English.
    #[test]
    fn career_s_screen_has_the_original_s_rows() {
        use front_end::{start_new, start_rows, StartAction, START_LOAD, START_RESUME};
        let actions = |named, started| -> Vec<StartAction> {
            start_rows(named, started)
                .iter()
                .map(|row| row.action)
                .collect()
        };
        assert_eq!(
            actions(true, false),
            [StartAction::Enter, StartAction::Load]
        );
        assert_eq!(
            actions(true, true),
            [
                StartAction::Enter,
                StartAction::NewProfile,
                StartAction::Load
            ]
        );
        assert_eq!(
            actions(false, false),
            [StartAction::NewProfile, StartAction::Load]
        );
        assert_eq!(actions(false, true), actions(false, false));
        assert_eq!(start_rows(true, true)[0], START_RESUME);
        assert_eq!(
            start_rows(true, false)[0].label,
            start_new(StartAction::Enter).label
        );
        if let Ok(file) = std::fs::read("../nfsu2/LANGUAGES/English.bin") {
            let english = crate::language::Strings::parse(&file);
            for (row, text) in [
                (START_RESUME, "Resume Career"),
                (start_new(StartAction::Enter), "Start New Career"),
                (START_LOAD, "Load Game"),
            ] {
                assert_eq!(english.get(row.label), Some(text));
            }
            assert_eq!(english.get(front_end::START_TITLE), Some("Career"));
        }
    }

    /// Career's screen as the profile and career stand: a started career's
    /// Resume Career enters it, its Start New Career warns of the loss and
    /// asks a new name (`0x21961`'s state 1), BACK the main menu; the row
    /// remembered for the next visit; Load Game the list, a load from it
    /// into the career, BACK from the list to Career's screen.
    #[test]
    fn career_s_screen_runs_its_rows() {
        let data = Data {
            started: true,
            profiles: vec!["Racer".to_string(), "Other".to_string()],
            ..data()
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = 0;
        menu.input(Input::Accept, &data, 1);
        assert_eq!(menu.screen, Screen::StartCareer);
        assert_eq!(package_of(menu.screen), front_end::START_CAREER);
        assert_eq!(menu.input(Input::Accept, &data, 2), Some(Exit::Career));
        // Start New Career: the loss's warning first.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.open_start_career();
        menu.input(Input::Right, &data, 2);
        assert_eq!(menu.start_row, 1);
        assert_eq!(menu.remembered.start, 2);
        menu.input(Input::Accept, &data, 3);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Warn));
        assert_eq!(menu.profile_origin, ProfileOrigin::Career);
        // No: back on Career's screen, on its row.
        menu.input(Input::Accept, &data, 4);
        assert_eq!(menu.screen, Screen::StartCareer);
        menu.screen = Screen::Main;
        menu.open_start_career();
        assert_eq!(menu.start_row, 1, "remembered");
        // Yes: a new profile's name. Under Autosave with one named, Career
        // does not ask the save (`0x200` clear): written, and in once it is
        // (`requests.enter_career`), the library quiet (`0x500`).
        menu.input(Input::Accept, &data, 5);
        menu.input(Input::Left, &data, 6);
        menu.input(Input::Accept, &data, 7);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Entry));
        menu.keyboard_closed(Keyboard::Accepted(utf16("Fresh")), &data);
        let requests = menu.take_requests();
        assert_eq!(requests.save.as_deref(), Some("Fresh"));
        assert!(requests.fresh && requests.enter_career);
        // A new save: 0x400 set, 0x100 left clear (0x4E8F17) until the save
        // is done outside the Profile Manager (0x4C6270).
        assert!(!menu.card.auto_yes && menu.card.quiet && menu.card.mode);
        menu.card_saved();
        assert!(menu.card.auto_yes);
        // On Prompt the confirm is asked.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 1.0);
        menu.open_start_career();
        menu.start_row = 1;
        menu.input(Input::Accept, &data, 3);
        yes(&mut menu, &data);
        menu.keyboard_closed(Keyboard::Accepted(utf16("Fresh")), &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        // BACK: the main menu.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.open_start_career();
        menu.input(Input::Back, &data, 2);
        assert_eq!(menu.screen, Screen::Main);
        // Load Game: the list on its first row; BACK to Career's screen.
        menu.open_start_career();
        menu.input(Input::Right, &data, 3);
        menu.input(Input::Right, &data, 4);
        assert_eq!(menu.start_row, 2);
        menu.input(Input::Accept, &data, 5);
        assert_eq!(menu.screen, Screen::ProfileList(ListPurpose::Load));
        assert_eq!(menu.profile_row, 0);
        menu.input(Input::Back, &data, 6);
        assert_eq!(menu.screen, Screen::StartCareer);
        // The pick with a profile named asks the loss; Yes loads it, and
        // the report's Continue goes into the career.
        menu.input(Input::Accept, &data, 7);
        menu.input(Input::Down, &data, 8);
        menu.input(Input::Accept, &data, 9);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::LoadLose));
        assert_eq!(menu.profile_focus, 1, "No focused");
        menu.input(Input::Left, &data, 10);
        assert_eq!(menu.input(Input::Accept, &data, 11), None);
        assert_eq!(
            menu.screen,
            Screen::Profile(ProfileStep::Done(Card::Loaded))
        );
        assert_eq!(menu.take_requests().load.as_deref(), Some("Other"));
        assert_eq!(menu.input(Input::Accept, &data, 12), Some(Exit::Career));
        // The loss's No leaves to Career's screen, not the list.
        menu.open_start_career();
        menu.start_row = 2;
        menu.input(Input::Accept, &data, 13);
        menu.input(Input::Accept, &data, 14);
        menu.input(Input::Accept, &data, 15);
        assert_eq!(menu.screen, Screen::StartCareer);
        // The Profile Manager's Load stays the manager's.
        menu.screen = Screen::ProfileManager;
        menu.manager = 1;
        menu.input(Input::Accept, &data, 16);
        menu.input(Input::Accept, &data, 17);
        yes(&mut menu, &data);
        assert_eq!(menu.input(Input::Accept, &data, 18), None);
        assert_eq!(menu.screen, Screen::ProfileManager);
        // No profiles: Load Game's "No profiles were found.", OK back.
        let none = Data {
            profiles: Vec::new(),
            ..data
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.open_start_career();
        menu.start_row = 2;
        menu.input(Input::Accept, &none, 20);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::NoneFound));
        menu.input(Input::Accept, &none, 21);
        assert_eq!(menu.screen, Screen::StartCareer);
        // The remembered row rides in the front end's file; a fresh start of
        // the game forgets it.
        let mut remembered = Remembered::default();
        remembered.start = 3;
        let back = Remembered::parse(&remembered.format());
        assert_eq!(back.start, 3);
        assert_eq!(Menu::new(back.clone(), 1, false).remembered.start, 0);
        assert_eq!(Menu::new(back, 1, true).remembered.start, 3);
    }

    /// `MC_Main.fng`'s objects at each step, against the package in
    /// `FRONTEND/FrontB.lzc` when the data is there: the question and its
    /// buttons with No highlighted, the name's box hidden; the entry's box
    /// shown, the question and the buttons hidden; the confirm's text with
    /// the name.
    #[test]
    fn the_profile_screen_tells_mc_main() {
        let Ok(file) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let word = crate::language::Strings::parse(&file);
        let word = &word;
        let mut menu = Menu::new(Remembered::default(), 1, true);
        let mut data = data();
        if let Ok(loc) = std::fs::read("../nfsu2/memcard/LOCALE_ENGLISH.loc") {
            data.memcard = memcard::words(&loc);
        }
        let ask = menu.profile_changes(ProfileStep::Ask, &data, word, 0.0);
        assert_eq!(
            ask.by_hash[&MC_BLURB].text.as_deref(),
            Some("Would you like to create a new profile?")
        );
        assert_eq!(ask.by_hash[&MC_NAME_ENTRY].hidden, Some(true));
        assert_eq!(ask.by_hash[&MC_BUTTONS[0]].text.as_deref(), Some("Yes"));
        // A label the file lacks leaves the package's own text (`0x50C900`).
        let bare = menu.profile_changes(
            ProfileStep::Ask,
            &data,
            &crate::language::Strings::default(),
            0.0,
        );
        assert_eq!(bare.by_hash[&MC_BLURB].text, None);
        assert_eq!(bare.by_hash[&MC_BUTTONS[0]].text, None);
        assert_eq!(bare.by_hash[&MC_HEADER].text, None);
        assert_eq!(
            ask.by_hash[&MC_BUTTONS[1]].script.map(|s| s.0),
            Some(HIGHLIGHT)
        );
        assert_eq!(
            ask.by_hash[&MC_BUTTONS[0]].script.map(|s| s.0),
            Some(UNHIGHLIGHT)
        );
        let entry = menu.profile_changes(ProfileStep::Entry, &data, word, 0.0);
        assert_eq!(entry.by_hash[&MC_NAME_ENTRY].hidden, Some(false));
        assert_eq!(entry.by_hash[&MC_BLURB].hidden, Some(true));
        assert_eq!(entry.by_hash[&MC_NAME_TEXT].text.as_deref(), Some("NAME"));
        assert_eq!(entry.by_hash[&MC_BUTTONS[0]].hidden, Some(true));
        assert_eq!(
            entry.by_hash[&MC_HEADER].text.as_deref(),
            Some("Create Profile")
        );
        menu.typed = Some("Player".into());
        let confirm = menu.profile_changes(ProfileStep::Confirm, &data, word, 0.0);
        assert_eq!(
            confirm.by_hash[&MC_BLURB].text.as_deref(),
            Some("Are you sure you want to save^the profile named Player?")
        );
        // The library's question by its words, the name for `%1`; a
        // report's one button, `BUTTON3`, focused, the pair hidden.
        let delete = menu.profile_changes(ProfileStep::DeleteAsk, &data, word, 0.0);
        assert_eq!(
            delete.by_hash[&MC_BLURB].text.as_deref(),
            Some("Are you sure you want to delete Player?")
        );
        assert_eq!(delete.by_hash[&MC_BUTTONS[1]].text.as_deref(), Some("No"));
        assert_eq!(delete.by_hash[&MC_SPARE_BUTTONS[0]].hidden, Some(true));
        let done = menu.profile_changes(ProfileStep::Done(Card::Deleted), &data, word, 0.0);
        assert_eq!(
            done.by_hash[&MC_BLURB].text.as_deref(),
            Some("Save game deleted.")
        );
        assert_eq!(done.by_hash[&MC_BUTTONS[0]].hidden, Some(true));
        assert_eq!(done.by_hash[&MC_SPARE_BUTTONS[0]].hidden, Some(false));
        assert_eq!(
            done.by_hash[&MC_SPARE_BUTTONS[0]].text.as_deref(),
            Some("Continue")
        );
        assert_eq!(
            done.by_hash[&MC_SPARE_BUTTONS[0]].script.map(|s| s.0),
            Some(HIGHLIGHT)
        );
        let none = menu.profile_changes(ProfileStep::NoneFound, &data, word, 0.0);
        assert_eq!(
            none.by_hash[&MC_SPARE_BUTTONS[0]].text.as_deref(),
            Some("OK")
        );
        let Ok(raw) = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc") else {
            return;
        };
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let Some(package) = crate::feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(MC_MAIN))
            .map(|(_, body)| Package::parse(&body))
        else {
            panic!("MC_Main.fng is in FrontB.lzc");
        };
        for hash in [MC_BLURB, MC_HEADER, MC_NAME_ENTRY, MC_NAME_TEXT]
            .into_iter()
            .chain(MC_BUTTONS)
            .chain(MC_BUTTON_FRAMES)
            .chain(MC_SPARE_BUTTONS)
        {
            assert!(
                package.objects.iter().any(|object| object.hash == hash),
                "{hash:08X} in MC_Main.fng"
            );
        }
        // The entry box drawn for the entry alone, by its `Show`; before and
        // after the screens drew the rest (`feng::rest_check`), the screen
        // differs only where the rest moves or hides as the PC's.
        use crate::feng::rest_check::{fonts_and_strings, unexplained};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let entry_box = package
            .objects
            .iter()
            .position(|object| object.hash == MC_NAME_ENTRY)
            .unwrap();
        let mut failures = Vec::new();
        for step in [
            ProfileStep::Ask,
            ProfileStep::Entry,
            ProfileStep::Confirm,
            ProfileStep::Done(Card::Saved),
        ] {
            let changes = menu.profile_changes(step, &data, word, 0.0);
            let drawn = crate::feng::quads(&package, &changes, &fonts, &strings);
            let boxed = drawn.iter().any(|quad| {
                quad.colours[0][3] > 0
                    && (quad.object == entry_box
                        || package.objects[entry_box].children.contains(&quad.object))
            });
            assert_eq!(boxed, step == ProfileStep::Entry, "{step:?}");
            failures.extend(unexplained(&package, &changes, &fonts, &strings, &[]));
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    #[test]
    fn a_quick_race_goes_through_the_screens() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, false);
        assert_eq!(menu.screen, Screen::Splash);
        assert_eq!(menu.input(Input::Accept, &data, 2), None);
        assert_eq!(menu.screen, Screen::Splash);
        menu.tick(16_002);
        assert_eq!(menu.screen, Screen::Splash);
        menu.tick(17_000);
        assert!(menu.splash.ready);
        menu.input(Input::Accept, &data, 17_001);
        assert_eq!(menu.screen, Screen::Main);
        // Quick Race, the second row, is the first selection.
        assert_eq!(menu.main, 1);
        menu.input(Input::Accept, &data, 17_002);
        assert_eq!(menu.screen, Screen::Modes);
        menu.input(Input::Accept, &data, 17_003);
        assert_eq!(menu.screen, Screen::Tracks);
        // 4011 unlocked by its flag, 4012 locked and last.
        assert_eq!(menu.tracks.len(), 2);
        assert!(menu.tracks[1].locked);
        menu.input(Input::Right, &data, 17_004);
        assert_eq!(menu.remembered.settings.current().track, 4012);
        menu.input(Input::Accept, &data, 17_005);
        assert_eq!(menu.screen, Screen::Tracks);
        menu.input(Input::Left, &data, 17_006);
        menu.input(Input::Accept, &data, 17_007);
        assert_eq!(menu.screen, Screen::Options);
        menu.input(Input::Accept, &data, 17_008);
        assert_eq!(menu.screen, Screen::Cars);
        // The stock PEUGOT is a base car; the RX8 is not unlocked.
        assert_eq!(menu.cars.len(), 1);
        menu.input(Input::Accept, &data, 17_009);
        assert_eq!(menu.screen, Screen::Transmission);
        // The PC's dialog opens on its second button, Auto, whatever was
        // chosen last (`0x52CE40(pkg, 0xB8A7C6CD)`); Manual is a step left.
        assert!(data.manual);
        assert_eq!(menu.transmission, 1);
        let Some(english) = english() else {
            return;
        };
        let changes = menu.transmission_changes(&english, 0.0);
        let text = changes
            .by_hash
            .get(&DIALOG_TEXT)
            .and_then(|c| c.text.clone());
        assert_eq!(text.as_deref(), Some("Transmission:"));
        assert_eq!(
            changes
                .by_hash
                .get(&DIALOG_NO_BOX)
                .and_then(|c| c.script)
                .map(|s| s.0),
            Some(HIGHLIGHT)
        );
        menu.input(Input::Left, &data, 17_010);
        let exit = menu.input(Input::Accept, &data, 17_010);
        match exit {
            Some(Exit::QuickRace { setup, car, manual }) => {
                assert_eq!(setup.track, 4011);
                assert_eq!(setup.opponents, 3);
                assert_eq!(car, "stock:PEUGOT");
                assert!(manual);
            }
            other => panic!("{other:?}"),
        }
        // Ask for Transmission off: Accept starts on the stored choice.
        menu.screen = Screen::Cars;
        menu.settings.set(pause_menu::Key::AskForTransmission, 0.0);
        match menu.input(Input::Accept, &data, 17_011) {
            Some(Exit::QuickRace { manual, .. }) => assert_eq!(manual, data.manual),
            other => panic!("{other:?}"),
        }
    }

    /// The options as the original runs them: the cursor passes Laps
    /// while Lap KO greys it (`0x5390E0`), the car screen's BACK builds the
    /// options anew on their first row (`0x4FA470`), and the track screen
    /// and the mode screen clear Lap KO as they build (`0x4E2F30`,
    /// `0x4B2D60`); the title is `QR_GAME_OPTIONS` (`0x4EF4CD`).
    #[test]
    fn lap_ko_and_the_options_cursor_are_the_originals() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, false);
        menu.tick(17_000);
        for now in 17_001..17_004 {
            menu.input(Input::Accept, &data, now);
        }
        assert_eq!(menu.screen, Screen::Tracks);
        menu.input(Input::Accept, &data, 17_004);
        assert_eq!(menu.screen, Screen::Options);
        let at =
            |menu: &Menu, row: OptionRow| menu.options.iter().position(|a| a.row == row).unwrap();
        let ko = at(&menu, OptionRow::LapKnockout);
        let laps = at(&menu, OptionRow::Laps);
        assert_eq!(laps, ko + 1);
        menu.option = ko;
        menu.input(Input::Right, &data, 17_005);
        assert_eq!(menu.settings().current().lap_ko, 1);
        assert!(!menu.options[laps].enabled);
        menu.input(Input::Down, &data, 17_006);
        assert_eq!(menu.option, laps + 1, "Laps passed going down");
        menu.input(Input::Up, &data, 17_007);
        assert_eq!(menu.option, ko, "and going up");
        menu.input(Input::Accept, &data, 17_008);
        assert_eq!(menu.screen, Screen::Cars);
        menu.option = 4;
        menu.input(Input::Back, &data, 17_009);
        assert_eq!(menu.screen, Screen::Options);
        assert_eq!(menu.option, 0, "the options built anew");
        assert_eq!(
            menu.settings().current().lap_ko,
            1,
            "kept to the car and back"
        );
        menu.input(Input::Back, &data, 17_010);
        assert_eq!(menu.screen, Screen::Tracks);
        assert_eq!(menu.settings().current().lap_ko, 0, "the tracks clear it");
        menu.remembered.settings.current_mut().lap_ko = 1;
        menu.input(Input::Back, &data, 17_011);
        assert_eq!(menu.screen, Screen::Modes);
        assert_eq!(menu.settings().current().lap_ko, 0, "the modes clear it");
    }

    /// The track screen as `0x4CE170` fills it: the selected track's
    /// `TRACK_NAME_<id>` in `TRACK_NAME`, where the package says "Option
    /// title", and "Track Number DEBUG" hidden (the screenshots of
    /// 2026-11-15 had the placeholder and a "4/8" there).
    #[test]
    fn the_track_screen_names_its_track() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, false);
        menu.tick(17_000);
        menu.input(Input::Accept, &data, 17_001);
        menu.input(Input::Accept, &data, 17_002);
        menu.input(Input::Accept, &data, 17_003);
        assert_eq!(menu.screen, Screen::Tracks);
        let Ok(raw) = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc") else {
            return;
        };
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let package = crate::feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(quick_race::TRACK_SELECT))
            .map(|(_, body)| Package::parse(&body))
            .expect("UI_QRTrackSelect.fng in FrontB.lzc");
        for hash in [TRACK_NAME, TRACK_NUMBER, TRACK_MAP, TRACK_MAP_IMAGE] {
            assert!(package.objects.iter().any(|object| object.hash == hash));
        }
        let Some((fonts, _)) = crate::feng::rest_check::fonts_and_strings() else {
            return;
        };
        let strings = crate::language::Strings::default();
        let label = |key: &str| Some(format!("<{key}>"));
        let car_name = |_: &PoolCar| String::new();
        let changes = menu.changes(
            &package, &fonts, &data, 0.0, 0.0, &strings, &label, &car_name,
        );
        let id = menu.tracks[menu.track.index].track.id;
        assert_eq!(
            changes.by_hash[&TRACK_NAME].text.as_deref(),
            Some(format!("<TRACK_NAME_{id}>").as_str())
        );
        assert_eq!(changes.by_hash[&TRACK_NUMBER].hidden, Some(true));
    }

    /// Create Game's Quick Race screens under a session's own titles
    /// (`0x4E2A50`, `0x4E2F30`), and the room's views: View Track Map on
    /// the game's track, its direction's name and its icon, View Car on the
    /// player's name and logos.
    #[test]
    fn a_lan_session_s_titles_and_views() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        use crate::lan_screens as lan;
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, true);
        let shown = |menu: &Menu| {
            let name = package_of(menu.screen);
            let package = package(front_end::BUNDLE, name).expect(name);
            let label = |key: &str| Some(format!("<{key}>"));
            let car_name = |_: &PoolCar| String::new();
            let changes = menu.changes(
                &package, &fonts, &data, 0.0, 0.0, &strings, &label, &car_name,
            );
            (package, changes)
        };
        let text = |changes: &Changes, hash: u32| {
            let change = changes.by_hash.get(&hash);
            change.and_then(|c| c.text.clone()).unwrap_or_default()
        };
        menu.open_lan_create();
        assert_eq!(
            text(&shown(&menu).1, quick_race::HEADER_TEXT),
            "Race Mode Select"
        );
        menu.open_tracks(&data);
        assert_eq!(
            text(&shown(&menu).1, quick_race::HEADER_TEXT),
            "Track Select"
        );
        menu.lan_game.flow = lan::Flow::None;
        assert_eq!(text(&shown(&menu).1, quick_race::HEADER_TEXT), "");
        // The room's game: a track of the data's, run backward.
        menu.lan_game.viewing = Some(lan::Viewing::Track);
        menu.screen = Screen::LanRoom;
        menu.lan_room(lan::RoomView {
            kind: kind::CIRCUIT,
            track: 4012,
            reverse: true,
            players: vec![lan::RoomPlayer {
                name: "Guest".into(),
                look: Some(lan::CarLook {
                    model: "RX8".into(),
                    bars: [0.5; 3],
                }),
                ..lan::RoomPlayer::default()
            }],
            ..lan::RoomView::default()
        });
        let (package, changes) = shown(&menu);
        assert_eq!(text(&changes, quick_race::HEADER_TEXT), "Track Select");
        assert_eq!(text(&changes, TRACK_NAME), "<REVERSE_TRACK_NAME_4012>");
        assert_eq!(
            text(&changes, TRACK_TYPE),
            strings.resolve(quick_race::type_label(kind::CIRCUIT))
        );
        for hash in [TRACK_NAME, TRACK_TYPE, TRACK_MAP_IMAGE] {
            assert!(package.objects.iter().any(|object| object.hash == hash));
        }
        let icon = quick_race_tracks::icon(&data.tracks[1], false, kind::CIRCUIT);
        assert!(changes
            .by_index
            .values()
            .any(|change| change.texture == Some(icon) && change.hidden == Some(false)));
        menu.lan_game.viewing = Some(lan::Viewing::Car(0));
        menu.lan_views();
        let (package, changes) = shown(&menu);
        assert_eq!(text(&changes, quick_race::HEADER_TEXT), "Guest");
        for (hash, texture) in [(MANUFACTURER_LOGO, 0x11), (CAR_BADGE, 0x22)] {
            assert!(package.objects.iter().any(|object| object.hash == hash));
            assert_eq!(changes.by_hash[&hash].texture, Some(texture));
        }
    }

    /// The car screen binds the selected car's maker's logo and badge
    /// (`0x4B2310`): v80's Customize drew a white and a blank tile there
    /// (a screenshot of 2026-11-30, 22:04).
    #[test]
    fn the_car_screen_shows_the_cars_logos() {
        let mut data = data();
        data.pool
            .push(quick_race_cars::my_car(4, Some(3), "RX8", true));
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = main_shown()
            .iter()
            .position(|&at| front_end::MAIN_ROWS[at].action == MainAction::Customize)
            .unwrap();
        menu.input(Input::Accept, &data, 1);
        menu.input(Input::Right, &data, 2);
        assert_eq!(data.pool[menu.cars[menu.car]].name, "RX8");
        let Ok(raw) = std::fs::read("../nfsu2/FRONTEND/FrontB.lzc") else {
            return;
        };
        let bundle = if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).unwrap()
        } else {
            raw
        };
        let package = crate::feng::packages(&bundle)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(quick_race::CAR_SELECT))
            .map(|(_, body)| Package::parse(&body))
            .expect("UI_QRCarSelect.fng in FrontB.lzc");
        for hash in [MANUFACTURER_LOGO, CAR_BADGE] {
            assert!(package.objects.iter().any(|object| object.hash == hash));
        }
        let Some((fonts, _)) = crate::feng::rest_check::fonts_and_strings() else {
            return;
        };
        let strings = crate::language::Strings::default();
        let label = |_: &str| None;
        let car_name = |_: &PoolCar| String::new();
        let changes = menu.changes(
            &package, &fonts, &data, 0.0, 0.0, &strings, &label, &car_name,
        );
        assert_eq!(changes.by_hash[&MANUFACTURER_LOGO].texture, Some(0x11));
        assert_eq!(changes.by_hash[&CAR_BADGE].texture, Some(0x22));
    }

    #[test]
    fn a_drag_on_a_region_the_port_lacks_is_refused() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.input(Input::Accept, &data, 2);
        menu.input(Input::Right, &data, 3);
        menu.input(Input::Right, &data, 4);
        menu.input(Input::Accept, &data, 5);
        assert_eq!(menu.remembered.settings.kind, kind::DRAG);
        assert_eq!(menu.screen, Screen::Tracks);
        menu.input(Input::Accept, &data, 6);
        assert_eq!(menu.screen, Screen::Tracks);
        assert!(menu.notice.is_some());
        menu.tick(6 + NOTICE_TICKS + 1);
        assert!(menu.notice.is_none());
    }

    /// Each input's sound (item 38, `fe_sounds`): the splash's press
    /// START, the main menu's icon row LEFT or RIGHT and nothing at its end,
    /// Quick Race SELECT and back BACK, the Quit prompt nothing as it opens
    /// and its Cancel BACK, a refused row WRONG, the cars' LEFT and RIGHT on the
    /// car selector, Career's start SELECT.
    #[test]
    fn every_input_plays_its_sound() {
        use fe_sounds::{Action, Control};
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 1, false);
        menu.tick(16_002);
        menu.tick(17_000);
        let step = |menu: &mut Menu, input: Input, now: u32| {
            let before = menu.moment();
            let exit = menu.input(input, &data, now);
            menu.sound(&before, input, exit.is_some())
        };
        assert_eq!(
            step(&mut menu, Input::Accept, 17_001),
            Some((Action::Start, Control::Generic))
        );
        assert_eq!(menu.screen, Screen::Main);
        menu.main = 0;
        assert_eq!(step(&mut menu, Input::Left, 17_002), None, "the row's end");
        assert_eq!(
            step(&mut menu, Input::Right, 17_003),
            Some((Action::Right, Control::IconScroller))
        );
        assert_eq!(
            step(&mut menu, Input::Accept, 17_004),
            Some((Action::Select, Control::Generic))
        );
        assert_eq!(menu.screen, Screen::Modes);
        assert_eq!(
            step(&mut menu, Input::Back, 17_005),
            Some((Action::Back, Control::Generic))
        );
        assert_eq!(step(&mut menu, Input::Quit, 17_006), None);
        assert_eq!(
            step(&mut menu, Input::Left, 17_007),
            Some((Action::Left, Control::Generic)),
            "the prompt's buttons"
        );
        assert_eq!(
            step(&mut menu, Input::Back, 17_008),
            Some((Action::Back, Control::Generic))
        );
        assert_eq!(
            step(&mut menu, Input::Right, 17_009),
            Some((Action::Right, Control::IconScroller))
        );
        // A refusal's WRONG: a drag on a region the port lacks.
        menu.screen = Screen::Modes;
        menu.mode = 2;
        step(&mut menu, Input::Accept, 17_010);
        assert_eq!(menu.screen, Screen::Tracks);
        assert_eq!(
            step(&mut menu, Input::Accept, 17_011),
            Some((Action::Wrong, Control::Generic)),
            "a region the port lacks"
        );
        assert_eq!(
            fe_sounds::sample(Action::Wrong, Control::Generic).map(|(_, _, id)| id),
            Some(7)
        );
        // The track's steps silent (`0x4E3270`); the options' UP on every
        // press, the first row's too (`0x556020`).
        assert_eq!(
            step(&mut menu, Input::Right, 17_011),
            None,
            "the track's step"
        );
        menu.screen = Screen::Options;
        menu.option = 0;
        assert_eq!(
            step(&mut menu, Input::Up, 17_011),
            Some((Action::Up, Control::Scrollbar))
        );
        // The car screen with the pool's two cars: the press silent, the
        // platform's turn plays CarSel's (`0x4D82D0`, the showroom's).
        menu.screen = Screen::Cars;
        menu.cars = vec![0, 1];
        menu.car = 0;
        assert_eq!(step(&mut menu, Input::Right, 17_012), None);
        assert_eq!(menu.car, 1);
        assert_eq!(
            fe_sounds::sample(Action::Right, Control::CarSel).map(|(_, _, id)| id),
            Some(69 - 0x17)
        );
        menu.screen = Screen::Main;
        menu.main = 0;
        assert_eq!(
            step(&mut menu, Input::Accept, 17_013),
            Some((Action::Select, Control::Generic)),
            "Career"
        );
    }

    fn named_data(profiles: &[&str], active: Option<&str>) -> Data {
        Data {
            profiles: profiles.iter().map(|name| name.to_string()).collect(),
            active: active.map(str::to_string),
            ..data()
        }
    }

    fn yes(menu: &mut Menu, data: &Data) {
        menu.input(Input::Left, data, 0);
        assert_eq!(menu.profile_focus, 0);
        menu.input(Input::Accept, data, 0);
    }

    /// Career's Start New Career with a profile named, its save's question
    /// answered No (`0x21961`'s `0x1000`, `0x4FD5FA`: `0x461A18EE`): the new
    /// career kept unsaved under the name typed, held, and into the career
    /// at once, nothing to write; Create's No (`0x861`, `0x5347C0`) is back
    /// on the Profile Manager with nothing kept or held.
    #[test]
    fn career_s_new_career_answered_no_is_kept_unsaved() {
        let data = Data {
            started: true,
            ..named_data(&["Racer"], Some("Racer"))
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 1.0);
        menu.open_start_career();
        menu.start_row = 1;
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Warn));
        yes(&mut menu, &data);
        assert!(menu.take_requests().keyboard);
        menu.keyboard_closed(Keyboard::Accepted(utf16("Fresh")), &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(menu.profile_focus, 1, "No focused");
        assert_eq!(menu.input(Input::Back, &data, 3), None, "BACK");
        assert_eq!(menu.input(Input::Accept, &data, 4), Some(Exit::Career));
        assert!(menu.saving(), "taken at the exit");
        assert_eq!(menu.held_name.as_deref(), Some("Fresh"));
        let requests = menu.take_requests();
        assert_eq!(requests.new_career.as_deref(), Some("Fresh"));
        assert_eq!((requests.save, requests.hold), (None, None));
        assert!(!requests.fresh);
        assert_eq!(menu.screen, Screen::StartCareer);
        assert!(!menu.fresh);
        // Create's No: the profile as it was.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 1.0);
        menu.screen = Screen::ProfileManager;
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Warn));
        assert_eq!(menu.profile_origin, ProfileOrigin::Create);
        yes(&mut menu, &data);
        menu.keyboard_closed(Keyboard::Accepted(utf16("Fresh")), &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(menu.input(Input::Accept, &data, 3), None);
        assert_eq!(menu.screen, Screen::ProfileManager);
        assert!(!menu.saving());
        assert_eq!(menu.held_name, None);
        let requests = menu.take_requests();
        assert_eq!((requests.new_career, requests.save), (None, None));
        // Career's No with no new career (a name given to an unnamed
        // profile, state 2's way): in, the name held as before.
        let unnamed = Data {
            named: false,
            ..super::tests::data()
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 1.0);
        menu.open_start_career();
        menu.start_row = 0;
        menu.input(Input::Accept, &unnamed, 2);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Ask));
        yes(&mut menu, &unnamed);
        menu.keyboard_closed(Keyboard::Accepted(utf16("Fresh")), &unnamed);
        assert_eq!(menu.take_requests().hold.as_deref(), Some("Fresh"));
        assert_eq!(menu.input(Input::Accept, &unnamed, 3), Some(Exit::Career));
        assert_eq!(menu.take_requests().new_career, None);
    }

    /// "Unable to save %1." (the library's detail 7): its Continue is
    /// `0x4C63C0`'s case 4, as the overwrite question's No. Career's new
    /// career under Autosave: Autosave off and the confirm again with the
    /// new career kept, whose Yes saves it again and whose No keeps it
    /// unsaved and goes in; Career's unnamed profile on Prompt: the confirm
    /// again, its No in with the name held.
    #[test]
    fn a_failed_save_s_continue_asks_the_confirm_again() {
        let data = Data {
            started: true,
            ..named_data(&["Racer"], Some("Racer"))
        };
        let new_career = |data: &Data| {
            let mut menu = Menu::new(Remembered::default(), 1, true);
            menu.settings.set(pause_menu::Key::SaveMode, 0.0);
            menu.open_start_career();
            menu.start_row = 1;
            menu.input(Input::Accept, data, 2);
            yes(&mut menu, data);
            menu.keyboard_closed(Keyboard::Accepted(utf16("Fresh")), data);
            let requests = menu.take_requests();
            assert_eq!(requests.save.as_deref(), Some("Fresh"), "Autosave");
            assert!(requests.fresh && !menu.fresh);
            menu.card_failed(Card::Saved);
            assert_eq!(
                menu.screen,
                Screen::Profile(ProfileStep::Done(Card::SaveFailed))
            );
            assert_eq!(menu.input(Input::Back, data, 3), None);
            assert_eq!(
                menu.screen,
                Screen::Profile(ProfileStep::Done(Card::SaveFailed)),
                "BACK"
            );
            assert_eq!(menu.input(Input::Accept, data, 3), None);
            assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
            assert_eq!(menu.profile_focus, 1);
            assert_eq!(menu.settings.get(pause_menu::Key::SaveMode), 1.0);
            let requests = menu.take_requests();
            assert!(requests.settings && requests.save.is_none());
            menu
        };
        let mut menu = new_career(&data);
        yes(&mut menu, &data);
        let requests = menu.take_requests();
        assert_eq!(requests.save.as_deref(), Some("Fresh"));
        assert!(requests.fresh && requests.keeps);
        let mut menu = new_career(&data);
        assert_eq!(menu.input(Input::Accept, &data, 4), Some(Exit::Career));
        assert_eq!(menu.take_requests().new_career.as_deref(), Some("Fresh"));
        // Career's unnamed profile on Prompt: the name held stays.
        let unnamed = Data {
            named: false,
            ..super::tests::data()
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 1.0);
        menu.open_start_career();
        menu.start_row = 0;
        menu.input(Input::Accept, &unnamed, 2);
        yes(&mut menu, &unnamed);
        menu.keyboard_closed(Keyboard::Accepted(utf16("Named")), &unnamed);
        yes(&mut menu, &unnamed);
        let requests = menu.take_requests();
        assert_eq!(requests.save.as_deref(), Some("Named"));
        assert!(!requests.fresh);
        menu.card_failed(Card::Saved);
        assert_eq!(menu.input(Input::Accept, &unnamed, 5), None);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(menu.held_name.as_deref(), Some("Named"));
        assert_eq!(menu.input(Input::Accept, &unnamed, 6), Some(Exit::Career));
        assert_eq!(menu.take_requests().new_career, None);
    }

    /// The library's overwrite question answered No (`0x4C63C0`): from
    /// Career under Autosave, Autosave turned off (`0x4C6430`, the settings
    /// written) and the save's confirm asked (`0xDC12AF2E`, state 4 and 5),
    /// whose No keeps the new career unsaved and whose Yes asks to
    /// overwrite again, then saves keeping the profile's other files
    /// (`keeps`). In the Profile Manager Autosave stays. Create's new
    /// profile is on Prompt (`0x5346F0`: `0x515AA0`), so its name is
    /// confirmed under Autosave too.
    #[test]
    fn the_overwrite_s_no_turns_autosave_off_outside_the_manager() {
        let data = Data {
            started: true,
            ..named_data(&["Racer", "Fresh"], Some("Racer"))
        };
        let career = |menu: &mut Menu| {
            menu.open_start_career();
            menu.start_row = 1;
            menu.input(Input::Accept, &data, 2);
            yes(menu, &data);
            assert!(menu.take_requests().keyboard);
            menu.keyboard_closed(Keyboard::Accepted(utf16("Fresh")), &data);
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 0.0);
        career(&mut menu);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Overwrite));
        assert_eq!(menu.profile_focus, 1, "No focused");
        assert_eq!(menu.input(Input::Accept, &data, 3), None);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(menu.profile_focus, 1);
        assert_eq!(menu.settings.get(pause_menu::Key::SaveMode), 1.0);
        let requests = menu.take_requests();
        assert!(requests.settings);
        assert_eq!(requests.save, None);
        assert_eq!(menu.input(Input::Accept, &data, 4), Some(Exit::Career));
        assert_eq!(menu.take_requests().new_career.as_deref(), Some("Fresh"));
        // Yes at the confirm: the question again, then written over with
        // the profile's other files kept.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 0.0);
        career(&mut menu);
        menu.input(Input::Accept, &data, 3);
        menu.take_requests();
        yes(&mut menu, &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Overwrite));
        yes(&mut menu, &data);
        let requests = menu.take_requests();
        assert_eq!(requests.save.as_deref(), Some("Fresh"));
        assert!(requests.fresh && requests.keeps && requests.overwrite);
        assert!(!requests.settings, "turned off once");
        // The Profile Manager's Save (`0x4A51`): Autosave kept, the
        // confirm again (`0x4000` and `0x200`).
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 0.0);
        menu.screen = Screen::ProfileManager;
        menu.manager = 2;
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.profile_origin, ProfileOrigin::Save);
        yes(&mut menu, &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Overwrite));
        menu.input(Input::Accept, &data, 3);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(menu.settings.get(pause_menu::Key::SaveMode), 0.0);
        assert!(!menu.take_requests().settings);
        // Create under Autosave: the name confirmed, saved without keeping.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 0.0);
        menu.screen = Screen::ProfileManager;
        menu.manager = 0;
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.profile_origin, ProfileOrigin::Create);
        yes(&mut menu, &data);
        menu.keyboard_closed(Keyboard::Accepted(utf16("New")), &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        yes(&mut menu, &data);
        let requests = menu.take_requests();
        assert_eq!(requests.save.as_deref(), Some("New"));
        assert!(requests.fresh && !requests.keeps);
    }

    /// The Profile Manager's four flows (`0x4A3100`): Create with a profile
    /// named warns of the loss, then the name (not held until saved) and,
    /// on Prompt, the save's confirm, a new career; Load and Delete open
    /// the list on its first row; Load's pick asks the loss, Delete's the
    /// library's question, each with its report; a delete reopens the list,
    /// none left "No profiles were found."; Save confirms the profile's
    /// name, then the library asks to overwrite (`0x100` cleared by the
    /// manager); with no profile named Save is stepped over and refused;
    /// BACK leaves the questions of Load, Delete and Save, not Create's.
    #[test]
    fn the_profile_manager_runs_the_card_flows() {
        let data = named_data(&["amy", "Zed"], Some("amy"));
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.settings.set(pause_menu::Key::SaveMode, 1.0);
        menu.card.auto_yes = true;
        // Career, Quick Race, LAN, Customize, Profile Manager, Options.
        menu.main = 4;
        menu.input(Input::Accept, &data, 1);
        assert_eq!(menu.screen, Screen::ProfileManager);
        assert_eq!(menu.remembered.main, 6, "the original's place");
        assert!(!menu.card.auto_yes, "0x4C58B0");
        // Create.
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Warn));
        menu.input(Input::Back, &data, 3);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Warn), "BACK");
        menu.input(Input::Accept, &data, 3);
        assert_eq!(menu.screen, Screen::ProfileManager, "No");
        menu.input(Input::Accept, &data, 4);
        yes(&mut menu, &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Entry));
        assert!(menu.take_requests().keyboard);
        menu.keyboard_closed(Keyboard::Accepted(utf16("NEW")), &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(
            menu.held_name, None,
            "a new profile's name waits for its save"
        );
        assert_eq!(menu.take_requests().hold, None);
        yes(&mut menu, &data);
        let requests = menu.take_requests();
        assert_eq!(
            (requests.save.as_deref(), requests.fresh),
            (Some("NEW"), true)
        );
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Done(Card::Saved)));
        menu.input(Input::Accept, &data, 4);
        assert_eq!(menu.screen, Screen::ProfileManager);
        // A name another profile has: the library's overwrite question.
        menu.input(Input::Accept, &data, 4);
        yes(&mut menu, &data);
        menu.keyboard_closed(Keyboard::Accepted(utf16("ZED")), &data);
        yes(&mut menu, &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Overwrite));
        assert_eq!(menu.take_requests().save, None);
        yes(&mut menu, &data);
        let requests = menu.take_requests();
        assert_eq!(requests.save.as_deref(), Some("ZED"));
        assert!(requests.overwrite);
        menu.input(Input::Accept, &data, 4);
        // Load: the list on its first row, the next one asked and loaded.
        menu.input(Input::Right, &data, 5);
        menu.input(Input::Accept, &data, 6);
        assert_eq!(menu.screen, Screen::ProfileList(ListPurpose::Load));
        assert_eq!(menu.profile_row, 0);
        menu.input(Input::Down, &data, 7);
        menu.input(Input::Accept, &data, 8);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::LoadLose));
        assert_eq!(menu.typed.as_deref(), Some("Zed"));
        menu.input(Input::Back, &data, 8);
        assert_eq!(menu.screen, Screen::ProfileManager, "BACK as No");
        menu.input(Input::Accept, &data, 8);
        menu.input(Input::Down, &data, 8);
        menu.input(Input::Accept, &data, 8);
        yes(&mut menu, &data);
        assert_eq!(menu.take_requests().load.as_deref(), Some("Zed"));
        // A load that fails reports it.
        menu.card_failed(Card::Loaded);
        assert_eq!(
            menu.screen,
            Screen::Profile(ProfileStep::Done(Card::LoadFailed))
        );
        menu.input(Input::Accept, &data, 8);
        assert_eq!(menu.screen, Screen::ProfileManager);
        // Save: the name confirmed, No leaves it.
        menu.input(Input::Right, &data, 9);
        menu.input(Input::Accept, &data, 10);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm));
        assert_eq!(menu.typed.as_deref(), Some("amy"));
        menu.input(Input::Accept, &data, 11);
        assert_eq!(menu.take_requests().save, None);
        assert_eq!(menu.screen, Screen::ProfileManager);
        // Yes: its file is there, so the overwrite's question.
        menu.input(Input::Accept, &data, 11);
        yes(&mut menu, &data);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Overwrite));
        menu.input(Input::Back, &data, 11);
        assert_eq!(
            menu.screen,
            Screen::Profile(ProfileStep::Overwrite),
            "the library's"
        );
        // No: the confirm again (`0x4C63C0`, `0xDC12AF2E`, state 4 and 5
        // with `0x4000` and `0x200`), No focused; its No leaves.
        menu.input(Input::Accept, &data, 11);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Confirm), "No");
        assert_eq!(menu.profile_focus, 1);
        assert_eq!(menu.take_requests(), ProfileRequests::default());
        menu.input(Input::Accept, &data, 11);
        assert_eq!(menu.screen, Screen::ProfileManager);
        // Delete: the library asks, No out, Yes deleted and the list again.
        menu.input(Input::Right, &data, 12);
        menu.input(Input::Accept, &data, 13);
        menu.input(Input::Accept, &data, 14);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::DeleteAsk));
        menu.input(Input::Back, &data, 15);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::DeleteAsk));
        menu.input(Input::Accept, &data, 15);
        assert_eq!(menu.screen, Screen::ProfileManager);
        menu.input(Input::Accept, &data, 16);
        menu.input(Input::Accept, &data, 16);
        yes(&mut menu, &data);
        assert_eq!(menu.take_requests().delete.as_deref(), Some("amy"));
        let left = named_data(&["Zed"], None);
        menu.input(Input::Accept, &left, 16);
        assert_eq!(menu.screen, Screen::ProfileList(ListPurpose::Delete));
        menu.input(Input::Accept, &left, 16);
        yes(&mut menu, &left);
        let empty = named_data(&[], None);
        menu.input(Input::Accept, &empty, 16);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::NoneFound));
        menu.input(Input::Back, &empty, 17);
        assert_eq!(menu.screen, Screen::ProfileManager);
        // BACK under Autosave sets `0x100` again (`0x4D9800`).
        menu.settings.set(pause_menu::Key::SaveMode, 0.0);
        menu.input(Input::Back, &data, 17);
        assert_eq!(menu.screen, Screen::Main);
        assert!(menu.card.auto_yes);

        // No profile at all.
        let none = Data {
            named: false,
            ..named_data(&[], None)
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.screen = Screen::ProfileManager;
        menu.manager = 1;
        menu.input(Input::Accept, &none, 20);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::NoneFound));
        menu.input(Input::Accept, &none, 20);
        assert_eq!(menu.screen, Screen::ProfileManager);
        menu.manager = 0;
        menu.input(Input::Accept, &none, 21);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Ask));
        menu.input(Input::Accept, &none, 22);
        assert_eq!(menu.screen, Screen::ProfileManager, "No");
        // A cancelled name where the question was asked asks again.
        menu.input(Input::Accept, &none, 22);
        yes(&mut menu, &none);
        menu.keyboard_closed(Keyboard::Cancelled, &none);
        assert_eq!(menu.screen, Screen::Profile(ProfileStep::Ask));
        menu.input(Input::Accept, &none, 22);
        // Save with none named: stepped over and refused.
        menu.manager = 1;
        menu.input(Input::Right, &none, 23);
        assert_eq!(menu.manager, 3, "Save stepped over");
        menu.input(Input::Left, &none, 23);
        assert_eq!(menu.manager, 1);
        menu.manager = 2;
        menu.take_requests();
        menu.input(Input::Accept, &none, 23);
        assert_eq!(menu.screen, Screen::ProfileManager);
        assert_eq!(menu.take_requests(), ProfileRequests::default());
    }

    /// The memory card's flows against the files and the executable: the
    /// words in `English.bin` and in every `memcard/LOCALE_*.loc`; each
    /// origin's call (`career_carry::SAVE_POINTS`); BACK's gate
    /// (`0x4FB9D8`); the list's pick (`0x4BEA30`), titles (`0x7F6CBC`) and
    /// names (`0x4E9108`); the Save row (`0x4A9360`); state 5's skip under
    /// Autosave (`0x4E8D30`); the library's posts, their buttons and the
    /// bits that skip them (`0x6FCC4B`), and who sets those bits.
    #[test]
    fn the_card_flows_are_the_executables() {
        if let Ok(file) = std::fs::read("../nfsu2/LANGUAGES/English.bin") {
            let english = crate::language::Strings::parse(&file);
            for (hash, words) in [
                text::LOAD_LOSE,
                text::NONE_FOUND,
                text::LIST_LOAD,
                text::LIST_DELETE,
                (OK_LABEL, "OK"),
                (YES_LABEL, "Yes"),
                (NO_LABEL, "No"),
            ] {
                assert_eq!(english.get(hash), Some(words), "{hash:08X}");
            }
        }
        if let Ok(folder) = std::fs::read_dir("../nfsu2/memcard") {
            let mut locales = 0;
            for entry in folder.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if !name.starts_with("LOCALE_") {
                    continue;
                }
                let loc = std::fs::read(entry.path()).unwrap();
                let words = memcard::words(&loc);
                assert_eq!(words.len(), memcard::IDS.len(), "{name}");
                if name == "LOCALE_ENGLISH.loc" {
                    for (id, english) in memcard::IDS {
                        assert_eq!(words[&id], english, "{id}");
                    }
                }
                locales += 1;
            }
            assert_eq!(locales, 17);
        }
        // Each origin's call of `0x4A3100` and its flags.
        use crate::career_carry::SAVE_POINTS;
        for (origin, call) in [
            (ProfileOrigin::Boot, 0x4C5235),
            (ProfileOrigin::Career, 0x4AF0AD),
            (ProfileOrigin::Create, 0x4C589D),
            (ProfileOrigin::Save, 0x4C580D),
            (ProfileOrigin::Load, 0x4C5843),
            (ProfileOrigin::Load, 0x4AF103),
            (ProfileOrigin::Delete, 0x4C586D),
        ] {
            let point = SAVE_POINTS.iter().find(|point| point.call == call).unwrap();
            assert_eq!(point.flags, origin.flags(), "{origin:?}");
        }
        // BACK leaves outside the modes 0x40 to 0x60 or with 0x4000.
        let leaves: Vec<bool> = [
            ProfileOrigin::Boot,
            ProfileOrigin::Career,
            ProfileOrigin::Create,
            ProfileOrigin::Save,
            ProfileOrigin::Load,
            ProfileOrigin::Delete,
        ]
        .iter()
        .map(|origin| origin.back_leaves())
        .collect();
        assert_eq!(leaves, [true, false, false, true, true, true]);
        assert!(!ProfileOrigin::Create.asks_under_autosave());
        assert!(ProfileOrigin::Save.asks_under_autosave());
    }

    /// The memory card library's file by the language (`0x4A95F0`): its
    /// stem and English's file, the ids 9 and 11 to 13 on English's, every
    /// other by its name (`0x4FF640`), each of the port's languages a file
    /// the install has; `0x512360` hands it `0x7F70D0`. The library's save
    /// done (`0x4C6270`) sets `0x100` again outside the Profile Manager.
    #[test]
    fn the_card_s_words_are_the_language_s() {
        use crate::language::Language;
        assert_eq!(
            memcard::locale_file(Language::German),
            "memcard/LOCALE_GERMAN.loc"
        );
        assert_eq!(
            memcard::locale_file(Language::Chinese),
            "memcard/LOCALE_ENGLISH.loc"
        );
        if std::fs::metadata("../nfsu2/memcard").is_ok() {
            for language in Language::ALL {
                let path = format!("../nfsu2/{}", memcard::locale_file(language));
                assert!(std::fs::metadata(&path).is_ok(), "{path}");
            }
        }
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.card.mode = true;
        menu.profile_origin = ProfileOrigin::Save;
        menu.card_saved();
        assert!(!menu.card.auto_yes, "inside the Profile Manager");
        menu.profile_origin = ProfileOrigin::Career;
        menu.card_saved();
        assert!(menu.card.auto_yes);
    }

    /// Two profiles at boot: the splash opens the list on its first row
    /// (`0x4F33A0` case `0x20` -> `MC_List`), and a pick loads it at once
    /// (no profile is held at boot), "Load complete." then the main menu;
    /// one profile loads at once.
    #[test]
    fn two_profiles_at_boot_open_the_list() {
        let data = named_data(&["amy", "Zed"], Some("Zed"));
        let mut menu = Menu::new(Remembered::default(), 1, false);
        past_splash(&mut menu, &data);
        assert_eq!(menu.screen, Screen::ProfileList(ListPurpose::Boot));
        assert_eq!(menu.profile_row, 0);
        menu.input(Input::Down, &data, 17_002);
        menu.input(Input::Accept, &data, 17_003);
        assert_eq!(menu.take_requests().load.as_deref(), Some("Zed"));
        assert_eq!(
            menu.screen,
            Screen::Profile(ProfileStep::Done(Card::Loaded))
        );
        menu.input(Input::Accept, &data, 17_004);
        assert_eq!(menu.screen, Screen::Main);
        // BACK from the boot's list: the main menu.
        let mut menu = Menu::new(Remembered::default(), 1, false);
        past_splash(&mut menu, &data);
        menu.input(Input::Back, &data, 17_002);
        assert_eq!(menu.screen, Screen::Main);
        // One profile is loaded at once.
        let one = named_data(&["amy"], Some("amy"));
        let mut menu = Menu::new(Remembered::default(), 1, false);
        past_splash(&mut menu, &one);
        assert_eq!(menu.take_requests().load.as_deref(), Some("amy"));
        assert_eq!(
            menu.screen,
            Screen::Profile(ProfileStep::Done(Card::Loaded))
        );
        // Names the list does not take (`0x4E90F1`) are not counted.
        let long = named_data(&["amy", "Bo Bo", "Eight (PC)", "LongName (PC)"], None);
        assert_eq!(Menu::listed(&long), ["amy", "Eight (PC)"]);
    }

    /// The first start's language question: on the Language row's
    /// language, each move that row's language in the settings (which
    /// `main.rs` loads), no Quit prompt and no way back, Accept on to the
    /// screen it stood before with the settings file asked for.
    #[test]
    fn the_language_question_comes_first() {
        use crate::language::Language;
        use fe_sounds::{Action, Control};
        let data = named_data(&[], None);
        let mut menu = Menu::new(Remembered::default(), 1, false);
        menu.settings.set(pause_menu::Key::Language, 2.0);
        menu.ask_language();
        assert_eq!(menu.screen, Screen::Language);
        assert_eq!(menu.language_row, 2);
        assert_eq!(menu.slide_target(), 2);
        assert_eq!(menu.touch_selection(), Some(2));
        menu.input(Input::Quit, &data, 2);
        assert!(menu.quit.is_none());
        menu.input(Input::Back, &data, 3);
        assert_eq!(menu.screen, Screen::Language);
        let before = menu.moment();
        menu.input(Input::Right, &data, 4);
        assert_eq!(menu.settings.language(), Language::Italian);
        assert_eq!(
            menu.sound(&before, Input::Right, false),
            Some((Action::Right, Control::IconScroller))
        );
        for now in 5..25 {
            menu.input(Input::Right, &data, now);
        }
        assert_eq!(menu.settings.language(), Language::Korean);
        assert!(!menu.take_requests().settings);
        menu.input(Input::Accept, &data, 30);
        assert_eq!(menu.screen, Screen::Splash);
        assert!(menu.take_requests().settings);
        assert_eq!(menu.settings.language(), Language::Korean);
        // Back from a race, on the main menu.
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.ask_language();
        menu.input(Input::Left, &data, 2);
        menu.input(Input::Accept, &data, 3);
        assert_eq!(menu.screen, Screen::Main);
        assert_eq!(menu.settings.language(), Language::English);
    }

    /// The question drawn in each offered language's own text and fonts,
    /// as `main.rs` loads them: every flag in the packs, the highlighted
    /// one's in the row, its `LANG_*` name under it a glyph a letter
    /// (Korean's Hangul in its own font), the title's art shown.
    #[test]
    fn the_language_question_draws_each_language_in_its_own_fonts() {
        use crate::language::{Strings, OFFERED};
        let (Some(package), Ok(globala)) = (
            feng::rest_check::package(front_end::BUNDLE, LANGUAGE_SELECT),
            std::fs::read("../nfsu2/GLOBAL/GLOBALA.BUN"),
        ) else {
            return;
        };
        let title = package
            .objects
            .iter()
            .position(|object| object.hash == feng::feng_hash("ICON_TITLE"))
            .unwrap();
        for (row, language) in OFFERED.iter().enumerate() {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/{}", language.file())) else {
                return;
            };
            let strings = Strings::parse_wide(&bytes);
            let fonts = feng::fonts_with_language(&globala, &bytes);
            let label = |name: &str| strings.label(name).map(str::to_string);
            let slide = feng::row_offset(&package, row as f32);
            let changes = language_changes(&package, row, slide, &label, 0.0);
            let text = strings.label(language.label()).unwrap();
            assert_eq!(
                changes
                    .by_hash
                    .get(&feng::feng_hash("ICON_TITLE"))
                    .and_then(|change| change.text.as_deref()),
                Some(text)
            );
            let quads = feng::quads(&package, &changes, &fonts, &strings);
            let glyphs = quads
                .iter()
                .filter(|quad| quad.object == title && quad.glyph)
                .count();
            assert_eq!(glyphs, text.chars().count(), "{language:?} {text}");
            let flag = feng::feng_hash(language.label());
            assert_eq!(
                changes
                    .by_hash
                    .get(&feng::feng_hash(&format!("option_{}", row + 1)))
                    .and_then(|change| change.texture),
                Some(flag),
                "{language:?}"
            );
            let art = feng::feng_hash(language.select_art());
            assert!(
                quads.iter().any(|quad| quad.texture == Some(art)),
                "{language:?}"
            );
        }
    }

    /// The main menu's Gameplay asks before BACK leaves it with Save moved
    /// (`0x49C690`, `pause_menu::SaveAsk`): the question opens on No, No and
    /// BACK stay on the page, Yes leaves it with Save as it is.
    #[test]
    fn gameplays_save_question_holds_the_page() {
        use pause_menu::{Entry, Key, Page, SaveAsk};
        let data = named_data(&[], None);
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = 5;
        menu.input(Input::Accept, &data, 1);
        menu.options_row = 2;
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.settings_menu.page(), Page::Gameplay);
        let row = menu
            .settings_menu
            .entries(Page::Gameplay)
            .iter()
            .position(|entry| *entry == Entry::Setting(Key::SaveMode))
            .unwrap();
        menu.settings_menu.select(Page::Gameplay, row);
        menu.settings.set(Key::SaveMode, 1.0);
        menu.input(Input::Up, &data, 3);
        menu.input(Input::Down, &data, 3);
        assert_eq!(menu.settings_menu.selected(), row);
        menu.input(Input::Right, &data, 4);
        assert_eq!(menu.settings.get(Key::SaveMode), 2.0, "Off");
        menu.input(Input::Back, &data, 5);
        assert_eq!(menu.save_question, Some((SaveAsk::NoSavePoint, 1)));
        assert!(menu
            .save_question_changes(&crate::language::Strings::default(), 0.0)
            .is_some());
        menu.input(Input::Accept, &data, 6);
        assert_eq!(menu.save_question, None);
        assert_eq!(menu.screen, Screen::OptionsPage, "No stays");
        menu.input(Input::Back, &data, 7);
        menu.input(Input::Back, &data, 7);
        assert_eq!(menu.save_question, None);
        assert_eq!(menu.screen, Screen::OptionsPage, "BACK is No");
        menu.input(Input::Back, &data, 8);
        menu.input(Input::Left, &data, 8);
        assert_eq!(menu.save_question, Some((SaveAsk::NoSavePoint, 0)));
        menu.input(Input::Accept, &data, 9);
        assert_eq!(menu.screen, Screen::OptionsMain, "Yes leaves");
        assert_eq!(menu.settings.get(Key::SaveMode), 2.0);
    }

    /// The main menu's Options (`0x4B6230`): its rows open the pause menu's
    /// pages; a change asks for the settings file, with its slider's sound;
    /// BACK out of a page returns to the row; EA GAMES TRAX opens the
    /// jukebox; Controls' button pages ask for a capture on X and a clear
    /// on SQUARE.
    #[test]
    fn the_options_open_the_settings_pages() {
        use fe_sounds::{Action, Control};
        let data = named_data(&[], None);
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.main = 5;
        menu.input(Input::Accept, &data, 1);
        assert_eq!(menu.screen, Screen::OptionsMain);
        menu.input(Input::Accept, &data, 2);
        assert_eq!(menu.screen, Screen::OptionsPage);
        assert_eq!(menu.settings_menu.page(), pause_menu::Page::Audio);
        let before = menu.moment();
        menu.input(Input::Left, &data, 3);
        assert_eq!(
            menu.sound(&before, Input::Left, false),
            Some((Action::Left, Control::Slider))
        );
        assert!(menu.take_requests().settings);
        assert_eq!(menu.settings.get(pause_menu::Key::MasterVolume), 95.0);
        menu.input(Input::Back, &data, 4);
        assert_eq!(menu.screen, Screen::OptionsMain);
        // EA GAMES TRAX opens the jukebox: a flag's change asks for the
        // settings file and the music's rebinding, X an audition, the
        // row's line kept in the settings; BACK returns to the row.
        menu.options_row = 5;
        menu.input(Input::Accept, &data, 5);
        assert_eq!(menu.screen, Screen::Trax);
        menu.input(Input::Right, &data, 5);
        let requests = menu.take_requests();
        assert!(requests.settings && requests.trax);
        assert!(menu.settings.trax().is_some());
        menu.input(Input::Accept, &data, 5);
        let song = menu
            .trax
            .as_ref()
            .map(|page| usize::from(page.options.rows[0].song));
        assert_eq!(menu.take_requests().preview, song);
        menu.input(Input::Back, &data, 5);
        assert_eq!(menu.screen, Screen::OptionsMain);
        assert!(menu.trax.is_none());
        menu.options_row = 4;
        menu.input(Input::Accept, &data, 6);
        assert_eq!(menu.settings_menu.page(), pause_menu::Page::Controls);
        menu.input(Input::Accept, &data, 7);
        assert_eq!(menu.settings_menu.page(), pause_menu::Page::Bindings);
        menu.input(Input::Accept, &data, 8);
        assert_eq!(
            menu.take_requests().capture,
            Some((pause_menu::Page::Bindings, 0))
        );
        menu.input(Input::Reset, &data, 9);
        assert_eq!(
            menu.take_requests().clear,
            Some((pause_menu::Page::Bindings, 0))
        );
        menu.input(Input::Back, &data, 10);
        assert_eq!(menu.settings_menu.page(), pause_menu::Page::Controls);
        menu.input(Input::Back, &data, 11);
        assert_eq!(menu.screen, Screen::OptionsMain);
        menu.input(Input::Back, &data, 12);
        assert_eq!(menu.screen, Screen::Main);
    }

    /// `MC_List.fng` filled: its rows top to bottom from the profiles, the
    /// rest hidden, the title set, against the package when the data is
    /// there.
    #[test]
    fn the_profile_list_fills_mc_list() {
        use crate::feng::rest_check::package;
        let Some(list) = package("FRONTEND/FrontB.lzc", MC_LIST) else {
            return;
        };
        let names: Vec<String> = ["amy", "Bo", "Zed"].iter().map(|n| n.to_string()).collect();
        let changes = mc_list_changes(&list, &names, 1, "Load", "Load", 0.0);
        let mut shown: Vec<(f32, String)> = (1..=12)
            .filter_map(|n| {
                let name = format!("OPTION_NAME_{n}");
                let change = changes.by_hash.get(&feng::feng_hash(&name))?;
                (change.hidden == Some(false)).then(|| {
                    let ([_, y], _) = feng::master(&list, &name, ([0.0; 2], [0.0; 2]));
                    (y, change.text.clone().unwrap_or_default())
                })
            })
            .collect();
        shown.sort_by(|a, b| a.0.total_cmp(&b.0));
        let texts: Vec<&str> = shown.iter().map(|(_, text)| text.as_str()).collect();
        assert_eq!(texts, ["amy", "Bo", "Zed"]);
        assert_eq!(
            changes.by_hash[&MC_LIST_TITLE].text.as_deref(),
            Some("Load")
        );
        assert_eq!(
            changes.by_hash[&MC_LIST_HEADER].text.as_deref(),
            Some("Load")
        );
        // Each row's data empty (`0x4D6CF0`).
        let data = changes.by_hash[&feng::feng_hash("OPTION_DATA_2")].clone();
        assert_eq!(data.text.as_deref(), Some(""));
        // The open's `FADEIN` on the frame's group, held at its end.
        let frame = changes.by_hash[&0x8D7E_0C53].script;
        assert_eq!(frame, Some((FADE_IN, 180.0)));
    }

    #[test]
    fn the_quit_prompt_starts_on_cancel() {
        let data = data();
        let mut menu = Menu::new(Remembered::default(), 0, true);
        assert_eq!(menu.screen, Screen::Main);
        assert_eq!(menu.input(Input::Quit, &data, 0), None);
        assert_eq!(menu.quit, Some(1));
        // Accept on Cancel closes it; BACK too.
        assert_eq!(menu.input(Input::Accept, &data, 0), None);
        assert_eq!(menu.quit, None);
        menu.input(Input::Quit, &data, 0);
        menu.input(Input::Back, &data, 0);
        assert_eq!(menu.quit, None);
        // Over to Quit Game and accepted: the runtime ends.
        menu.input(Input::Quit, &data, 0);
        menu.input(Input::Left, &data, 0);
        assert_eq!(menu.input(Input::Accept, &data, 0), Some(Exit::Quit));
    }

    #[test]
    fn the_remembered_state_reads_back() {
        let mut remembered = Remembered {
            category: 4,
            car: "career:2".to_string(),
            main: 1,
            mode: 3,
            ..Remembered::default()
        };
        quick_race::select_kind(&mut remembered.settings, quick_race::SESSION, kind::DRIFT);
        assert_eq!(Remembered::parse(&remembered.format()), remembered);
    }

    /// Before and after the screens drew the rest (`feng::rest_check`):
    /// each screen of a Quick Race's walk, its track locked and open, and
    /// the transmission's and Quit's dialogs draw differently only where
    /// the rest moves or hides as the PC's and the code does not show.
    #[test]
    fn the_screens_draw_the_rest() {
        use crate::feng::rest_check::{fonts_and_strings, package, unexplained};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let data = data();
        let label = |key: &str| strings.label(key).map(str::to_string);
        let car_name = |car: &PoolCar| format!("{car:?}").chars().take(12).collect::<String>();
        let mut failures = Vec::new();
        let mut menu = Menu::new(Remembered::default(), 1, false);
        let dialog = package("FRONTEND/FrontB.lzc", DIALOG_PACKAGE).expect(DIALOG_PACKAGE);
        let mut check = |menu: &Menu| {
            let name = menu.package();
            let package = package("FRONTEND/FrontB.lzc", name).expect(name);
            let changes = menu.changes(
                &package, &fonts, &data, 2_000.0, 0.0, &strings, &label, &car_name,
            );
            failures.extend(unexplained(&package, &changes, &fonts, &strings, &[]));
            if menu.screen == Screen::Transmission {
                let changes = menu.transmission_changes(&strings, 600.0);
                failures.extend(unexplained(&dialog, &changes, &fonts, &strings, &[]));
            }
            if let Some(changes) = menu.quit_changes(&strings, 600.0) {
                failures.extend(unexplained(&dialog, &changes, &fonts, &strings, &[]));
            }
        };
        menu.tick(17_000);
        check(&menu);
        for (input, at) in [
            (Input::Accept, 17_001),
            (Input::Accept, 17_002),
            (Input::Accept, 17_003),
            (Input::Right, 17_004),
            (Input::Left, 17_006),
            (Input::Accept, 17_007),
            (Input::Accept, 17_008),
            (Input::Accept, 17_009),
        ] {
            menu.input(input, &data, at);
            check(&menu);
        }
        assert_eq!(menu.screen, Screen::Transmission);
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// The Quick Race car select draws no "Race Mode:" box: its
    /// `OL_CARMODE_GROUP` (`0x2043ABA0`, the label and `RACEMODE_DATA`
    /// `0xA9205BD8`) rests hidden by its `Init` chain, and no code of the
    /// original names either, so nothing under it reaches the quads.
    #[test]
    fn the_car_select_has_no_race_mode() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let data = data();
        let label = |key: &str| strings.label(key).map(str::to_string);
        let car_name = |car: &PoolCar| format!("{car:?}").chars().take(12).collect::<String>();
        let mut menu = Menu::new(Remembered::default(), 1, false);
        menu.tick(17_000);
        for (input, at) in [
            (Input::Accept, 17_001),
            (Input::Accept, 17_002),
            (Input::Accept, 17_003),
            (Input::Accept, 17_007),
            (Input::Accept, 17_008),
        ] {
            menu.input(input, &data, at);
        }
        assert_eq!(menu.screen, Screen::Cars);
        let name = menu.package();
        let package = package("FRONTEND/FrontB.lzc", name).expect(name);
        let group = package
            .objects
            .iter()
            .position(|object| object.hash == 0x2043_ABA0)
            .expect("OL_CARMODE_GROUP");
        let mut under = vec![group];
        let mut at = 0;
        while at < under.len() {
            under.extend(package.objects[under[at]].children.iter().copied());
            at += 1;
        }
        assert!(under
            .iter()
            .any(|&index| package.objects[index].hash == 0xA920_5BD8));
        let changes = menu.changes(
            &package, &fonts, &data, 2_000.0, 0.0, &strings, &label, &car_name,
        );
        assert!(
            !changes.by_hash.contains_key(&0xA920_5BD8),
            "RACEMODE_DATA filled"
        );
        let drawn = crate::feng::quads(&package, &changes, &fonts, &strings);
        assert!(!drawn.is_empty());
        let raced: Vec<_> = drawn
            .iter()
            .filter(|quad| under.contains(&quad.object))
            .collect();
        assert!(raced.is_empty(), "{} quads under the group", raced.len());
    }

    /// The boot loop's screens under a finger: each drawn as `main.rs`
    /// draws it, a question's rows in place of the screen's, and a tap's
    /// steps taken as its inputs.
    struct Finger {
        fonts: std::collections::HashMap<u32, crate::feng::Font>,
        strings: crate::language::Strings,
        data: Data,
        now: u32,
    }

    impl Finger {
        fn new(data: Data) -> Option<Finger> {
            let (fonts, strings) = crate::feng::rest_check::fonts_and_strings()?;
            crate::feng::rest_check::package("FRONTEND/FrontB.lzc", DIALOG_PACKAGE)?;
            Some(Finger {
                fonts,
                strings,
                data,
                now: 20_000,
            })
        }

        fn rows(&self, menu: &Menu) -> Vec<crate::fe_touch::Rows> {
            use crate::feng::rest_check::package;
            let _ = crate::fe_touch::take_frame();
            let strings = &self.strings;
            let quads = |package: &Package, changes: &Changes| {
                let quads = crate::feng::quads(package, changes, &self.fonts, strings);
                crate::fe_touch::capture(package, &quads);
                quads
            };
            let name = menu.package();
            let screen = package("FRONTEND/FrontB.lzc", name).expect(name);
            let label = |key: &str| strings.label(key).map(str::to_string);
            let changes = menu.changes(
                &screen,
                &self.fonts,
                &self.data,
                600.0,
                0.0,
                strings,
                &label,
                &|_| String::new(),
            );
            let drawn = quads(&screen, &changes);
            let mut rows = menu.touch_rows(&screen, &drawn, crate::fe_touch::take_frame());
            if let Some((name, changes)) = menu.lan_overlay_changes(strings) {
                let overlay = package("FRONTEND/FrontB.lzc", name).expect(name);
                rows = menu.lan_overlay_rows(&overlay, &quads(&overlay, &changes));
            }
            let dialog = package("FRONTEND/FrontB.lzc", DIALOG_PACKAGE).expect(DIALOG_PACKAGE);
            for changes in [
                (menu.screen == Screen::Transmission)
                    .then(|| menu.transmission_changes(strings, 600.0)),
                menu.car_question_changes(strings, &data().memcard, 600.0),
                menu.save_question_changes(strings, 600.0),
                menu.lan_dialog_changes(strings, 600.0),
                menu.quit_changes(strings, 600.0),
            ]
            .into_iter()
            .flatten()
            {
                rows = menu.dialog_rows(&dialog, &quads(&dialog, &changes));
            }
            rows
        }

        /// A tap at `point`: whether it landed, its steps given to the menu.
        fn tap(&mut self, menu: &mut Menu, point: [f32; 2]) -> bool {
            use crate::fe_touch::Step;
            let Some((_, steps)) = crate::fe_touch::tap(&self.rows(menu), point) else {
                return false;
            };
            for step in steps {
                let input = match step {
                    Step::Up => Input::Up,
                    Step::Down => Input::Down,
                    Step::Left => Input::Left,
                    Step::Right => Input::Right,
                    Step::Accept => Input::Accept,
                    Step::Head(column) => Input::Head(column),
                    Step::Key(bits) if bits == crate::pad_bindings::CTRL_LTRIGGER => {
                        Input::Previous
                    }
                    Step::Key(bits) if bits == crate::pad_bindings::CTRL_RTRIGGER => Input::Next,
                    Step::Key(bits) => panic!("key {bits:#x}"),
                };
                self.now += 1;
                menu.input(input, &self.data, self.now);
            }
            true
        }

        /// The middle of `index`'s target as drawn, the last list's first.
        fn at(&self, menu: &Menu, want: crate::fe_touch::Tap) -> Option<[f32; 2]> {
            let rows = self.rows(menu);
            let (rect, _) = rows
                .iter()
                .flat_map(|rows| &rows.targets)
                .find(|(_, tap)| *tap == want)?;
            Some([(rect[0] + rect[2]) / 2.0, (rect[1] + rect[3]) / 2.0])
        }
    }

    fn row(index: usize, accept: bool) -> crate::fe_touch::Tap {
        crate::fe_touch::Tap::Row { index, accept }
    }

    /// A LAN dialog's OK closes it at a tap, its Yes and No answer
    /// whichever row the screen under it was on, a wait takes nothing, and
    /// neither lets the screen under it take the tap.
    #[test]
    fn a_lan_dialog_takes_the_tap() {
        use crate::lan_screens::{self as lan, text, Dialog, Then};
        let Some(mut finger) = Finger::new(data()) else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.screen = Screen::LanMain;
        // Where an icon of LAN Main stands, under every dialog.
        let icon = finger.at(&menu, row(1, true)).expect("Select Car");
        menu.lan_game.dialog = Some(Dialog::ok(text::SERVER_LOST, Then::Servers));
        let ok = finger.at(&menu, row(0, true)).expect("OK");
        let rows = finger.rows(&menu);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].targets.len(), 1, "one button");
        assert!(finger.tap(&mut menu, ok));
        assert_eq!(menu.lan_game.dialog, None);
        assert_eq!(menu.screen, Screen::LanServers);
        // Yes and No over LAN Main on its last row, No focused.
        for (answer, screen) in [(0, Screen::LanServers), (1, Screen::LanMain)] {
            menu.screen = Screen::LanMain;
            menu.lan_game.main_row = 2;
            menu.lan_game.dialog = Some(Dialog::question(text::CONFIRM_EXIT, Then::ExitLan));
            let button = finger.at(&menu, row(answer, true)).expect("a button");
            assert!(finger.tap(&mut menu, button));
            assert_eq!(menu.lan_game.dialog, None);
            assert_eq!(menu.screen, screen, "answer {answer}");
        }
        // Over the room, which names no selection of its own.
        menu.screen = Screen::LanRoom;
        menu.lan_game.room.players = vec![lan::RoomPlayer::default(); 2];
        menu.lan_game.room.max_players = 4;
        menu.lan_game.dialog = Some(Dialog::question(text::EXIT_ROOM, Then::LeaveRoom));
        let yes = finger.at(&menu, row(0, true)).expect("Yes");
        assert!(finger.tap(&mut menu, yes));
        assert_eq!(
            menu.take_requests().lan_game,
            Some(lan::Ask::LeaveRoom),
            "Yes leaves"
        );
        // A wait: nothing under a tap, the icons under it kept from it.
        menu.screen = Screen::LanMain;
        menu.lan_game.main_row = 0;
        menu.lan_game.dialog = Some(Dialog::wait(text::CREATING, None));
        for point in [icon, ok, yes] {
            assert!(!finger.tap(&mut menu, point));
        }
        assert_eq!(menu.lan_game.main_row, 0);
        assert!(menu.lan_game.dialog.is_some());
        // The room's own wait while the session starts.
        menu.lan_game.dialog = None;
        menu.screen = Screen::LanRoom;
        let ready = finger.at(&menu, row(0, true)).expect("the button");
        menu.lan_game.room.starting_ms = Some(100);
        assert!(!finger.tap(&mut menu, ready));
    }

    /// Customize's "too many cars" closes at its OK, and the Quit prompt
    /// still answers by the button tapped.
    #[test]
    fn the_single_ok_and_the_quit_prompt_take_the_tap() {
        let Some(mut finger) = Finger::new(data()) else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.open_quick_cars(&finger.data);
        menu.car_question = Some(CarQuestion::TooMany);
        let ok = finger.at(&menu, row(0, true)).expect("OK");
        assert!(finger.tap(&mut menu, ok));
        assert_eq!(menu.car_question, None);
        assert_eq!(menu.screen, Screen::Cars);
        menu.quit = Some(0);
        let cancel = finger.at(&menu, row(1, true)).expect("Cancel");
        assert!(finger.tap(&mut menu, cancel));
        assert_eq!(menu.quit, None);
    }

    /// The options lists: Quick Race's with its laps greyed by Lap KO
    /// (`0x5390E0`) makes the row tapped current and gives the greyed one
    /// no target; Create Game's the same with its password rows greyed,
    /// then lit, each opening the keyboard; a row's arrows step it.
    #[test]
    fn an_options_row_tapped_is_the_current_one() {
        use crate::fe_touch::Tap;
        use crate::lan_screens as lan;
        let Some(mut finger) = Finger::new(data()) else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.remembered.settings.kind = kind::CIRCUIT;
        menu.open_tracks(&finger.data);
        menu.open_options(&finger.data);
        assert_eq!(menu.screen, Screen::Options);
        let laps = menu
            .options
            .iter()
            .position(|r| r.row == OptionRow::Laps)
            .expect("the laps");
        let ko = menu
            .options
            .iter()
            .position(|r| r.row == OptionRow::LapKnockout)
            .expect("Lap KO");
        assert!(ko < laps && laps + 1 < menu.options.len());
        let all = menu.options.iter().filter(|r| r.enabled).count();
        let targets = |finger: &Finger, menu: &Menu| {
            finger.rows(menu)[0]
                .targets
                .iter()
                .filter(|(_, tap)| matches!(tap, Tap::Row { .. }))
                .count()
        };
        assert_eq!(targets(&finger, &menu), all);
        // Lap KO by its own arrow: its row current, then stepped.
        let at = finger.at(&menu, row(ko, false)).expect("Lap KO's row");
        assert!(finger.tap(&mut menu, at));
        assert_eq!(menu.option, ko);
        let right = finger.at(&menu, Tap::Right).expect("its arrow");
        assert!(finger.tap(&mut menu, right));
        assert!(!menu.options[laps].enabled, "the laps greyed");
        assert_eq!(targets(&finger, &menu), all - 1);
        // The last row, past the greyed one, and back above it.
        let last = menu.options.len() - 1;
        let at = finger.at(&menu, row(last - 1, false)).expect("the last");
        assert!(finger.tap(&mut menu, at));
        assert_eq!((menu.screen, menu.option), (Screen::Options, last));
        let at = finger.at(&menu, row(ko, false)).expect("Lap KO's row");
        assert!(finger.tap(&mut menu, at));
        assert_eq!(menu.option, ko);

        // Create Game's.
        menu.lan_game.flow = lan::Flow::Create;
        menu.open_options(&finger.data);
        assert_eq!(menu.screen, Screen::LanOptions);
        let rows = &menu.lan_game.option_rows;
        assert!(rows[1].row.typed() && !rows[1].enabled);
        let next = (3..rows.len()).find(|&k| rows[k].enabled).expect("a row");
        // Numbered among the rows the cursor stops on: the first past the
        // greyed passwords is the second.
        let at = finger.at(&menu, row(1, false)).expect("a value's row");
        assert!(finger.tap(&mut menu, at));
        assert_eq!(
            (menu.screen, menu.lan_game.option),
            (Screen::LanOptions, next)
        );
        assert!(!menu.take_requests().lan_keyboard);
        let first = finger.at(&menu, row(0, false)).expect("the first row");
        assert!(finger.tap(&mut menu, first));
        let right = finger.at(&menu, Tap::Right).expect("its arrow");
        assert!(finger.tap(&mut menu, right));
        assert!(menu.lan_game.options.passworded);
        for (index, typing) in [(1, lan::Typing::Password), (2, lan::Typing::Confirm)] {
            let at = finger
                .at(&menu, row(index, true))
                .expect("a password's row");
            assert!(finger.tap(&mut menu, at));
            assert_eq!(menu.lan_game.option, index);
            assert_eq!(menu.lan_game.typing.take(), Some(typing));
            assert!(menu.take_requests().lan_keyboard);
        }
    }

    /// The lobby's heads sort at a tap, a second one the other way; the
    /// filter's rows take one as Create Game's do; the slow join's warning
    /// answers on its larger dialog.
    #[test]
    fn the_lobbys_heads_and_filter_take_the_tap() {
        use crate::fe_touch::Tap;
        use crate::lan_screens::{self as lan, text, Column};
        let Some(mut finger) = Finger::new(data()) else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.screen = Screen::LanLobby;
        menu.lan_game.lobby.games = vec![lan::LobbyGame {
            name: "Garage".into(),
            kind: kind::CIRCUIT,
            players: 1,
            max_players: 4,
            ..Default::default()
        }];
        for (column, up) in [
            (Column::Name, true),
            (Column::Name, false),
            (Column::Course, true),
            (Column::Racers, true),
            (Column::Connection, true),
            (Column::Name, true),
        ] {
            let head = Tap::Head(column as u8);
            let at = finger.at(&menu, head).expect("a head");
            assert!(finger.tap(&mut menu, at));
            let order = &menu.lan_game.order;
            assert_eq!(
                (order.by, order.turned[column as usize]),
                (column, Some(up))
            );
        }
        assert_eq!(
            (menu.lan_game.lobby_row, menu.lan_game.lobby_button),
            (0, 0)
        );
        // No head reaches into a game's row.
        let rows: Vec<_> = finger
            .rows(&menu)
            .into_iter()
            .flat_map(|rows| rows.targets)
            .collect();
        let game = rows
            .iter()
            .find(|(_, tap)| *tap == row(1, true))
            .expect("the game's row");
        for (rect, tap) in &rows {
            if matches!(tap, Tap::Head(_)) {
                assert!(rect[3] <= game.0[1] + 0.5, "{rect:?} {:?}", game.0);
            }
        }
        let filter = finger.at(&menu, row(3, true)).expect("Filter");
        assert!(finger.tap(&mut menu, filter));
        assert_eq!(menu.screen, Screen::LanFilters);
        let right = finger.at(&menu, Tap::Right).expect("the mode's arrow");
        assert!(finger.tap(&mut menu, right));
        assert_eq!(menu.lan_game.options.kind, kind::SPRINT);
        let last = finger.at(&menu, row(3, false)).expect("the last row");
        assert!(finger.tap(&mut menu, last));
        assert_eq!((menu.screen, menu.lan_game.option), (Screen::LanFilters, 3));
        let left = finger.at(&menu, Tap::Left).expect("its arrow");
        assert!(finger.tap(&mut menu, left));
        assert!(!menu.lan_game.options.collisions);
        // A join with no round trip yet: Yes on the larger dialog.
        menu.screen = Screen::LanLobby;
        menu.lan_game.lobby_button = 1;
        menu.input(Input::Accept, &finger.data, 90_000);
        let dialog = menu.lan_game.dialog.clone().expect("the warning");
        assert_eq!(dialog.text, text::UNKNOWN_CONNECTION);
        let yes = finger.at(&menu, row(0, true)).expect("Yes");
        assert!(finger.tap(&mut menu, yes));
        assert!(matches!(
            menu.take_requests().lan_game,
            Some(lan::Ask::Join { game: 0, .. })
        ));
    }

    /// The profile list by its own drawer's rows: a name tapped is loaded.
    #[test]
    fn a_profile_tapped_is_picked() {
        let Some(mut finger) = Finger::new(named_data(&["amy", "Zed"], Some("Zed"))) else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, false);
        past_splash(&mut menu, &finger.data);
        assert_eq!(menu.screen, Screen::ProfileList(ListPurpose::Boot));
        let zed = finger.at(&menu, row(1, true)).expect("the second name");
        assert!(finger.tap(&mut menu, zed));
        assert_eq!(menu.take_requests().load.as_deref(), Some("Zed"));
    }

    /// The splash takes a tap anywhere as its Press Start, once it asks.
    #[test]
    fn the_splash_takes_a_tap_anywhere() {
        let Some(mut finger) = Finger::new(data()) else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, false);
        menu.tick(16_002);
        menu.tick(17_000);
        assert_eq!(menu.screen, Screen::Splash);
        // The panel's left edge, outside the canvas.
        assert!(finger.tap(&mut menu, [-110.0, 470.0]));
        assert_eq!(menu.screen, Screen::Main);
    }

    /// EA GAMES TRAX (`0x565D90`): a song tapped is current and auditioned,
    /// the current row's arrows turn its flag, another's only make it
    /// current, the order's arrows turn the order; a grabbed row is
    /// carried to the row tapped.
    #[test]
    fn trax_takes_the_tap() {
        use crate::fe_touch::Tap;
        let Some(mut finger) = Finger::new(data()) else {
            return;
        };
        let mut menu = Menu::new(Remembered::default(), 1, true);
        menu.screen = Screen::Trax;
        menu.trax = Some(crate::trax_screen::Page::new(
            crate::music_playlist::TraxOptions::default(),
        ));
        let page = |menu: &Menu| menu.trax.clone().expect("the page");
        let third = finger.at(&menu, row(2, true)).expect("the third song");
        let song = usize::from(page(&menu).options.rows[2].song);
        assert!(finger.tap(&mut menu, third));
        assert_eq!(page(&menu).cursor, 2);
        assert_eq!(menu.take_requests().preview, Some(song));
        let flag = page(&menu).options.rows[2].flag;
        let right = finger.at(&menu, Tap::Right).expect("its right arrow");
        assert!(finger.tap(&mut menu, right));
        assert_eq!(page(&menu).options.rows[2].flag, (flag + 1) % 4);
        let left = finger.at(&menu, Tap::Left).expect("its left arrow");
        assert!(finger.tap(&mut menu, left));
        assert_eq!(page(&menu).options.rows[2].flag, flag);
        assert_eq!(menu.take_requests().preview, None);
        // The first song's arrow, an arrow's height above: its row alone.
        if let Some(other) = finger.at(&menu, row(0, false)) {
            assert!(finger.tap(&mut menu, other));
            assert_eq!(page(&menu).cursor, 0);
            assert_eq!(menu.take_requests().preview, None);
        }
        let random = page(&menu).options.random;
        let next = Tap::Key(crate::pad_bindings::MenuAction::Next.button());
        let order = finger.at(&menu, next).expect("the order's arrow");
        assert!(finger.tap(&mut menu, order));
        assert_eq!(page(&menu).options.random, !random);
        // Grabbed, the row goes where it is tapped, no song played.
        menu.input(Input::Up, &finger.data, 30_000);
        menu.input(Input::Up, &finger.data, 30_001);
        let first = page(&menu).options.rows[0].song;
        menu.input(Input::Reset, &finger.data, 30_002);
        menu.take_requests();
        let second = finger.at(&menu, row(1, false)).expect("the second song");
        assert!(finger.tap(&mut menu, second));
        assert_eq!(page(&menu).options.rows[1].song, first);
        assert!(page(&menu).grabbing);
        assert_eq!(menu.take_requests().preview, None);
    }
}
