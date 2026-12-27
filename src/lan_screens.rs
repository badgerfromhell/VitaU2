//! The LAN front end (item 203): the original's online pages as a LAN
//! session (`0x850078` = `0x200`) shows them, past the server list
//! (`UI_PC_LAN_ServerSelect.fng`, `front_end_menu`'s): LAN Main
//! (`UI_OLMAIN.fng`), the lobby (`PC_OL_Lobby.fng`), a locked game's
//! password (`UI_OLPassword.fng`), Create Game's options (the Quick Race
//! screens with the online rows, `0x4B41C0`), the game room
//! (`PC_OL_GameRoom.fng`) and its player menus (`UI_OLGameRoom_host.fng`,
//! `_client.fng`), the pre-race status page (`UI_OLPreRaceStart.fng`) and
//! the results page's online parts (`UI_PostRaceResults.fng`, `0x4E97E0`).
//!
//! Each is state and [`Changes`] only, as the front end's other screens:
//! `main.rs` fills the views ([`LobbyView`], [`RoomView`], the pre-race
//! rows, [`ResultsView`]) from the session, tells the front end what the
//! session did ([`Event`]) and carries out the asks ([`Ask`],
//! [`ResultsAsk`]). Nothing here speaks to the network: the views are the
//! original's columns, not a protocol's.
//!
//! The lobby's four buttons take LEFT and RIGHT, held at the ends
//! (`0x4FCDA0`), the focused one's `Highlight` lighting its text, its frame
//! and its glow (`0x49ED30`). The games listed are the ones the online
//! settings match, Create Game's own ([`GameOptions::admits`]), which
//! Filter (`UI_OLFilters.fng`) edits; the columns' heads sort them
//! ([`Order`]), a tap on one the PC's mouse. Ours: the password and the
//! game's password rows take the Vita's system keyboard, as the server
//! name's box does, and L, R and SQUARE sort too. The dialogs are drawn on
//! `GenericDialog_SMALL.fng` but the join's connection warning
//! (`GenericDialog_LARGE.fng`, [`Dialog::large`]). A player menu's View
//! Track Map and View Car open their screens over the room ([`Viewing`]).
//! The room's chat (`0x4E4A30` case 4, the online service's
//! "chat" and "priv" lines in the original) runs on the LAN server: "Chat
//! Here" and Send Private Message take the system keyboard, 160
//! characters; L and R scroll its lines ([`Chat`]).

use crate::feng::{feng_hash, Changes, Package};
use crate::front_end_menu::Input;
use crate::language::Strings;
use crate::quick_race::{kind, Settings, TrackFacts};
use crate::sms_screen::{scrollbar_changes, Scrollbar};
use crate::test_panel::{printf, Arg};
use std::cell::{Cell, RefCell};

/// The session a LAN game runs as (`0x850078`; 8 the online service's).
pub const SESSION: u32 = 0x200;

/// The packages, all in `FRONTEND/FrontB.lzc` but the pre-race page
/// (`GLOBAL/InGameRace.bun`, with the results' `UI_PostRaceResults.fng`).
pub const LAN_MAIN: &str = "UI_OLMAIN.fng";
pub const LOBBY: &str = "PC_OL_Lobby.fng";
pub const PASSWORD: &str = "UI_OLPassword.fng";
pub const ROOM: &str = "PC_OL_GameRoom.fng";
pub const HOST_MENU: &str = "UI_OLGameRoom_host.fng";
pub const CLIENT_MENU: &str = "UI_OLGameRoom_client.fng";
/// View Track Map's screen and View Car's (`0x4F26F0`, `0x4F2600`).
pub const VIEW_TRACK: &str = "UI_OL_ViewTrack.fng";
pub const VIEW_CAR: &str = "UI_OL_ViewCar.fng";
pub const PRE_RACE: &str = "UI_OLPreRaceStart.fng";
/// The lobby's Filter (`0x4E6530`), titled by its package, "Game Filters".
pub const FILTERS: &str = "UI_OLFilters.fng";
pub const IN_GAME_BUNDLE: &str = "GLOBAL/InGameRace.bun";

/// The header the packages title (`0x42ADB44C`).
pub const HEADER: u32 = 0x42AD_B44C;
/// `UI_OLPassword.fng`'s header, `PASSWORD` (`0x4D1810`).
pub const PASSWORD_TITLE: u32 = 0xB34A_B032;

/// Scripts by id.
pub const HIGHLIGHT: u32 = 0x249D_B7B7;
pub const UNHIGHLIGHT: u32 = 0x7AB5_521A;
pub const HIDE: u32 = 0x0016_A259;
pub const SHOW: u32 = 0x001C_A7C0;
pub const PULSE: u32 = 0x0382_6A28;
pub const INIT: u32 = 0x0017_44B3;
pub const INIT_PULSE: u32 = 0xA3E4_657B;
pub const READY: u32 = 0x039D_A474;
pub const NOT_READY: u32 = 0xF4E4_5F25;
pub const LOCKED: u32 = 0x6A09_6871;
pub const UNLOCKED: u32 = 0x28A1_65B4;
pub const FLASH: u32 = 0x02C8_56ED;
pub const GREYED_OUT: u32 = 0x8BA3_B617;
/// A lobby head's arrow, its column sorted up or down (`0x4FAA60`).
pub const SORT_UP: u32 = 0xC721_E3EC;
pub const SORT_DOWN: u32 = 0x1721_43BF;

/// The language's formats (`.rdata`): `%$d` (`0x78F744`), the players'
/// `%$d/%$d` (`0x78F770`), the ping's `%$dms` (`0x795FE8`) and `???`
/// (`0x795FF0`), the password's stars (`0x7912A8`), `%d` (`0x7845D4`),
/// the room's blank detail `--` (`0x794D44`).
const NUMBER: &str = "%$d";
const PLAYERS: &str = "%$d/%$d";
const PING: &str = "%$dms";
const PING_UNKNOWN: &str = "???";
const STARS: &str = "*******";
const PLAIN: &str = "%d";
const NO_DETAIL: &str = "--";

/// The language keys the screens write.
pub mod text {
    /// `LAN_MAIN_TITLE`, LAN Main's `Header_text` (`0x4BC7B0`).
    pub const LAN_MAIN_TITLE: u32 = 0x03F6_F2BF;
    /// `LAN_LOBBY`, the lobby's header in a LAN session (`0x4F1150`).
    pub const LOBBY_TITLE: u32 = 0xE502_58B1;
    /// `OL_MSG_LAN_CONFIRM_EXIT` and, hosting, `_SERVER_MODE`.
    pub const CONFIRM_EXIT: u32 = 0xC2E5_9520;
    pub const CONFIRM_EXIT_SERVER: u32 = 0x309B_91BA;
    /// `OL_JOINING_GAME`, "Joining game '%s'..." (`0x4F1620`).
    pub const JOINING: u32 = 0xD48F_BA40;
    /// `OL_MSG_CANNOT_JOIN_GAME`, `_FULL`, `_ALREADY_STARTED`,
    /// `_INCORRECT_PASSWORD`.
    pub const CANNOT_JOIN: u32 = 0xE3A9_AB2A;
    pub const GAME_FULL: u32 = 0xD155_595A;
    pub const ALREADY_STARTED: u32 = 0x1C09_8DDF;
    pub const WRONG_PASSWORD: u32 = 0xB5EA_A702;
    /// `OL_UNKNOWN_CONNECTION_MSG` and `OL_BAD_CONNECTION_MSG`, the join's
    /// warning (`0x4F1620`).
    pub const UNKNOWN_CONNECTION: u32 = 0x243F_8E1E;
    pub const BAD_CONNECTION: u32 = 0xA492_AE15;
    /// "Creating game..." (`0xCC6C959F`) and its failure
    /// `OL_MSG_GAMEROOM_ERROR_CREATING_GAME` (`0x4E4320`).
    pub const CREATING: u32 = 0xCC6C_959F;
    pub const CREATE_FAILED: u32 = 0xAB13_CAE4;
    /// The room's BACK: the host's `OL_SESSION_END`, a client's
    /// `OL_EXIT_ROOM_CLIENT` (`0x4E4A30`).
    pub const SESSION_END: u32 = 0xC304_FA53;
    pub const EXIT_ROOM: u32 = 0xA632_EEAD;
    /// "Starting Game Session..." (`0x9C6E60A4`) and its 15 s deadline's
    /// messages, a client's and the host's (`0x4E4A30`).
    pub const STARTING: u32 = 0x9C6E_60A4;
    pub const CANNOT_START_CLIENT: u32 = 0xB62E_143C;
    pub const CANNOT_START_HOST: u32 = 0x9B90_975B;
    /// `OL_KICK_PLAYER_MSG`, "Kicking %s from the game.", and the one kicked's
    /// `OL_KICKED_OUT_OF_GAME`.
    pub const KICKING: u32 = 0x7D1D_448D;
    pub const KICKED: u32 = 0x7D16_2708;
    /// `OL_HOST_QUIT_MESS`, the host gone; `LAN_CONNECTION_LOST`, the
    /// server gone.
    pub const HOST_QUIT: u32 = 0xEF7C_EE30;
    pub const SERVER_LOST: u32 = 0xA271_7C2A;
    /// `OL_MSG_PASSWORDS_DONT_MATCH` (ours on Create Game's continue: the
    /// original's own use is the account's, `0x49E3B0`).
    pub const PASSWORDS_DIFFER: u32 = 0xFF99_D845;
    /// `OL_GAME_ROOM_START_RACE`, `_READY`, `_CANCEL_READY` (`0x4E4320`).
    pub const START_RACE: u32 = 0x9A9F_1336;
    pub const READY: u32 = 0xFC00_D963;
    pub const CANCEL_READY: u32 = 0xBBF1_F488;
    /// `OL_GAME_ROOM_OPEN`, "OPEN SLOT".
    pub const OPEN_SLOT: u32 = 0x0F63_6A00;
    /// `OL_COUNTDOWN_TIMER`, "Race Countdown:  %d".
    pub const COUNTDOWN: u32 = 0x9B8C_9D7A;
    /// `OL_NOT_APPLICABLE`, "N/A".
    pub const NOT_APPLICABLE: u32 = 0x7F2F_7AD6;
    /// `TRACK_DIRECTION_FORWARD` and `_REVERSE`.
    pub const FORWARD: u32 = 0x9E4C_4648;
    pub const REVERSE: u32 = 0x22F2_54AF;
    /// `OL_MSG_GAMEROOM_RETRIEVING_CAR_INFO` and its `CANCEL` (`0x49EF50`).
    pub const RETRIEVING_CAR: u32 = 0xB419_C854;
    pub const CANCEL: u32 = 0x5413_89E5;
    /// A session's titles in Quick Race's screens: `OLX_RACE_MODE_SELECT`
    /// (`0x4E2A50`) and `OLX_RACE_TRACK_SELECT` (`0x4E2F30`), View Track
    /// Map's too.
    pub const MODES_TITLE: u32 = 0x47B2_76EF;
    pub const TRACKS_TITLE: u32 = 0x766A_0EDF;
    /// The online options' title, `OLX_RACE_MODE_OPTIONS` (`0x4EF3F0`).
    pub const OPTIONS_TITLE: u32 = 0x2454_48DB;
    /// Yes, No, the password's `REQUIRED`, `UNLIMITED`, `TIMELIMIT_NONE`,
    /// `LABEL_MINUTES`.
    pub const YES: u32 = 0xF770;
    pub const NO: u32 = 0x061C;
    pub const REQUIRED: u32 = 0xBB29_8A80;
    pub const UNLIMITED: u32 = 0x2F83_44EA;
    pub const NO_TIME_LIMIT: u32 = 0x53B1_57FC;
    pub const MINUTES: u32 = 0x5421_10C3;
    /// `OL_RESTRICTION_EVEN`, "Evenly Matched", and `_NONE`.
    pub const CLASS_EVEN: u32 = 0xFABF_C6DC;
    pub const CLASS_NONE: u32 = 0xFAC4_999E;
    /// The pre-race statuses (`0x4A0250`, `0x4A02D0`).
    pub const STATUS_READY: u32 = 0x8471_21DD;
    pub const STATUS_LOADING: u32 = 0xAEB6_FD26;
    pub const STATUS_WAITING: u32 = 0xDD68_EABB;
    pub const STATUS_DISCONNECTED: u32 = 0xA7DB_717F;
    /// The results' online line (`0x4E9210`): "Starting next race in %d
    /// seconds", "Waiting %d seconds for results", "Waiting for final
    /// server results".
    pub const NEXT_RACE_IN: u32 = 0xFA14_812C;
    pub const WAITING_RESULTS: u32 = 0x9059_9828;
    pub const WAITING_FINAL: u32 = 0x30CB_DCB6;
    /// `UI_COMMON_NEXT`, `MU_PAUSE_QUIT_RACE`, `MU_PAUSE_RESTART`
    /// (`0x4E9640`, `0x4E97E0`).
    pub const NEXT: u32 = 0x9344_7EE3;
    pub const QUIT_RACE: u32 = 0xFE4B_4CFA;
    pub const RESTART: u32 = 0x8083_3FC2;
    /// `OL_RESTART_REQUESTED`, the host's restart asked of a client.
    pub const RESTART_REQUESTED: u32 = 0x7AFA_F0EF;
}

/// A mode's label by its kind (`0x850088`), the lobby's column
/// (`0x4D1380`, by the game's flags) and the room's (`0x4E4320`): the
/// Quick Race rows' words, Outrun's `OL_OUTRUN`; none for another kind.
pub fn mode_label(kind: u32) -> Option<u32> {
    Some(match kind {
        kind::CIRCUIT => 0x93FD_EE74,
        kind::SPRINT => 0xDCB9_F861,
        kind::DRAG => 0x3510_2EDF,
        kind::DRIFT => 0xD716_2CFA,
        kind::URL => 0x75F9_03F4,
        kind::OUTRUN => 0x613D_3106,
        kind::STREET_X => 0x30DA_61E1,
        _ => return None,
    })
}

/// The `n`th (from 0) of a run of objects numbered 1 to 15, whose hashes
/// run on by one from `first` for the first nine and from `second` for
/// the rest (`_1`..`_9`, then `_10`..`_15`).
pub const fn numbered(first: u32, second: u32, n: usize) -> u32 {
    if n < 9 {
        first + n as u32
    } else {
        second + (n - 9) as u32
    }
}

fn number(value: i64) -> String {
    printf(NUMBER, &[Arg::Int(value)])
}

fn set_text(changes: &mut Changes, object: u32, text: String) {
    changes.by_hash.entry(object).or_default().text = Some(text);
}

fn set_script(changes: &mut Changes, object: u32, script: u32, ms: f32) {
    changes.by_hash.entry(object).or_default().script = Some((script, ms));
}

fn word(strings: &Strings, key: u32) -> String {
    strings.get(key).unwrap_or_default().to_string()
}

// ---------------------------------------------------------------- LAN Main

/// LAN Main's rows (`0x4BC7B0`, session `0x200`: no News, no Rankings).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MainAction {
    /// `PC_OL_Lobby.fng` (`0x4BC6C0`).
    Lobby,
    /// `UI_OLCarSelect.fng` (`0x4BC6F0`); here the Quick Race car screen
    /// (ours: the online car screen's package is not built).
    SelectCar,
    /// The main menu's `UI_OptionsMain.fng`, back to LAN Main (`0x4BC760`).
    Options,
}

/// One row: its icon, its label and what it opens (`0x51F670(icon, label)`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainRow {
    pub icon: u32,
    pub label: u32,
    pub action: MainAction,
}

pub const MAIN_ROWS: [MainRow; 3] = [
    MainRow {
        icon: 0x3B1B_7603,
        label: 0x4AB6_A4F8,
        action: MainAction::Lobby,
    },
    MainRow {
        icon: 0x9C0A_19E0,
        label: 0xC0BE_DF15,
        action: MainAction::SelectCar,
    },
    MainRow {
        icon: 0x5A5E_5137,
        label: 0xBD81_116C,
        action: MainAction::Options,
    },
];

/// LAN Main's title, on `Header_text` (`0x4BC7B0`).
pub fn main_title(changes: &mut Changes, strings: &Strings) {
    if let Some(title) = strings.get(text::LAN_MAIN_TITLE) {
        changes.object("Header_text").text = Some(title.to_string());
    }
}

// ------------------------------------------------------------------- Lobby

/// The lobby's rows shown at once (`_1` to `_15`).
pub const LOBBY_ROWS: usize = 15;

/// The lobby's objects by row: (the first nine's first hash, the rest's).
pub mod lobby {
    pub const NAMES: (u32, u32) = (0x5993_1102, 0x8BF5_3172);
    pub const MODES: (u32, u32) = (0x5AF8_583F, 0xBA03_604F);
    pub const RACERS: (u32, u32) = (0xCC1C_741D, 0x4FAA_F7ED);
    pub const COURSES: (u32, u32) = (0x54D8_B82E, 0xEFEF_BE1E);
    pub const PINGS: (u32, u32) = (0x5081_1D6B, 0x60A4_CAFB);
    /// `U2_mini_icon_n`, hidden on an empty row.
    pub const ICONS: (u32, u32) = (0x148F_75CA, 0xA67E_2F3A);
    /// `Lock_Icon_n`, `Locked` on a passworded game (`0x4BAFD0`).
    pub const LOCKS: (u32, u32) = (0x99BE_61C0, 0xD18A_99F0);
    /// `High_Light_n`.
    pub const BARS: (u32, u32) = (0x949F_4946, 0x2888_7236);
    /// "Players Online:" and "Games Created:"'s numbers (`0x4F1150`, on
    /// the tick).
    pub const PLAYERS_ONLINE: u32 = 0x0405_9A9C;
    pub const GAMES_CREATED: u32 = 0x154D_771C;
    /// The buttons' texts: Create Game, Join Game, Refresh, Filter.
    pub const BUTTONS: [u32; 4] = [0x626E_B826, 0xD4D9_D042, 0x14B7_6941, 0x68CF_7B18];
    /// Their frames (`UI_PC_GENERIC_BUTTON_SM_1..4`: `INIT` white at 150,
    /// `INIT_PULSE` to the highlight's lime at 255 and back).
    pub const FRAMES: [u32; 4] = [0x69BA_0835, 0x69BA_0836, 0x69BA_0837, 0x69BA_0838];
    /// Their glows (`Hide`, `Pulse` looping at 1200 ms).
    pub const GLOWS: [u32; 4] = [0xE0AF_7B8D, 0xE0AF_7B8E, 0xE0AF_7B8F, 0xE0AF_7B90];
    /// The columns' heads and their arrows, by [`super::Column`]
    /// (`0x4FAA60`); the package holds no arrow by Type's.
    pub const HEADS: [(u32, u32); 5] = [
        (0x17C1_230A, 0x3EF6_6D74),
        (0x6E35_1C30, 0x31E6_2B1A),
        (0x5B80_B337, 0x601E_AB61),
        (0x8E3E_2242, 0xBBB3_F6AC),
        (0xAAA4_23AB, 0x9979_A2D5),
    ];
}

/// One game on the LAN server, as the lobby's row reads it (`0x4D1380`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyGame {
    /// The server's number for it, which a join names.
    pub id: u16,
    /// The game's name: its host's.
    pub name: String,
    /// The mode as a Quick Race kind (`quick_race::kind`).
    pub kind: u32,
    /// The track's id (`TRACK_NAME_<id>`, `0x516280(track, 0)`).
    pub track: u16,
    pub players: u8,
    pub max_players: u8,
    /// The host's ping; none drawn "???" (below 0 in the original).
    pub ping_ms: Option<u32>,
    /// A password asked to join (the game's flag `+0xD`, `+0x114 & 0x10000`).
    pub password: bool,
    /// Its race begun (`0x80000`): never listed.
    pub started: bool,
    pub collisions: bool,
    pub race_breaker: bool,
    /// Evenly Matched: its host's car's class (`0x5B5330`, 0 the best);
    /// none under no restriction.
    pub class: Option<u8>,
}

/// What `main.rs` gives the lobby each frame ([`Front::set_lobby`]).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyView {
    /// The server's games; in [`Front::lobby`] the ones listed, in order.
    pub games: Vec<LobbyGame>,
    /// "Players Online:" and "Games Created:" (`0x4F1150`'s tick), every
    /// game counted.
    pub players_online: u32,
    pub games_created: u32,
}

/// The class a car that cannot be rated counts as, the lowest (ours).
pub const UNRATED_CLASS: u8 = 3;

/// The lobby's columns, by the original's numbers (`0x58F7D0`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Column {
    #[default]
    Connection = 0,
    Name = 1,
    /// Not compared: the order stays as it was.
    Type = 2,
    Racers = 3,
    Course = 4,
}

/// The columns by their numbers, as a tap on a head names them.
const COLUMNS: [Column; 5] = [
    Column::Connection,
    Column::Name,
    Column::Type,
    Column::Racers,
    Column::Course,
];

/// The columns L and R go through, left to right on the page (ours; Type
/// sorts nothing).
const SORT_ORDER: [Column; 4] = [
    Column::Name,
    Column::Racers,
    Column::Course,
    Column::Connection,
];

/// The lobby's order (`0x4FAA60`, `0x5907A0`): a press on a head sorts by
/// its column, each head turning between up and down for itself, up first.
/// By the connection, the best first, until one is pressed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Order {
    pub by: Column,
    /// Each head's last turn, up `true`; none before its first press.
    pub turned: [Option<bool>; 5],
}

impl Order {
    /// A press on a column's head.
    pub fn press(&mut self, column: Column) {
        let turned = &mut self.turned[column as usize];
        *turned = Some(!turned.unwrap_or(false));
        self.by = column;
    }

    /// L and R (ours): the next column over, sorted as its head was last
    /// turned, held at the ends.
    fn step(&mut self, right: bool) {
        let at = SORT_ORDER.iter().position(|&column| column == self.by);
        let next = match (at, right) {
            (Some(at), true) => (at + 1).min(SORT_ORDER.len() - 1),
            (Some(at), false) => at.saturating_sub(1),
            (None, _) => 0,
        };
        let column = SORT_ORDER[next];
        if Some(next) != at {
            self.by = column;
            self.turned[column as usize].get_or_insert(true);
        }
    }

    /// `games` sorted; `course` a track's name as the column shows it.
    fn sort(&self, games: &mut [LobbyGame], course: &dyn Fn(u16) -> String) {
        fn by<K: Ord>(games: &mut [LobbyGame], down: bool, key: impl Fn(&LobbyGame) -> K) {
            if down {
                games.sort_by_cached_key(|game| std::cmp::Reverse(key(game)));
            } else {
                games.sort_by_cached_key(key);
            }
        }
        let down = self.turned[self.by as usize] == Some(false);
        match self.by {
            // An unknown ping after the rest.
            Column::Connection => by(games, down, |game| game.ping_ms.unwrap_or(u32::MAX)),
            Column::Name => by(games, down, |game| game.name.to_lowercase()),
            Column::Type => {}
            Column::Racers => by(games, down, |game| u32::from(game.players)),
            Column::Course => by(games, down, |game| course(game.track).to_lowercase()),
        }
    }
}

/// The lobby's buttons, left to right (`+0x118`, `0x4FCDA0`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyButton {
    /// `0x4FAA00`: Quick Race's mode, track, options and car screens, then
    /// the room.
    CreateGame,
    /// `0x49EDD0`, `0x4F1620`.
    JoinGame,
    /// `0x4BB3F0`.
    Refresh,
    /// `UI_OLFilters.fng` ([`filter_rows`]).
    Filter,
}

pub const LOBBY_BUTTONS: [LobbyButton; 4] = [
    LobbyButton::CreateGame,
    LobbyButton::JoinGame,
    LobbyButton::Refresh,
    LobbyButton::Filter,
];

/// The lobby's changes: the header, the counts, the games in their rows
/// from `first` with `row` highlighted, the rows past them blank, the
/// focused button's glow and the heads' arrows. `label` reads a language
/// label by name (the tracks' `TRACK_NAME_<id>`).
pub fn lobby_changes(
    view: &LobbyView,
    order: &Order,
    row: usize,
    button: usize,
    strings: &Strings,
    label: &dyn Fn(&str) -> Option<String>,
    ms: f32,
) -> Changes {
    let mut changes = Changes::default();
    if let Some(title) = strings.get(text::LOBBY_TITLE) {
        set_text(&mut changes, HEADER, title.to_string());
    }
    set_text(
        &mut changes,
        lobby::PLAYERS_ONLINE,
        number(i64::from(view.players_online)),
    );
    set_text(
        &mut changes,
        lobby::GAMES_CREATED,
        number(i64::from(view.games_created)),
    );
    let first = crate::pause_menu::menu_window_start(row, view.games.len(), LOBBY_ROWS);
    let pulse = ms.rem_euclid(1200.0);
    for slot in 0..LOBBY_ROWS {
        let at = |pair: (u32, u32)| numbered(pair.0, pair.1, slot);
        let game = view.games.get(first + slot);
        let texts = match game {
            Some(game) => [
                game.name.clone(),
                mode_label(game.kind)
                    .and_then(|key| strings.get(key))
                    .unwrap_or_default()
                    .to_string(),
                printf(
                    PLAYERS,
                    &[
                        Arg::Int(i64::from(game.players)),
                        Arg::Int(i64::from(game.max_players)),
                    ],
                ),
                label(&format!("TRACK_NAME_{}", game.track)).unwrap_or_default(),
                match game.ping_ms {
                    Some(ms) => printf(PING, &[Arg::Int(i64::from(ms))]),
                    None => PING_UNKNOWN.to_string(),
                },
            ],
            None => Default::default(),
        };
        let focused = game.is_some() && first + slot == row;
        for (pair, text) in [
            lobby::NAMES,
            lobby::MODES,
            lobby::RACERS,
            lobby::COURSES,
            lobby::PINGS,
        ]
        .into_iter()
        .zip(texts)
        {
            let change = changes.by_hash.entry(at(pair)).or_default();
            change.text = Some(text);
            change.script = Some(if focused {
                (HIGHLIGHT, pulse)
            } else {
                (UNHIGHLIGHT, 0.0)
            });
        }
        changes.by_hash.entry(at(lobby::ICONS)).or_default().hidden = Some(game.is_none());
        let lock = changes.by_hash.entry(at(lobby::LOCKS)).or_default();
        lock.hidden = Some(game.is_none());
        if let Some(game) = game {
            lock.script = Some((if game.password { LOCKED } else { UNLOCKED }, 0.0));
        }
        set_script(
            &mut changes,
            at(lobby::BARS),
            if focused { HIGHLIGHT } else { UNHIGHLIGHT },
            0.0,
        );
    }
    // The focused button (`0x49ED30`): its text's `Highlight`, whose
    // `BUTTON_HIGHLIGHT` runs its frame's `INIT_PULSE` and its glow's
    // `PULSE`; the rest's `UnHighlight` their `INIT` and `HIDE`.
    for at in 0..lobby::BUTTONS.len() {
        let on = at == button;
        let (text, frame, glow) = if on {
            ((HIGHLIGHT, 0.0), (INIT_PULSE, pulse), (PULSE, pulse))
        } else {
            ((UNHIGHLIGHT, 0.0), (INIT, 0.0), (HIDE, 0.0))
        };
        set_script(&mut changes, lobby::BUTTONS[at], text.0, text.1);
        set_script(&mut changes, lobby::FRAMES[at], frame.0, frame.1);
        set_script(&mut changes, lobby::GLOWS[at], glow.0, glow.1);
    }
    for (&(head, arrow), turned) in lobby::HEADS.iter().zip(order.turned) {
        if let Some(up) = turned {
            set_script(
                &mut changes,
                arrow,
                if up { SORT_UP } else { SORT_DOWN },
                0.0,
            );
        }
        // Ours: the column sorted by lit, as L and R choose it unseen.
        if head == lobby::HEADS[order.by as usize].0 {
            changes.by_hash.entry(head).or_default().colour = Some(SORTED);
        }
    }
    changes
}

/// The sorted column's head (ours): the highlight's lime.
const SORTED: [u8; 4] = [190, 255, 50, 255];

/// The lobby's and the player menus' scroll bar (`0x4F1150`: `0x542AC0(pkg,
/// "ScrollBar", 1, 0, 0)`).
const LIST_BAR: Scrollbar = Scrollbar {
    name: "ScrollBar",
    vertical: true,
    ends: false,
};

/// The scroll bar at a list's row (`0x4BAFD0`, `0x4D2BA0`: `0x538080(1,
/// rows, row)`): its handle and arrows hidden with one row or none.
pub fn list_bar(changes: &mut Changes, package: &Package, rows: usize, row: usize) {
    let bar = scrollbar_changes(package, LIST_BAR, 1, rows, row + 1);
    changes.by_hash.extend(bar.by_hash);
}

// ------------------------------------------------------------ Create Game

/// The online options' rows (`0x4B41C0`, every mode in sessions 8 and
/// `0x200`), in their order. Ranked and Private Room are the online
/// service's and are not offered in a LAN game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OptionRow {
    /// "Password protected?" (`OL_OPT_PASSWORDED`, `0x85009B`; `0x4B34A0`).
    Passworded,
    /// "Enter password" and "Confirm password" (`0x85009C`, `0x8500A9`,
    /// shown as `*******` or `REQUIRED`; `0x4B3550`, `0x4B35A0`).
    EnterPassword,
    ConfirmPassword,
    /// Outrun's "Number of Points to Win" (`0x850090`, 0 to 6 over
    /// [`OUTRUN_POINTS`] and `UNLIMITED`; `0x4B35F0`) and "Time Limit"
    /// (`0x850094`, 0 to 4 over [`OUTRUN_MINUTES`]; `0x4B36A0`).
    OutrunPoints,
    OutrunTime,
    /// The track's direction (`0x4B40B0`), the Quick Race record's.
    Direction,
    /// The laps (`0x4B3E40`), the Quick Race record's.
    Laps,
    /// "Maximum Players" (`OL_OPT_MAX_PLAYERS`, `0x850080`; `0x4B3110`,
    /// `0x4B3190`).
    MaxPlayers,
    /// "Collision Detection" (`0x85009A`; `0x4B3270`).
    Collisions,
    /// "Car Performance Restrictions" (`0x85008C`; `0x4B3300`): 0 Evenly
    /// Matched, else None.
    Class,
    /// "Race Breaker" (`OL_GAME_BREAKER`, `0x850099`; `0x4B3390`).
    RaceBreaker,
    /// The filter's "Game Mode" (`0x850088`; `0x4A0B80`).
    GameMode,
}

impl OptionRow {
    /// The row's name (`+0x2C`'s label).
    pub fn label(self) -> u32 {
        match self {
            OptionRow::Passworded => 0x744A_80A7,
            OptionRow::EnterPassword => 0x9953_843B,
            OptionRow::ConfirmPassword => 0x97CB_518B,
            OptionRow::OutrunPoints => 0x81CA_A8E6,
            OptionRow::OutrunTime => 0xFE40_7A18,
            OptionRow::Direction => crate::quick_race::OptionRow::Direction.label(),
            OptionRow::Laps => crate::quick_race::OptionRow::Laps.label(),
            OptionRow::MaxPlayers => 0xA409_67B0,
            OptionRow::Collisions => 0x7712_E575,
            OptionRow::Class => 0x96A1_E80F,
            OptionRow::RaceBreaker => 0xB82A_976E,
            OptionRow::GameMode => 0xFD81_B9F7,
        }
    }

    /// Whether ACCEPT types its text (the keyboard) rather than going on.
    pub fn typed(self) -> bool {
        matches!(self, OptionRow::EnterPassword | OptionRow::ConfirmPassword)
    }
}

/// Outrun's points to win by index (`0x78DA98`; index 6 `UNLIMITED`) and
/// its minutes (`0x78DAA0`; 0 `TIMELIMIT_NONE`).
pub const OUTRUN_POINTS: [u32; 6] = [10, 20, 30, 40, 50, 100];
pub const OUTRUN_MINUTES: [u32; 5] = [0, 2, 5, 8, 10];

/// The game's password's longest (`0x85009C`'s 13 bytes with its NUL).
pub const PASSWORD_MAX: usize = 12;

/// The drag strip on which a drag takes three players (`0x4B3110`: 4402,
/// `0x1132`).
pub const THREE_LANE_DRAG: u16 = 4402;

/// The online settings (`0x850080`), one record for Create Game, besides
/// the Quick Race record's track, direction and laps, and for the lobby's
/// filter; kept until the game quits, in no save.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameOptions {
    /// The game's mode (`0x850088`, a `quick_race::kind`): Create Game's,
    /// the filter's, or the last game joined's.
    pub kind: u32,
    pub passworded: bool,
    pub password: String,
    pub confirm: String,
    /// Indices into [`OUTRUN_POINTS`] (6 unlimited) and [`OUTRUN_MINUTES`].
    pub outrun_points: u8,
    pub outrun_time: u8,
    pub max_players: u8,
    pub min_players: u8,
    pub collisions: bool,
    /// `0x85008C` set: no restriction ("None"); clear, Evenly Matched.
    pub any_class: bool,
    pub race_breaker: bool,
}

/// The original's (`0x5030E0`): a circuit, no password, collisions and
/// Race Breaker on, no restriction, Outrun's 30 points and no time limit.
impl Default for GameOptions {
    fn default() -> GameOptions {
        GameOptions {
            kind: kind::CIRCUIT,
            passworded: false,
            password: String::new(),
            confirm: String::new(),
            outrun_points: 2,
            outrun_time: 0,
            max_players: 6,
            min_players: MIN_PLAYERS,
            collisions: true,
            any_class: true,
            race_breaker: true,
        }
    }
}

impl GameOptions {
    /// Whether the lobby lists `game` to a player whose car is of class
    /// `own`: the server is always asked by these settings (`0x4BB0F0`,
    /// `0x5904C0`), whether Filter was opened or not. The same mode,
    /// collisions and Race Breaker; under no restriction the games without
    /// one, under Evenly Matched those whose host's car is of this
    /// player's class; and none already racing.
    pub fn admits(&self, game: &LobbyGame, own: u8) -> bool {
        // A mode the search has no flag for (Free Run) asks for none.
        let mode = mode_label(self.kind).is_none() || game.kind == self.kind;
        let class = match game.class {
            None => self.any_class,
            Some(host) => !self.any_class && host == own,
        };
        !game.started
            && mode
            && class
            && game.collisions == self.collisions
            && game.race_breaker == self.race_breaker
    }
}

/// The filter's modes in LEFT and RIGHT's order (`0x4A0B80`), wrapping.
pub const FILTER_MODES: [u32; 7] = [
    kind::CIRCUIT,
    kind::SPRINT,
    kind::DRAG,
    kind::DRIFT,
    kind::STREET_X,
    kind::URL,
    kind::OUTRUN,
];

/// The filter's rows in a LAN session (`0x4D4560`; Ranked is the online
/// service's), a mode it does not offer made a circuit.
pub fn filter_rows(options: &mut GameOptions) -> Vec<Admitted> {
    if !FILTER_MODES.contains(&options.kind) {
        options.kind = kind::CIRCUIT;
    }
    let mut rows = [
        OptionRow::GameMode,
        OptionRow::Class,
        OptionRow::RaceBreaker,
        OptionRow::Collisions,
    ]
    .map(|row| Admitted { row, enabled: true })
    .to_vec();
    filter_breaker(options, &mut rows);
    rows
}

/// Race Breaker by the filter's mode: No and greyed in a drift and Street
/// X, which have none; elsewhere it takes input, as it was left.
fn filter_breaker(options: &mut GameOptions, rows: &mut [Admitted]) {
    let none = matches!(options.kind, kind::DRIFT | kind::STREET_X);
    if none {
        options.race_breaker = false;
    }
    for admitted in rows {
        if admitted.row == OptionRow::RaceBreaker {
            admitted.enabled = !none;
        }
    }
}

/// The most players a game of `kind` on `track` takes (`0x4B3110`): six
/// in U.R.L., three in a drag on 4402, else four.
pub fn max_players(kind: u32, track: u16) -> u8 {
    if kind == kind::URL {
        6
    } else if kind == kind::DRAG && track == THREE_LANE_DRAG {
        3
    } else {
        4
    }
}

/// The fewest (`0x850081`): two, three in a ranked game (none in LAN).
pub const MIN_PLAYERS: u8 = 2;

/// One admitted row and whether it takes input.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Admitted {
    pub row: OptionRow,
    pub enabled: bool,
}

/// `0x4B41C0`'s rows for the record's kind on `track`, `unlocked` the
/// reverse's gate, and what the build writes: the password's flag
/// cleared (`0x4B41F3`), the direction forward where it is not offered,
/// one lap where the laps are not, Race Breaker off in a drift or Street
/// X, the players at the most (`0x4B3110`). The password's text rows take
/// input only with the flag set (I: their enabling is the base row's).
pub fn option_rows(
    settings: &mut Settings,
    options: &mut GameOptions,
    track: TrackFacts,
    unlocked: bool,
) -> Vec<Admitted> {
    let kind = settings.kind;
    let mut rows = Vec::new();
    let mut add = |row: OptionRow, enabled: bool| rows.push(Admitted { row, enabled });
    options.passworded = false;
    add(OptionRow::Passworded, true);
    add(OptionRow::EnterPassword, false);
    add(OptionRow::ConfirmPassword, false);
    if kind == kind::OUTRUN {
        add(OptionRow::OutrunPoints, true);
        add(OptionRow::OutrunTime, true);
    }
    let current = settings.current_mut();
    if kind == kind::OUTRUN || !track.reverse || !unlocked {
        current.direction = 0;
    } else {
        add(OptionRow::Direction, true);
    }
    if matches!(kind, kind::SPRINT | kind::DRAG | kind::OUTRUN)
        || (kind == kind::DRIFT && track.drift_type == 1)
    {
        current.laps = 1;
    } else {
        current.laps = current.laps.clamp(1, 10);
        add(OptionRow::Laps, true);
    }
    options.max_players = max_players(kind, current.track);
    options.min_players = MIN_PLAYERS;
    add(OptionRow::MaxPlayers, true);
    add(OptionRow::Collisions, true);
    add(OptionRow::Class, true);
    if matches!(kind, kind::DRIFT | kind::STREET_X) {
        options.race_breaker = false;
    } else {
        add(OptionRow::RaceBreaker, true);
    }
    rows
}

/// The cursor over the rows (`0x5390E0`'s rule): with `down` none the
/// first row that takes input (`0x539650(0)`), else the next one up or down
/// past those that take none, held at the ends.
pub fn step_option(rows: &[Admitted], at: usize, down: Option<bool>) -> usize {
    let Some(down) = down else {
        return rows.iter().position(|row| row.enabled).unwrap_or(0);
    };
    let mut next = at;
    loop {
        next = match (down, next.checked_sub(1)) {
            (true, _) => next + 1,
            (false, Some(up)) => up,
            (false, None) => return at,
        };
        match rows.get(next) {
            None => return at,
            Some(row) if row.enabled => return next,
            Some(_) => {}
        }
    }
}

/// LEFT or RIGHT on a row (`0x4B3190` and its kin): the toggles flip, the
/// cycles wrap, the players wrap between the fewest and the most. The
/// password's flag enables its text rows in `rows`.
pub fn edit(
    settings: &mut Settings,
    options: &mut GameOptions,
    rows: &mut [Admitted],
    row: OptionRow,
    right: bool,
) {
    let step = |value: u8, top: u8| -> u8 {
        if right {
            if value >= top {
                0
            } else {
                value + 1
            }
        } else if value == 0 {
            top
        } else {
            value - 1
        }
    };
    match row {
        OptionRow::Passworded => {
            options.passworded = !options.passworded;
            for admitted in rows.iter_mut() {
                if admitted.row.typed() {
                    admitted.enabled = options.passworded;
                }
            }
        }
        OptionRow::EnterPassword | OptionRow::ConfirmPassword => {}
        OptionRow::OutrunPoints => options.outrun_points = step(options.outrun_points, 6),
        OptionRow::OutrunTime => options.outrun_time = step(options.outrun_time, 4),
        OptionRow::Direction => {
            let message = if right {
                crate::front_end::message::RIGHT
            } else {
                crate::front_end::message::LEFT
            };
            crate::quick_race::edit(
                settings,
                crate::quick_race::SESSION,
                crate::quick_race::OptionRow::Direction,
                message,
            );
        }
        OptionRow::Laps => {
            let message = if right {
                crate::front_end::message::RIGHT
            } else {
                crate::front_end::message::LEFT
            };
            crate::quick_race::edit(
                settings,
                crate::quick_race::SESSION,
                crate::quick_race::OptionRow::Laps,
                message,
            );
        }
        OptionRow::MaxPlayers => {
            let top = max_players(settings.kind, settings.current().track);
            let low = options.min_players;
            options.max_players = if right {
                if options.max_players + 1 > top {
                    low
                } else {
                    options.max_players + 1
                }
            } else if options.max_players <= low {
                top
            } else {
                options.max_players - 1
            };
        }
        OptionRow::Collisions => options.collisions = !options.collisions,
        OptionRow::Class => options.any_class = !options.any_class,
        OptionRow::RaceBreaker => options.race_breaker = !options.race_breaker,
        OptionRow::GameMode => {
            let at = FILTER_MODES
                .iter()
                .position(|&mode| mode == options.kind)
                .unwrap_or(0);
            let count = FILTER_MODES.len();
            let next = if right { at + 1 } else { at + count - 1 };
            options.kind = FILTER_MODES[next % count];
            filter_breaker(options, rows);
        }
    }
}

/// A row's value as its `+0x30` shows it.
pub fn value_text(
    row: OptionRow,
    settings: &Settings,
    options: &GameOptions,
    strings: &Strings,
) -> String {
    let yes_no = |on: bool| word(strings, if on { text::YES } else { text::NO });
    match row {
        OptionRow::Passworded => yes_no(options.passworded),
        OptionRow::EnterPassword | OptionRow::ConfirmPassword => {
            let typed = if row == OptionRow::EnterPassword {
                &options.password
            } else {
                &options.confirm
            };
            if typed.is_empty() {
                word(strings, text::REQUIRED)
            } else {
                STARS.to_string()
            }
        }
        OptionRow::OutrunPoints => match OUTRUN_POINTS.get(usize::from(options.outrun_points)) {
            Some(&points) => printf(PLAIN, &[Arg::Int(i64::from(points))]),
            None => word(strings, text::UNLIMITED),
        },
        OptionRow::OutrunTime => match OUTRUN_MINUTES.get(usize::from(options.outrun_time)) {
            Some(&0) | None => word(strings, text::NO_TIME_LIMIT),
            // "%d %s" (`0x4B3640`).
            Some(&minutes) => format!("{minutes} {}", word(strings, text::MINUTES)),
        },
        OptionRow::Direction => word(
            strings,
            if settings.current().direction == 0 {
                text::FORWARD
            } else {
                text::REVERSE
            },
        ),
        OptionRow::Laps => printf(PLAIN, &[Arg::Int(i64::from(settings.current().laps))]),
        OptionRow::MaxPlayers => printf(PLAIN, &[Arg::Int(i64::from(options.max_players))]),
        OptionRow::Collisions => yes_no(options.collisions),
        OptionRow::Class => word(
            strings,
            if options.any_class {
                text::CLASS_NONE
            } else {
                text::CLASS_EVEN
            },
        ),
        OptionRow::RaceBreaker => yes_no(options.race_breaker),
        OptionRow::GameMode => mode_label(options.kind)
            .map(|key| word(strings, key))
            .unwrap_or_default(),
    }
}

/// Whether the options may go on to the car screen: a passworded game's
/// password typed and confirmed (ours, [`text::PASSWORDS_DIFFER`]
/// otherwise).
pub fn options_ready(options: &GameOptions) -> bool {
    !options.passworded || (!options.password.is_empty() && options.password == options.confirm)
}

/// The game Create Game hosts: what the room and the lobby's row show and
/// the race runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameSetup {
    pub kind: u32,
    pub track: u16,
    pub reverse: bool,
    pub laps: u16,
    pub options: GameOptions,
    /// The host's car, the car screen's handle.
    pub car: String,
    /// Its class (`0x5B5330`), which `main.rs` fills: an Evenly Matched
    /// game's.
    pub class: Option<u8>,
}

impl GameSetup {
    pub fn of(settings: &Settings, options: &GameOptions, car: &str) -> GameSetup {
        let current = settings.current();
        GameSetup {
            kind: settings.kind,
            track: current.track,
            reverse: current.direction != 0,
            laps: current.laps,
            options: options.clone(),
            car: car.to_string(),
            class: None,
        }
    }
}

// -------------------------------------------------------------------- Room

/// The room's six slots.
pub const ROOM_SLOTS: usize = 6;

/// The room's objects.
pub mod room {
    /// `Player_Name_1..6`, top to bottom.
    pub const NAMES: u32 = 0xBD1C_275C;
    /// `Ready_Indicator_1..6` (`Ready`, `Not Ready`, `Hide`).
    pub const READY: u32 = 0xB049_3660;
    /// `STATUS_1..6`, an arrow image beside each name, put on `Hide` as
    /// the room opens and whenever it dims (`0x4E4320`, `0x49EFE0`).
    pub const STATUS: u32 = 0x04B6_E833;
    /// `High_Light_1..6`.
    pub const BARS: u32 = 0x949F_4946;
    /// The button's text (`Option_Button_1`), its plate, and the box round
    /// it (`U2_Highlight_box.tga`), both run by the text's scripts.
    pub const BUTTON: u32 = 0xBA9B_A7E3;
    pub const BUTTON_FRAME: u32 = 0xB100_0CC7;
    pub const BOX: u32 = 0xABC0_8912;
    /// The box's parts: its right, left, top and bottom edges, then its
    /// corners, bottom right, top right, top left and bottom left.
    pub const BOX_EDGES: [u32; 4] = [0x39CC_3722, 0x39CC_3701, 0xBE9A_B445, 0x39CC_3743];
    pub const BOX_CORNERS: [u32; 4] = [0x9A5B_5CE7, 0x9A5B_5FFF, 0xD587_3D85, 0x9A5B_5CC6];
    /// "Race Countdown:  %d", hidden at the start (`0x4E4320`).
    pub const COUNTDOWN: u32 = 0xA6F5_2EE0;
    /// The game's details: the track, the laps and the direction (the
    /// mode's `0x23EAE8B9` is not in the package).
    pub const TRACK: u32 = 0x566B_F78A;
    pub const LAPS: u32 = 0x566B_F78B;
    pub const DIRECTION: u32 = 0x8039_C059;
    /// The focused player's car, its match against the player's and the
    /// rank (`0x4BBC..`: blank off a player's row, the rank N/A in LAN).
    pub const CAR: u32 = 0xB26C_37AE;
    pub const CHALLENGE: u32 = 0xCC87_8E5B;
    pub const RANK: u32 = 0x7297_9984;
    /// `Ping_Circle_1..3`, the focused player's connection
    /// ([`super::ping_circles`]).
    pub const CIRCLES: u32 = 0x0FF8_1EAE;
    /// `Group(72)`, the details' group (alpha 0 at rest), and
    /// `Private_Group`, the private room's welcome.
    pub const DETAILS: u32 = 0x84CC_BB46;
    pub const PRIVATE: u32 = 0x5ED5_3566;
    /// The chat's lines, the package's placeholder blanked (`0x4E4320`),
    /// and "Chat Here", the room's last row (`0x759898CB`, case 4).
    pub const CHAT: u32 = 0x4162_454C;
    pub const CHAT_HERE: u32 = 0x7598_98CB;
    /// The player menus' rows (`Host_Option_1..7`, `Client_Option_1..7`)
    /// and their bars (`Host_High_Light_n`, `Client_High_Light_n`).
    pub const HOST_ROWS: u32 = 0xBD13_3F65;
    pub const CLIENT_ROWS: u32 = 0x09EF_01E6;
    pub const HOST_BARS: u32 = 0xDD16_76A3;
    pub const CLIENT_BARS: u32 = 0xDF21_91A4;
    pub const MENU_ROWS: usize = 7;
}

/// What View Car shows of a player's car: its model, for the two logos
/// (`0x511E60`), and its bars, 0 to 1: ACCELERATION (`0x5B53A0`), TOP
/// SPEED (`0x5B6A20`) and HANDLING (`0x5B5490`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CarLook {
    pub model: String,
    pub bars: [f32; 3],
}

/// One player in the room, host first.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomPlayer {
    /// The session's slot, which stays the player's as others come and go.
    pub slot: u8,
    pub name: String,
    /// A client's Ready (the player's flag `0x8000000`); the host's row
    /// always shows it (`0x49F270`).
    pub ready: bool,
    pub ping_ms: Option<u32>,
    /// The player's car's shown name (`0x5120B0`), empty for none ("--").
    pub car: String,
    /// The car's class against the player's own (`0x5B5330`'s difference,
    /// `-3..=3`, `CHALLENGE_DATA_*`); none blank.
    pub challenge: Option<i8>,
    /// The car for View Car, once it has come (the record's `+0x92C`).
    pub look: Option<CarLook>,
}

/// What `main.rs` gives the room each frame.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomView {
    /// This player hosts the game (`0x850084` 0).
    pub host: bool,
    /// The players, the host first; this player's own row is `me`.
    pub players: Vec<RoomPlayer>,
    pub me: usize,
    pub max_players: u8,
    pub min_players: u8,
    pub kind: u32,
    pub track: u16,
    pub reverse: bool,
    pub laps: u16,
    /// The race's countdown, ms since it began (`+0x1178`, `+0x117C`).
    pub countdown_ms: Option<u32>,
    /// "Starting Game Session...", ms since asked (`0x37C873AF`).
    pub starting_ms: Option<u32>,
}

impl RoomView {
    /// The host's Start Race takes input with the host and enough ready
    /// clients (`0x4D1EA0`: one plus the ready at least the fewest).
    pub fn can_start(&self) -> bool {
        let ready = self.players.iter().skip(1).filter(|p| p.ready).count();
        self.host && 1 + ready >= usize::from(self.min_players.max(1))
    }

    /// The countdown's number (`0x49F240` starts it at 10, each `Flash`
    /// run a step), none before it or once the host starts (below -1).
    pub fn countdown(&self) -> Option<i32> {
        self.countdown_ms
            .map(|ms| COUNTDOWN_FROM - (ms / COUNTDOWN_STEP_MS) as i32)
            .filter(|&n| n >= -1)
    }

    /// Whether the countdown ran out: the host starts the race (`0x4E4A30`
    /// at -1, `0x4BB6E0`).
    pub fn countdown_done(&self) -> bool {
        self.countdown_ms
            .is_some_and(|ms| COUNTDOWN_FROM - (ms / COUNTDOWN_STEP_MS) as i32 <= -1)
    }
}

pub const COUNTDOWN_FROM: i32 = 10;
/// The countdown label's `Flash`, 1200 ms a run.
pub const COUNTDOWN_STEP_MS: u32 = 1200;
/// "Starting Game Session..."'s deadline (`+0x119C`, now plus 15 s).
pub const START_DEADLINE_MS: u32 = 15_000;

/// The three circles by the player's ping, the online rooms' rule
/// (`0x4BBA20`): none `Unknown` (`0x49F660`), to 50 ms three good
/// (`0x49F400`), to 150 two fair (`0x49F490`), past it one bad
/// (`0x49F570`). The original's LAN rooms always show three good; ours are
/// also joined over the internet, so they keep the rule.
pub fn ping_circles(ping_ms: Option<u32>) -> [u32; 3] {
    let of = |name: &str| feng_hash(name);
    let off = of("Off");
    match ping_ms {
        None => [of("Unknown"); 3],
        Some(0..=50) => [of("GoodConnection"); 3],
        Some(51..=150) => [of("RegConnection"), of("RegConnection"), off],
        Some(_) => [of("BadConnection"), off, off],
    }
}

/// The highlight box put round "Chat Here" (ours: the PC clicks the row,
/// nothing there shows a pad's focus): round `High_Light_8`'s bar, short of
/// the scroll bar's arrow.
const CHAT_BOX: ([f32; 2], [f32; 2]) = ([-17.0, 166.0], [274.0, 11.0]);

/// The box at `centre`, `half` its size, its corners' size kept (the
/// package's stands 137 by 20 round the button).
fn place_box(changes: &mut Changes, (centre, half): ([f32; 2], [f32; 2])) {
    let mut at = |object: u32, position: [f32; 2], size: Option<[f32; 2]>| {
        let change = changes.by_hash.entry(object).or_default();
        change.position = Some(position);
        change.size = size;
    };
    let [w, h] = half;
    at(room::BOX, centre, Some([1.0, 1.0]));
    let [right, left, top, bottom] = room::BOX_EDGES;
    let upright = Some([8.0, (2.0 * h - 20.0).max(1.0)]);
    let across = Some([8.0, 2.0 * w - 20.0]);
    at(right, [w, 0.0], upright);
    at(left, [-w, 0.0], upright);
    at(top, [0.0, -h], across);
    at(bottom, [0.0, h], across);
    let [bottom_right, top_right, top_left, bottom_left] = room::BOX_CORNERS;
    at(bottom_right, [w - 2.0, h - 2.0], None);
    at(top_right, [w - 2.0, 2.0 - h], None);
    at(top_left, [2.0 - w, 2.0 - h], None);
    at(bottom_left, [2.0 - w, h - 2.0], None);
}

/// The challenge's words by the class difference (`0x4BBD..`'s switch).
pub fn challenge_label(gap: i8) -> Option<u32> {
    Some(match gap {
        0 => 0xD094_2448,
        1 => 0x182F_AD46,
        2 => 0x1A84_D5E7,
        3 => 0x1CD9_FE88,
        -1 => 0x1E8D_8068,
        -2 => 0x6B87_BD29,
        -3 => 0xB881_F9EA,
        _ => return None,
    })
}

/// A player menu's rows (`0x4D2BA0` the host's, its client twin): View
/// Track Map (not in Outrun), View Car, Send Private Message, and the
/// host's Kick Player; Feedback is the online service's.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MenuRow {
    ViewTrack,
    ViewCar,
    Message,
    Kick,
}

impl MenuRow {
    pub fn label(self) -> u32 {
        match self {
            MenuRow::ViewTrack => 0x7A25_5162,
            MenuRow::ViewCar => 0xE2D5_AD1E,
            MenuRow::Message => 0x69B3_6B15,
            MenuRow::Kick => 0x35AA_A91C,
        }
    }
}

/// On this player's own row neither the message nor the kick (ours: a
/// message to oneself, which the Author ruled out).
pub fn menu_rows(host: bool, kind: u32, own: bool) -> Vec<MenuRow> {
    let mut rows = Vec::new();
    if kind != kind::OUTRUN {
        rows.push(MenuRow::ViewTrack);
    }
    rows.push(MenuRow::ViewCar);
    if !own {
        rows.push(MenuRow::Message);
        if host {
            rows.push(MenuRow::Kick);
        }
    }
    rows
}

/// The chat box (`0x4D2A70`): four drawn lines shown (`+0x70`), 4 KiB of
/// them kept, line breaks counted, the oldest dropped whole (`0x49FA00`).
pub const CHAT_SHOWN_LINES: usize = 4;
pub const CHAT_KEPT_BYTES: usize = 0x1000;
/// Lines heard while the room is not drawn, at most (ours).
const CHAT_WAITING: usize = 32;
/// The chat text's width in its font's pixels (the package's `0x4162454C`,
/// `0x49F970`'s `+0x68`).
pub const CHAT_WIDTH: f32 = 825.0;
/// A line's most characters (`0x555F80`'s 0xA0).
pub const CHAT_MAX: usize = 160;
/// "[Private message]" (`0xDA2B33AF`).
pub const PRIVATE_MESSAGE: u32 = 0xDA2B_33AF;

/// A chat line as the room got it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChatLine {
    pub name: String,
    pub text: String,
    pub private: bool,
    /// This player's own line.
    pub sent: bool,
}

impl ChatLine {
    /// As the original writes it (`0x5928..`): "name> text"; a private
    /// line "name [Private message]> text", one's own sent
    /// "[Private message]> text".
    pub fn shown(&self, strings: &Strings) -> String {
        if !self.private {
            return format!("{}> {}", self.name, self.text);
        }
        let tag = word(strings, PRIVATE_MESSAGE);
        if self.sent {
            format!("{tag}> {}", self.text)
        } else {
            format!("{} {tag}> {}", self.name, self.text)
        }
    }
}

/// A text cut into drawn lines as the chat does (`0x49F970`, `0x4BC0C0`):
/// at the last space before the width runs out, else where it does, the
/// spaces after a cut dropped. `width` measures a string in the font.
pub fn chat_wrap(text: &str, most: f32, width: &dyn Fn(&str) -> f32) -> Vec<String> {
    let mut lines = Vec::new();
    let mut rest = text;
    while !rest.is_empty() {
        let mut space = None;
        let mut cut = rest.len();
        for (at, c) in rest.char_indices() {
            if c == ' ' && at > 0 {
                space = Some(at);
            }
            if width(&rest[..at + c.len_utf8()]) >= most {
                // One character at the least, so it ends.
                cut = space
                    .unwrap_or(at)
                    .max(rest.chars().next().map_or(1, char::len_utf8));
                break;
            }
        }
        lines.push(rest[..cut].to_string());
        rest = rest[cut..].trim_start_matches(' ');
    }
    lines
}

/// The room's chat (`0x4D2A70`'s object): its drawn lines, and how far back
/// the box is scrolled. It is the room screen's own in the original, made
/// empty with it (`0x4E4320` blanks the text, `0x4D1A60` lets it go), so
/// nothing is kept across leaving a room and joining again, nor over a race.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chat {
    /// Heard and not yet cut into drawn lines, which takes the font.
    waiting: RefCell<Vec<ChatLine>>,
    drawn: RefCell<Vec<String>>,
    /// Drawn lines below the box's last (`+0x70` less the four shown).
    back: Cell<usize>,
}

impl Chat {
    pub fn heard(&mut self, line: ChatLine) {
        let waiting = self.waiting.get_mut();
        waiting.push(line);
        if waiting.len() > CHAT_WAITING {
            waiting.remove(0);
        }
    }

    pub fn clear(&mut self) {
        *self = Chat::default();
    }

    /// The lines heard since the last frame cut and added (`0x49FA00`): a
    /// box scrolled back stays on its lines, one at the end follows.
    pub fn lay(&self, strings: &Strings, most: f32, width: &dyn Fn(&str) -> f32) {
        let mut waiting = self.waiting.borrow_mut();
        if waiting.is_empty() {
            return;
        }
        let mut drawn = self.drawn.borrow_mut();
        for line in waiting.drain(..) {
            for text in chat_wrap(&line.shown(strings), most, width) {
                drawn.push(text);
                if self.back.get() > 0 {
                    self.back.set(self.back.get() + 1);
                }
            }
        }
        let mut bytes: usize = drawn.iter().map(|line| line.len() + 1).sum();
        let mut drop = 0;
        while bytes >= CHAT_KEPT_BYTES {
            bytes -= drawn[drop].len() + 1;
            drop += 1;
        }
        drawn.drain(..drop);
        let most_back = drawn.len().saturating_sub(CHAT_SHOWN_LINES);
        self.back.set(self.back.get().min(most_back));
    }

    /// One line back or on (`0x4BC120`, `0x4BC150`), held at both ends.
    pub fn scroll(&self, back: bool) {
        let most = self.lines().saturating_sub(CHAT_SHOWN_LINES);
        let at = self.back.get();
        self.back.set(if back {
            (at + 1).min(most)
        } else {
            at.saturating_sub(1)
        });
    }

    pub fn lines(&self) -> usize {
        self.drawn.borrow().len()
    }

    /// The four lines shown (`0x4BC010`), one a line.
    pub fn text(&self) -> String {
        let drawn = self.drawn.borrow();
        let end = drawn.len() - self.back.get().min(drawn.len());
        drawn[end.saturating_sub(CHAT_SHOWN_LINES)..end].join("\n")
    }

    /// `Chat_ScrollBar` (`0x4BC010`: `0x538080(4, lines, first shown)`):
    /// its handle and arrows only once there is more than the box shows.
    pub fn bar(&self, changes: &mut Changes, package: &Package) {
        let lines = self.lines();
        let first = (lines.saturating_sub(self.back.get() + CHAT_SHOWN_LINES)) + 1;
        let bar = scrollbar_changes(package, CHAT_BAR, CHAT_SHOWN_LINES, lines, first);
        changes.by_hash.extend(bar.by_hash);
    }
}

/// The chat's scroll bar (`0x4D2A70`: `0x542AC0(pkg, "Chat_ScrollBar", 1,
/// 0, 0)`).
const CHAT_BAR: Scrollbar = Scrollbar {
    name: "Chat_ScrollBar",
    vertical: true,
    ends: false,
};

/// The room's changes: the track's details, the button, the six slots (the
/// players, then "OPEN SLOT" to the most, then nothing), the focused row,
/// the focused player's details, the chat and the countdown. `row` 0 is
/// the button, then the players, then "Chat Here". A player menu open
/// hides the details (`Hide` on `Group(72)`, `0x4E5300`).
pub fn room_changes(
    view: &RoomView,
    row: usize,
    strings: &Strings,
    label: &dyn Fn(&str) -> Option<String>,
    ms: f32,
    chat: &Chat,
    menu_open: bool,
) -> Changes {
    let mut changes = Changes::default();
    let pulse = ms.rem_euclid(1200.0);
    // The mode's label goes to `0x23EAE8B9` (`0x4E4320`), which the PC's
    // package does not hold: the original's room shows no mode, nor this.
    set_text(
        &mut changes,
        room::TRACK,
        label(&format!("TRACK_NAME_{}", view.track)).unwrap_or_default(),
    );
    set_text(
        &mut changes,
        room::DIRECTION,
        word(
            strings,
            if view.reverse {
                text::REVERSE
            } else {
                text::FORWARD
            },
        ),
    );
    set_text(
        &mut changes,
        room::LAPS,
        if matches!(
            view.kind,
            kind::DRAG | kind::FREE_RUN | kind::SPRINT | kind::OUTRUN
        ) {
            word(strings, text::NOT_APPLICABLE)
        } else {
            number(i64::from(view.laps))
        },
    );
    set_text(&mut changes, room::CHAT, chat.text());
    // "Chat Here" stays in the lime of its `INIT`: its `Highlight` and
    // `UnHighlight`, which the original runs nowhere, put it behind the
    // panel. Unfocused it is white, as the other rows' `UnHighlight` (ours).
    let chatting = row == view.players.len() + 1;
    set_script(&mut changes, room::CHAT_HERE, INIT, 0.0);
    if !chatting {
        changes.by_hash.entry(room::CHAT_HERE).or_default().colour = Some([255; 4]);
    }
    // The game's details shown, the online service's private room's text
    // hidden (`0x4BBB..`: `+0x11BD` and `+0x11BC` clear in a LAN game).
    set_script(
        &mut changes,
        room::DETAILS,
        if menu_open { HIDE } else { SHOW },
        0.0,
    );
    set_script(&mut changes, room::PRIVATE, HIDE, 0.0);
    // The button (`0x4D1EA0`, `0x49EFE0`): its text's scripts run its
    // plate's and the box's (`BUTTON_HIGHLIGHT`, `BUTTON_UNHIGHLIGHT` and
    // `READY`, the plate lit whole under dark words).
    let me_ready = view.players.get(view.me).is_some_and(|p| p.ready);
    set_text(
        &mut changes,
        room::BUTTON,
        word(
            strings,
            if view.host {
                text::START_RACE
            } else if me_ready {
                text::CANCEL_READY
            } else {
                text::READY
            },
        ),
    );
    let (button, plate) = if view.host && !view.can_start() {
        (GREYED_OUT, UNHIGHLIGHT)
    } else if !view.host && me_ready {
        (READY, READY)
    } else if row == 0 {
        (HIGHLIGHT, HIGHLIGHT)
    } else {
        (UNHIGHLIGHT, UNHIGHLIGHT)
    };
    set_script(&mut changes, room::BUTTON, button, pulse);
    set_script(&mut changes, room::BUTTON_FRAME, plate, 0.0);
    // Ours: the box also stands round a greyed Start Race in focus, which
    // the original leaves without a mark.
    if (row == 0 && button != READY) || chatting {
        set_script(&mut changes, room::BOX, HIGHLIGHT, pulse);
        if chatting {
            place_box(&mut changes, CHAT_BOX);
        }
    } else {
        set_script(&mut changes, room::BOX, UNHIGHLIGHT, 0.0);
    }
    let open = usize::from(view.max_players).min(ROOM_SLOTS);
    for slot in 0..ROOM_SLOTS {
        let at = |base: u32| base + slot as u32;
        let focused = row == slot + 1 && slot < view.players.len();
        match view.players.get(slot) {
            Some(player) => {
                set_text(&mut changes, at(room::NAMES), player.name.clone());
                let ready = player.ready || slot == 0;
                set_script(
                    &mut changes,
                    at(room::READY),
                    if ready { READY } else { NOT_READY },
                    0.0,
                );
            }
            None => {
                let text = if slot < open {
                    word(strings, text::OPEN_SLOT)
                } else {
                    String::new()
                };
                set_text(&mut changes, at(room::NAMES), text);
                set_script(&mut changes, at(room::READY), HIDE, 0.0);
            }
        }
        // The name's script runs its bar's; `D1_` to `D4_` colour a name by
        // its ping in the online service's ranked games alone (`0x7F44BC`).
        let lit = if focused { HIGHLIGHT } else { UNHIGHLIGHT };
        set_script(&mut changes, at(room::NAMES), lit, 0.0);
        set_script(&mut changes, at(room::BARS), lit, 0.0);
        set_script(&mut changes, at(room::STATUS), HIDE, 0.0);
    }
    // The focused player's details: blank off a player's row (`0x4BBA20`),
    // the challenge "--" on one's own.
    let focused = row.checked_sub(1).and_then(|slot| view.players.get(slot));
    let circles = match focused {
        Some(player) => ping_circles(player.ping_ms),
        None => [feng_hash("Off"); 3],
    };
    for (n, script) in circles.into_iter().enumerate() {
        set_script(&mut changes, room::CIRCLES + n as u32, script, 0.0);
    }
    match focused {
        Some(player) => {
            let car = if player.car.is_empty() {
                NO_DETAIL.to_string()
            } else {
                player.car.clone()
            };
            set_text(&mut changes, room::CAR, car);
            set_text(
                &mut changes,
                room::CHALLENGE,
                player
                    .challenge
                    .and_then(challenge_label)
                    .and_then(|key| strings.get(key))
                    .map_or_else(|| NO_DETAIL.to_string(), str::to_string),
            );
            set_text(
                &mut changes,
                room::RANK,
                word(strings, text::NOT_APPLICABLE),
            );
        }
        None => {
            for object in [room::CAR, room::CHALLENGE, room::RANK] {
                set_text(&mut changes, object, String::new());
            }
        }
    }
    // The countdown (`0x4E4A30`): its number from 10 down to 2, blank
    // below it, flashing each step.
    let countdown = changes.by_hash.entry(room::COUNTDOWN).or_default();
    match view.countdown() {
        Some(n) => {
            countdown.hidden = Some(false);
            countdown.text = Some(if n >= 2 {
                printf(strings.resolve(text::COUNTDOWN), &[Arg::Int(i64::from(n))])
            } else {
                String::new()
            });
            countdown.script = Some((FLASH, pulse));
        }
        None => countdown.hidden = Some(true),
    }
    changes
}

/// A player menu's changes (`UI_OLGameRoom_host.fng` or `_client.fng`):
/// its rows' labels, the rows past them blank, the focused one lit.
pub fn menu_changes(host: bool, rows: &[MenuRow], focus: usize, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    let (texts, bars) = if host {
        (room::HOST_ROWS, room::HOST_BARS)
    } else {
        (room::CLIENT_ROWS, room::CLIENT_BARS)
    };
    for slot in 0..room::MENU_ROWS {
        let lit = if slot == focus && slot < rows.len() {
            HIGHLIGHT
        } else {
            UNHIGHLIGHT
        };
        // The text's script runs its bar's.
        set_script(&mut changes, bars + slot as u32, lit, 0.0);
        let change = changes.by_hash.entry(texts + slot as u32).or_default();
        change.text = Some(
            rows.get(slot)
                .map(|row| word(strings, row.label()))
                .unwrap_or_default(),
        );
        change.script = Some((lit, 0.0));
    }
    changes
}

// ------------------------------------------------------ The front end's

/// What the front end asks of `main.rs` (taken with its requests).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The lobby opened, or Refresh (`0x4BB3F0`): the server's games.
    Games,
    /// Join this game ([`LobbyGame::id`]), with the password typed for a
    /// locked one (`0x4F1620`); answered by [`Event::InRoom`] or
    /// [`Event::Refused`].
    Join { game: u16, password: Option<String> },
    /// Create Game's car chosen: host the game (`0x58D340`); answered by
    /// [`Event::InRoom`] or [`Event::Refused`] with
    /// [`text::CREATE_FAILED`].
    Create(GameSetup),
    /// The client's Ready or Cancel Ready (`0x4D1BD0`: `0x58AD20(1)`,
    /// `0x58D940`).
    Ready(bool),
    /// The host's Start Race (`0x58AD20(1)`, `0x4BB6E0`), or the countdown
    /// run out.
    Start,
    /// The host's Kick Player on a slot of [`RoomView::players`].
    Kick(usize),
    /// Out of the room (`0x58F740(0)`); the host's ends the game.
    LeaveRoom,
    /// Select Car's car for the games joined (`UI_OLCarSelect.fng`).
    Car(String),
    /// A chat line typed: to the room, or a private line to a slot of
    /// [`RoomView::players`].
    Chat { to: Option<usize>, text: String },
}

/// What the session tells the front end (`Menu::lan_event`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    /// On a LAN server (joined, or hosting it): LAN Main.
    Connected { hosting: bool },
    /// In a game's room, joined or created.
    InRoom,
    /// A join or a create refused, by its message's key ([`text`]'s
    /// `CANNOT_JOIN`, `GAME_FULL`, `ALREADY_STARTED`, `WRONG_PASSWORD`,
    /// `CREATE_FAILED`, `CANNOT_START_*`): its message, then the lobby.
    Refused(u32),
    /// Out of the room by the session (`KICKED`, `HOST_QUIT`): its
    /// message, then LAN Main.
    RoomClosed(u32),
    /// The LAN server gone (`SERVER_LOST`): its message, then the list.
    ServerLost,
    /// A chat line in the room.
    Chat(ChatLine),
}

/// A dialog's buttons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Buttons {
    /// None: a wait the session ends ("Joining game...").
    Wait,
    Ok,
    /// A wait that can be given up (`0x49EF50`'s, `CANCEL`).
    Cancel,
    YesNo,
}

/// Where a dialog's OK or Yes goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Then {
    Stay,
    /// Out of the room to LAN Main ([`Ask::LeaveRoom`]).
    LeaveRoom,
    /// Off the LAN server, to the server list.
    ExitLan,
    Main,
    Lobby,
    Servers,
    /// View Car's wait for the car given up: the room.
    StopViewing,
    /// The connection warning's Yes: this game joined ([`LobbyGame::id`]).
    Join(u16),
}

/// A dialog over a LAN screen, on `GenericDialog_SMALL.fng`; the
/// connection warning's on `GenericDialog_LARGE.fng`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dialog {
    pub text: u32,
    /// `%s`'s text, the game's name or a player's.
    pub arg: Option<String>,
    pub buttons: Buttons,
    /// 0 Yes, 1 No.
    pub focus: usize,
    pub then: Then,
}

impl Dialog {
    pub fn ok(text: u32, then: Then) -> Dialog {
        Dialog {
            text,
            arg: None,
            buttons: Buttons::Ok,
            focus: 0,
            then,
        }
    }

    pub fn wait(text: u32, arg: Option<String>) -> Dialog {
        Dialog {
            text,
            arg,
            buttons: Buttons::Wait,
            focus: 0,
            then: Then::Stay,
        }
    }

    pub fn question(text: u32, then: Then) -> Dialog {
        Dialog {
            text,
            arg: None,
            buttons: Buttons::YesNo,
            focus: 1,
            then,
        }
    }

    /// Drawn on `GenericDialog_LARGE.fng` by name (`0x4F1620`).
    pub fn large(&self) -> bool {
        matches!(self.then, Then::Join(_))
    }

    /// The text as drawn, `%s` filled.
    pub fn body(&self, strings: &Strings) -> String {
        let format = strings.resolve(self.text);
        match &self.arg {
            Some(arg) => printf(format, &[Arg::Text(arg.clone())]),
            None => format.to_string(),
        }
    }

    /// A press on it: what it answers, OK or Yes `Some(true)`, No or BACK
    /// `Some(false)`, a move `None`. A wait takes nothing.
    pub fn input(&mut self, input: Input) -> Option<bool> {
        match (self.buttons, input) {
            (Buttons::Wait, _) => None,
            (Buttons::Ok | Buttons::Cancel, Input::Accept | Input::Back) => Some(true),
            (Buttons::YesNo, Input::Left | Input::Right | Input::Up | Input::Down) => {
                self.focus = 1 - self.focus.min(1);
                None
            }
            (Buttons::YesNo, Input::Accept) => Some(self.focus == 0),
            (Buttons::YesNo, Input::Back) => Some(false),
            _ => None,
        }
    }
}

/// What the system keyboard is typing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Typing {
    /// A locked game's password (`UI_OLPassword.fng`), the game's
    /// [`LobbyGame::id`].
    Join(u16),
    /// Create Game's "Enter password" and "Confirm password".
    Password,
    Confirm,
    /// "Chat Here" (`0x555F80` on `0x759898CB`, "Chat"), and Send Private
    /// Message to a slot of [`RoomView::players`].
    Chat,
    Private(usize),
}

impl Typing {
    /// The keyboard's title: `ENTER_PASSWORD` (`UI_OLPassword`'s entry) or
    /// the row's name.
    pub fn title(self) -> u32 {
        match self {
            Typing::Join(_) => 0x332C_0B6F,
            Typing::Password => OptionRow::EnterPassword.label(),
            Typing::Confirm => OptionRow::ConfirmPassword.label(),
            Typing::Chat => 0x53F9_FD5C,
            Typing::Private(_) => MenuRow::Message.label(),
        }
    }
}

/// Which Quick Race screens are Create Game's or Select Car's.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Flow {
    #[default]
    None,
    /// Create Game: modes, tracks, the online options, the car, the room.
    Create,
    /// LAN Main's Select Car: the car screen alone.
    SelectCar,
}

/// What a player menu opened over the room (`0x4E4A30`'s results 2 and 3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewing {
    /// View Track Map: `UI_OL_ViewTrack.fng` (`0x4F26F0`).
    Track,
    /// View Car: `UI_OL_ViewCar.fng` (`0x49EF50`) on this session slot's
    /// car, "Retrieving car information ..." before it until it comes.
    Car(u8),
}

/// The LAN screens' state in the front end, and the views `main.rs` fills.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Front {
    pub lobby: LobbyView,
    pub order: Order,
    pub room: RoomView,
    /// Hosting the LAN server (its BACK question's words).
    pub hosting: bool,
    pub main_row: usize,
    pub lobby_row: usize,
    pub lobby_button: usize,
    pub room_row: usize,
    /// A player menu over the room: the player's slot and its row.
    pub room_menu: Option<(usize, usize)>,
    /// The view a player menu opened, or waits for a car to open.
    pub viewing: Option<Viewing>,
    pub options: GameOptions,
    /// Create Game's options page's rows, or the filter's, and the one on.
    pub option_rows: Vec<Admitted>,
    pub option: usize,
    pub flow: Flow,
    /// The car Select Car chose, a handle.
    pub car: Option<String>,
    pub dialog: Option<Dialog>,
    pub typing: Option<Typing>,
    /// LAN Main's Options open (its BACK comes back here).
    pub in_options: bool,
    /// The room's chat.
    pub chat: Chat,
}

/// A round trip past this is a bad connection (`0x4F1620`, `0xAF`).
const BAD_PING_MS: u32 = 175;

/// A lobby press's outcome for the front end to carry out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LobbyStep {
    Create,
    /// A locked game ([`LobbyGame::id`]): its password first.
    Password(u16),
    /// The filter's page.
    Filter,
    Back,
}

impl Front {
    /// A press on the lobby (`0x4FCDA0`): UP and DOWN the games, LEFT and
    /// RIGHT the buttons, held at the ends; ACCEPT the focused button;
    /// BACK to LAN Main (`0x50D180(5)`, `UI_OLMain.fng`). Ours: L and R
    /// the column sorted by, SQUARE its other direction (the PC's mouse on
    /// the columns' heads). `warn` is LAN Options' Bad Game Connection
    /// Warning.
    pub fn lobby_input(
        &mut self,
        input: Input,
        warn: bool,
        asks: &mut Option<Ask>,
    ) -> Option<LobbyStep> {
        let games = self.lobby.games.len();
        match input {
            Input::Up => self.lobby_row = self.lobby_row.saturating_sub(1),
            Input::Down => self.lobby_row = (self.lobby_row + 1).min(games.saturating_sub(1)),
            Input::Left => self.lobby_button = self.lobby_button.saturating_sub(1),
            Input::Right => self.lobby_button = (self.lobby_button + 1).min(3),
            Input::Accept => match LOBBY_BUTTONS[self.lobby_button.min(3)] {
                LobbyButton::CreateGame => return Some(LobbyStep::Create),
                LobbyButton::JoinGame => {
                    let game = self.lobby.games.get(self.lobby_row)?;
                    // The warning first (`0x4F1620`), No the one lit.
                    let bad = match game.ping_ms {
                        None => Some(text::UNKNOWN_CONNECTION),
                        Some(ms) if ms > BAD_PING_MS => Some(text::BAD_CONNECTION),
                        Some(_) => None,
                    };
                    if let Some(words) = bad.filter(|_| warn) {
                        self.dialog = Some(Dialog::question(words, Then::Join(game.id)));
                        return None;
                    }
                    return self.join_step(game.id, asks);
                }
                LobbyButton::Refresh => *asks = Some(Ask::Games),
                LobbyButton::Filter => return Some(LobbyStep::Filter),
            },
            Input::Previous | Input::Next => self.order.step(input == Input::Next),
            Input::Reset => self.order.press(self.order.by),
            Input::Back => return Some(LobbyStep::Back),
            Input::Head(column) => {
                if let Some(&column) = COLUMNS.get(usize::from(column)) {
                    self.order.press(column);
                }
            }
            Input::Quit => {}
        }
        None
    }

    /// A join gone on with: the password's page for a locked game, else
    /// the join. A game gone from the list since is asked for, and refused
    /// by the server.
    pub fn join_step(&mut self, game: u16, asks: &mut Option<Ask>) -> Option<LobbyStep> {
        if self.listed(game).is_some_and(|game| game.password) {
            return Some(LobbyStep::Password(game));
        }
        self.join(game, None, asks);
        None
    }

    fn listed(&self, game: u16) -> Option<&LobbyGame> {
        self.lobby.games.iter().find(|listed| listed.id == game)
    }

    /// A join asked: "Joining game '%s'..." until the session answers. The
    /// game's mode, collisions and Race Breaker become this player's
    /// settings, as the original's join writes them (`0x58B070`).
    pub fn join(&mut self, game: u16, password: Option<String>, asks: &mut Option<Ask>) {
        let listed = self.listed(game).cloned();
        if let Some(listed) = &listed {
            self.options.kind = listed.kind;
            self.options.collisions = listed.collisions;
            self.options.race_breaker = listed.race_breaker;
        }
        self.dialog = Some(Dialog::wait(text::JOINING, listed.map(|game| game.name)));
        *asks = Some(Ask::Join { game, password });
    }

    /// The server's games as the session has them now: the ones this
    /// player's settings admit, their car of class `own`, in the order
    /// chosen, the row staying on its game: by its id, since two hosts may
    /// have one name, else by its name (`0x4D1380`), a game made again.
    pub fn set_lobby(
        &mut self,
        mut view: LobbyView,
        own: Option<u8>,
        course: &dyn Fn(u16) -> String,
    ) {
        let own = own.unwrap_or(UNRATED_CLASS);
        let options = &self.options;
        view.games.retain(|game| options.admits(game, own));
        self.order.sort(&mut view.games, course);
        let on = self.lobby.games.get(self.lobby_row);
        let kept = on.and_then(|on| {
            let games = &view.games;
            games
                .iter()
                .position(|game| game.id == on.id)
                .or_else(|| games.iter().position(|game| game.name == on.name))
        });
        self.lobby_row = kept
            .unwrap_or(self.lobby_row)
            .min(view.games.len().saturating_sub(1));
        self.lobby = view;
    }

    /// The filter's page opened (`0x4D4560`).
    pub fn open_filters(&mut self) {
        self.option_rows = filter_rows(&mut self.options);
        self.option = step_option(&self.option_rows, 0, None);
    }

    /// The room's rows: the button, the players, then "Chat Here".
    pub fn room_rows(&self) -> usize {
        2 + self.room.players.len()
    }

    /// A press in the room (`0x4E4A30`, `0x4D1BD0`): UP and DOWN the rows,
    /// ACCEPT the button or a player's menu, L and R the chat a line back
    /// and on (`PAD_LTRIGGER`, `PAD_RTRIGGER`), BACK the leave question.
    pub fn room_input(&mut self, input: Input, asks: &mut Option<Ask>) {
        if let Some((slot, row)) = self.room_menu {
            let rows = menu_rows(self.room.host, self.room.kind, slot == self.room.me);
            match input {
                Input::Up => self.room_menu = Some((slot, row.saturating_sub(1))),
                Input::Down => {
                    self.room_menu = Some((slot, (row + 1).min(rows.len().saturating_sub(1))))
                }
                Input::Accept => {
                    if rows.get(row) == Some(&MenuRow::Kick) && slot != self.room.me {
                        let name = self.room.players.get(slot).map(|p| p.name.clone());
                        self.dialog = Some(Dialog {
                            text: text::KICKING,
                            arg: name,
                            buttons: Buttons::Ok,
                            focus: 0,
                            then: Then::Stay,
                        });
                        *asks = Some(Ask::Kick(slot));
                        self.room_menu = None;
                    }
                    if rows.get(row) == Some(&MenuRow::Message) && slot != self.room.me {
                        self.typing = Some(Typing::Private(slot));
                        self.room_menu = None;
                    }
                    if rows.get(row) == Some(&MenuRow::ViewTrack) {
                        self.viewing = Some(Viewing::Track);
                        self.room_menu = None;
                    }
                    if rows.get(row) == Some(&MenuRow::ViewCar) {
                        if let Some(player) = self.room.players.get(slot) {
                            self.viewing = Some(Viewing::Car(player.slot));
                            if player.look.is_none() {
                                self.dialog = Some(Dialog {
                                    text: text::RETRIEVING_CAR,
                                    arg: None,
                                    buttons: Buttons::Cancel,
                                    focus: 0,
                                    then: Then::StopViewing,
                                });
                            }
                        }
                        self.room_menu = None;
                    }
                }
                Input::Back => self.room_menu = None,
                _ => {}
            }
            return;
        }
        match input {
            Input::Up => self.room_row = self.room_row.saturating_sub(1),
            Input::Down => {
                self.room_row = (self.room_row + 1).min(self.room_rows().saturating_sub(1))
            }
            Input::Previous => self.chat.scroll(true),
            Input::Next => self.chat.scroll(false),
            Input::Accept if self.room_row == 0 => {
                if self.room.host {
                    if self.room.can_start() && self.room.countdown_ms.is_none() {
                        *asks = Some(Ask::Start);
                    }
                } else {
                    let ready = self.room.players.get(self.room.me).is_some_and(|p| p.ready);
                    *asks = Some(Ask::Ready(!ready));
                }
            }
            Input::Accept if self.room_row == self.room.players.len() + 1 => {
                self.typing = Some(Typing::Chat);
            }
            Input::Accept => {
                if self.room.players.get(self.room_row - 1).is_some() {
                    self.room_menu = Some((self.room_row - 1, 0));
                }
            }
            Input::Back => {
                self.dialog = Some(Dialog::question(
                    if self.room.host {
                        text::SESSION_END
                    } else {
                        text::EXIT_ROOM
                    },
                    Then::LeaveRoom,
                ))
            }
            _ => {}
        }
    }

    /// The player whose car View Car shows, once the car has come.
    pub fn viewed(&self) -> Option<(&RoomPlayer, &CarLook)> {
        let Some(Viewing::Car(slot)) = self.viewing else {
            return None;
        };
        let player = self.room.players.iter().find(|p| p.slot == slot)?;
        Some((player, player.look.as_ref()?))
    }

    /// The room as the session has it now. A player menu and a private
    /// line being typed stay their player's as others come and go, and
    /// close with it (ours: the menu held a place in the list, and a kick
    /// or a message went to whoever stood there); a view closes when its
    /// player leaves, and when the countdown or the start begins, so the
    /// room shows them (ours).
    pub fn set_room(&mut self, view: RoomView) {
        let began = (view.countdown_ms.is_some() && self.room.countdown_ms.is_none())
            || view.starting_ms.is_some();
        let old = std::mem::replace(&mut self.room, view);
        let place = |at: usize| {
            let slot = old.players.get(at)?.slot;
            self.room.players.iter().position(|p| p.slot == slot)
        };
        if let Some((at, row)) = self.room_menu {
            self.room_menu = place(at).map(|at| (at, row));
        }
        if let Some(Typing::Private(at)) = self.typing {
            // Past the last row: a line typed to no one is not sent.
            self.typing = Some(Typing::Private(place(at).unwrap_or(usize::MAX)));
        }
        let gone = match self.viewing {
            Some(Viewing::Car(slot)) => !self.room.players.iter().any(|p| p.slot == slot),
            _ => false,
        };
        // The highlight stays on its row: the same player's, or "Chat Here"
        // as the players above it come and go.
        self.room_row = match self.room_row {
            0 => 0,
            row if row > old.players.len() => self.room.players.len() + 1,
            row => place(row - 1).map_or(row.min(self.room.players.len()), |at| at + 1),
        };
        if gone || began {
            self.viewing = None;
        }
        let retrieving = self
            .dialog
            .as_ref()
            .is_some_and(|dialog| dialog.then == Then::StopViewing);
        if retrieving && (self.viewing.is_none() || self.viewed().is_some()) {
            self.dialog = None;
        }
    }

    /// The keyboard's text for Create Game's password rows, at most
    /// [`PASSWORD_MAX`] characters.
    pub fn typed(&mut self, typing: Typing, text: &str) {
        let text: String = text.chars().take(PASSWORD_MAX).collect();
        match typing {
            Typing::Password => self.options.password = text,
            Typing::Confirm => self.options.confirm = text,
            Typing::Join(_) | Typing::Chat | Typing::Private(_) => {}
        }
    }
}

/// View Car's changes (`0x4F2600`, `0x4A23F0`): the title the player's
/// name (`0x7F4500`; the label set after it, "Opponent Ride", is in no
/// language file and leaves it), and the car's three bars (`0x4A22A0`,
/// `0x4A2370`). The logos are the car screen's.
pub fn view_car_changes(package: &Package, player: &RoomPlayer, look: &CarLook) -> Changes {
    let mut changes = Changes::default();
    set_text(
        &mut changes,
        crate::quick_race::HEADER_TEXT,
        player.name.clone(),
    );
    for (bar, value) in crate::feng::PACKAGE_BARS.iter().zip(look.bars) {
        crate::feng::stat_bar(&mut changes, package, bar, value, value);
    }
    changes
}

// ------------------------------------------------------------- Pre-race

/// A player's status on the pre-race page (`0x4A0250` the host's view,
/// `0x4A02D0` a client's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Status {
    Ready,
    Loading,
    #[default]
    Waiting,
    Disconnected,
}

impl Status {
    pub fn label(self) -> u32 {
        match self {
            Status::Ready => text::STATUS_READY,
            Status::Loading => text::STATUS_LOADING,
            Status::Waiting => text::STATUS_WAITING,
            Status::Disconnected => text::STATUS_DISCONNECTED,
        }
    }
}

/// One row of `UI_OLPreRaceStart.fng` (`0x4BC300`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreRacePlayer {
    pub name: String,
    /// The car's `CAR_NAME_%s` text.
    pub car: String,
    pub status: Status,
}

/// The pre-race page (`0x4BC300`, `0x4A0360`): each player's name, car and
/// status in rows 1 to 6, the rest blank, the ranks blank.
pub fn pre_race_changes(players: &[PreRacePlayer], strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    for n in 1..=ROOM_SLOTS {
        let player = players.get(n - 1);
        changes.object(&format!("Player_Data_{n}")).text =
            Some(player.map(|p| p.name.clone()).unwrap_or_default());
        changes.object(&format!("Car_Data_{n}")).text =
            Some(player.map(|p| p.car.clone()).unwrap_or_default());
        changes.object(&format!("Time_Data_{n}")).text = Some(
            player
                .map(|p| word(strings, p.status.label()))
                .unwrap_or_default(),
        );
        changes.object(&format!("Ranking_Data_{n}")).text = Some(String::new());
    }
    changes
}

// -------------------------------------------------------------- Results

/// The results page's online line (`0x4E9210`, on `OL_COUNTDOWN_TIMER`,
/// I: the object the offline branch hides, `0x4E9640`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ResultsLine {
    #[default]
    None,
    /// A queued message, shown for its time.
    Message(String),
    /// "Starting next race in %d seconds".
    NextRace(u32),
    /// "Waiting %d seconds for results".
    WaitingResults(u32),
    /// "Waiting for final server results".
    WaitingFinal,
}

/// What `main.rs` gives the online results.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResultsView {
    /// The host, who may restart (`0x5FE500`).
    pub host: bool,
    /// Outrun's results go on to its next round (`0x850088` 8).
    pub outrun: bool,
    pub line: ResultsLine,
    /// The host's restart asked of this client (`0x4E97E0`'s dialog).
    pub restart_asked: bool,
}

/// What the results ask.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResultsAsk {
    /// ACCEPT: Outrun's Next, else Quit Race (`0x4E9640`'s `NEXT`).
    Next,
    Quit,
    /// The host's BUTTON1, Restart.
    Restart,
    /// A client's answer to the host's restart: OK or Cancel.
    RestartAnswer(bool),
}

/// The online parts over `race_results::results_changes`: `NEXT`'s words,
/// the host's Restart on `GROUP_BUTTON1` (shown) or none (hidden), and the
/// line.
pub fn results_changes(view: &ResultsView, strings: &Strings) -> Changes {
    let mut changes = Changes::default();
    changes.object("NEXT").text = strings
        .get(if view.outrun {
            text::NEXT
        } else {
            text::QUIT_RACE
        })
        .map(str::to_string);
    if view.host {
        changes.object("RESTART").text = strings.get(text::RESTART).map(str::to_string);
        changes.object("GROUP_BUTTON1").script = Some((SHOW, 0.0));
    } else {
        changes.object("GROUP_BUTTON1").script = Some((HIDE, 0.0));
    }
    let line = match &view.line {
        ResultsLine::None => None,
        ResultsLine::Message(text) => Some(text.clone()),
        ResultsLine::NextRace(s) => Some(printf(
            strings.resolve(text::NEXT_RACE_IN),
            &[Arg::Int(i64::from(*s))],
        )),
        ResultsLine::WaitingResults(s) => Some(printf(
            strings.resolve(text::WAITING_RESULTS),
            &[Arg::Int(i64::from(*s))],
        )),
        ResultsLine::WaitingFinal => Some(strings.resolve(text::WAITING_FINAL).to_string()),
    };
    let timer = changes.object("OL_COUNTDOWN_TIMER");
    match line {
        Some(text) => {
            timer.text = Some(text);
            timer.script = Some((SHOW, 0.0));
        }
        None => timer.script = Some((HIDE, 0.0)),
    }
    changes
}

/// A press on the online results.
pub fn results_input(view: &ResultsView, input: Input) -> Option<ResultsAsk> {
    if view.restart_asked {
        return match input {
            Input::Accept => Some(ResultsAsk::RestartAnswer(true)),
            Input::Back => Some(ResultsAsk::RestartAnswer(false)),
            _ => None,
        };
    }
    match input {
        Input::Accept if view.outrun => Some(ResultsAsk::Next),
        Input::Accept => Some(ResultsAsk::Quit),
        Input::Reset if view.host => Some(ResultsAsk::Restart),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(name: &str, password: bool) -> LobbyGame {
        LobbyGame {
            name: name.into(),
            kind: kind::CIRCUIT,
            track: 4021,
            players: 2,
            max_players: 4,
            ping_ms: Some(12),
            password,
            collisions: true,
            race_breaker: true,
            ..LobbyGame::default()
        }
    }

    /// "Chat Here" is the room's last row and opens the chat's keyboard;
    /// a player's menu offers Send Private Message on others' rows only,
    /// and the kept lines stop at [`CHAT_KEPT`].
    #[test]
    fn the_room_s_chat_row_and_private_messages() {
        let mut front = Front {
            room: RoomView {
                host: false,
                players: vec![
                    RoomPlayer {
                        name: "Host".into(),
                        ..RoomPlayer::default()
                    },
                    RoomPlayer {
                        name: "Vita 3".into(),
                        ..RoomPlayer::default()
                    },
                ],
                me: 1,
                kind: kind::CIRCUIT,
                ..RoomView::default()
            },
            ..Front::default()
        };
        let mut asks = None;
        for _ in 0..5 {
            front.room_input(Input::Down, &mut asks);
        }
        assert_eq!(front.room_row, 3);
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(front.typing, Some(Typing::Chat));
        assert_eq!(asks, None);
        front.typing = None;
        assert!(!menu_rows(false, kind::CIRCUIT, true).contains(&MenuRow::Message));
        assert!(!menu_rows(true, kind::CIRCUIT, true).contains(&MenuRow::Kick));
        front.room_row = 1;
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(front.room_menu, Some((0, 0)));
        front.room_input(Input::Down, &mut asks);
        front.room_input(Input::Down, &mut asks);
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(front.typing, Some(Typing::Private(0)));
        assert_eq!(front.room_menu, None);
    }

    fn said(name: &str, text: &str) -> ChatLine {
        ChatLine {
            name: name.into(),
            text: text.into(),
            private: false,
            sent: false,
        }
    }

    /// The chat's box: four lines, L back and R on, held at both ends; a
    /// box scrolled back stays where it is when a line comes, one at the
    /// end follows it; the oldest lines dropped past 4 KiB.
    #[test]
    fn the_chat_scrolls_and_keeps_its_place() {
        let strings = Strings::default();
        let width = |text: &str| text.chars().count() as f32;
        let mut front = Front::default();
        let mut asks = None;
        front.chat.heard(said("PC", "0"));
        front.chat.lay(&strings, 100.0, &width);
        front.room_input(Input::Previous, &mut asks);
        assert_eq!(front.chat.text(), "PC> 0");
        for n in 1..7 {
            front.chat.heard(said("PC", &n.to_string()));
        }
        front.chat.lay(&strings, 100.0, &width);
        assert_eq!(front.chat.text(), "PC> 3\nPC> 4\nPC> 5\nPC> 6");
        front.room_input(Input::Previous, &mut asks);
        assert_eq!(front.chat.text(), "PC> 2\nPC> 3\nPC> 4\nPC> 5");
        front.chat.heard(said("PC", "7"));
        front.chat.lay(&strings, 100.0, &width);
        assert_eq!(front.chat.text(), "PC> 2\nPC> 3\nPC> 4\nPC> 5");
        for _ in 0..9 {
            front.room_input(Input::Previous, &mut asks);
        }
        assert_eq!(front.chat.text(), "PC> 0\nPC> 1\nPC> 2\nPC> 3");
        for _ in 0..9 {
            front.room_input(Input::Next, &mut asks);
        }
        assert_eq!(front.chat.text(), "PC> 4\nPC> 5\nPC> 6\nPC> 7");
        front.chat.heard(said("PC", "8"));
        front.chat.lay(&strings, 100.0, &width);
        assert!(front.chat.text().ends_with("PC> 8"));
        for _ in 0..200 {
            front.chat.heard(said("PC", &"x".repeat(90)));
            front.chat.lay(&strings, 100.0, &width);
        }
        assert_eq!(front.chat.lines(), (CHAT_KEPT_BYTES - 1) / 95);
        front.chat.clear();
        assert_eq!(front.chat.text(), "");
    }

    /// The chat's cut: at the last space before the width, else at it.
    #[test]
    fn a_chat_line_is_cut_at_its_spaces() {
        let width = |text: &str| text.chars().count() as f32;
        assert_eq!(
            chat_wrap("one two three four", 10.0, &width),
            ["one two", "three", "four"]
        );
        assert_eq!(
            chat_wrap("abcdefghijklmnop", 10.0, &width),
            ["abcdefghi", "jklmnop"]
        );
        assert_eq!(chat_wrap("ééé", 1.0, &width), ["é", "é", "é"]);
        assert!(chat_wrap("", 10.0, &width).is_empty());
    }
    #[test]
    fn the_scripts_are_their_names() {
        for (id, name) in [
            (HIGHLIGHT, "Highlight"),
            (UNHIGHLIGHT, "UnHighlight"),
            (HIDE, "Hide"),
            (SHOW, "Show"),
            (PULSE, "Pulse"),
            (READY, "Ready"),
            (NOT_READY, "Not Ready"),
            (LOCKED, "Locked"),
            (UNLOCKED, "Unlocked"),
            (FLASH, "Flash"),
            (GREYED_OUT, "GreyedOut"),
        ] {
            assert_eq!(id, feng_hash(name), "{name}");
        }
        for n in 1..=15 {
            let at = n - 1;
            assert_eq!(
                numbered(lobby::ICONS.0, lobby::ICONS.1, at),
                feng_hash(&format!("U2_mini_icon_{n}"))
            );
            assert_eq!(
                numbered(lobby::LOCKS.0, lobby::LOCKS.1, at),
                feng_hash(&format!("Lock_Icon_{n}"))
            );
            assert_eq!(
                numbered(lobby::BARS.0, lobby::BARS.1, at),
                feng_hash(&format!("High_Light_{n}"))
            );
        }
        for n in 1..=6 {
            let at = n as u32 - 1;
            assert_eq!(room::NAMES + at, feng_hash(&format!("Player_Name_{n}")));
            assert_eq!(room::READY + at, feng_hash(&format!("Ready_Indicator_{n}")));
            assert_eq!(room::STATUS + at, feng_hash(&format!("STATUS_{n}")));
        }
        for n in 1..=7 {
            let at = n as u32 - 1;
            assert_eq!(room::HOST_ROWS + at, feng_hash(&format!("Host_Option_{n}")));
            assert_eq!(
                room::CLIENT_ROWS + at,
                feng_hash(&format!("Client_Option_{n}"))
            );
        }
        assert_eq!(room::BUTTON, feng_hash("Option_Button_1"));
        for n in 1..=3 {
            assert_eq!(
                room::CIRCLES + n - 1,
                feng_hash(&format!("Ping_Circle_{n}"))
            );
        }
        let (good, fair) = (feng_hash("GoodConnection"), feng_hash("RegConnection"));
        let (bad, off) = (feng_hash("BadConnection"), feng_hash("Off"));
        assert_eq!(ping_circles(Some(50)), [good; 3]);
        assert_eq!(ping_circles(Some(51)), [fair, fair, off]);
        assert_eq!(ping_circles(Some(150)), [fair, fair, off]);
        assert_eq!(ping_circles(Some(151)), [bad, off, off]);
        assert_eq!(ping_circles(None), [feng_hash("Unknown"); 3]);
    }

    #[test]
    fn the_lobby_moves_joins_and_creates() {
        let mut front = Front::default();
        front.lobby.games = vec![
            game("Garage", false),
            LobbyGame {
                id: 9,
                ..game("Locked", true)
            },
        ];
        let mut asks = None;
        // Held at the ends, the buttons as the rows.
        front.lobby_input(Input::Up, true, &mut asks);
        front.lobby_input(Input::Left, true, &mut asks);
        assert_eq!((front.lobby_row, front.lobby_button), (0, 0));
        assert_eq!(
            front.lobby_input(Input::Accept, true, &mut asks),
            Some(LobbyStep::Create)
        );
        for _ in 0..5 {
            front.lobby_input(Input::Right, true, &mut asks);
        }
        assert_eq!(front.lobby_button, 3);
        // Filter opens its page; Refresh asks the games.
        assert_eq!(
            front.lobby_input(Input::Accept, true, &mut asks),
            Some(LobbyStep::Filter)
        );
        assert_eq!(asks, None);
        front.lobby_input(Input::Left, true, &mut asks);
        front.lobby_input(Input::Accept, true, &mut asks);
        assert_eq!(asks.take(), Some(Ask::Games));
        // Join: the open game at once, the locked one its password first.
        front.lobby_input(Input::Left, true, &mut asks);
        front.lobby_input(Input::Accept, true, &mut asks);
        assert_eq!(
            asks.take(),
            Some(Ask::Join {
                game: 0,
                password: None
            })
        );
        assert_eq!(
            front.dialog.as_ref().map(|d| d.buttons),
            Some(Buttons::Wait)
        );
        front.dialog = None;
        for _ in 0..3 {
            front.lobby_input(Input::Down, true, &mut asks);
        }
        assert_eq!(front.lobby_row, 1);
        assert_eq!(
            front.lobby_input(Input::Accept, true, &mut asks),
            Some(LobbyStep::Password(9))
        );
        assert_eq!(asks, None);
        assert_eq!(
            front.lobby_input(Input::Back, true, &mut asks),
            Some(LobbyStep::Back)
        );
    }

    /// The warning before a join (`0x4F1620`): over 175 ms or unmeasured,
    /// No the one lit, Yes on to the password or the join; none with the
    /// option off.
    #[test]
    fn a_slow_games_join_asks_first() {
        let ping = |ping_ms, password| LobbyGame {
            id: 4,
            ping_ms,
            ..game("Far", password)
        };
        let mut asks = None;
        for (listed, warn, words) in [
            (ping(Some(175), false), true, None),
            (ping(Some(176), false), true, Some(text::BAD_CONNECTION)),
            (ping(None, false), true, Some(text::UNKNOWN_CONNECTION)),
            (ping(None, false), false, None),
        ] {
            let mut front = Front {
                lobby_button: 1,
                ..Front::default()
            };
            front.lobby.games = vec![listed];
            assert_eq!(front.lobby_input(Input::Accept, warn, &mut asks), None);
            let dialog = front.dialog.clone().expect("a dialog");
            match words {
                Some(words) => {
                    assert_eq!((dialog.text, dialog.focus), (words, 1));
                    assert_eq!(dialog.then, Then::Join(4));
                    assert!(dialog.large());
                    assert_eq!(asks, None);
                    assert_eq!(front.join_step(4, &mut asks), None);
                }
                None => assert!(!dialog.large()),
            }
            assert_eq!(
                asks.take(),
                Some(Ask::Join {
                    game: 4,
                    password: None
                })
            );
            assert_eq!(front.dialog.unwrap().text, text::JOINING);
        }
        let mut front = Front::default();
        front.lobby.games = vec![ping(None, true)];
        assert_eq!(front.join_step(4, &mut asks), Some(LobbyStep::Password(4)));
        assert_eq!(asks, None);
    }

    /// The lobby lists by the settings it always has: its mode, collisions
    /// and Race Breaker, the host's class under Evenly Matched, and none
    /// racing; the row stays on its game.
    #[test]
    fn the_lobby_lists_what_the_filter_admits() {
        let mut front = Front::default();
        let view = || LobbyView {
            games: vec![
                game("Circuit", false),
                LobbyGame {
                    kind: kind::DRAG,
                    ..game("Drag", false)
                },
                LobbyGame {
                    collisions: false,
                    ..game("Ghosts", false)
                },
                LobbyGame {
                    race_breaker: false,
                    ..game("No Breaker", false)
                },
                LobbyGame {
                    started: true,
                    ..game("Racing", false)
                },
                LobbyGame {
                    class: Some(1),
                    ..game("Matched", false)
                },
                LobbyGame {
                    ping_ms: Some(40),
                    ..game("Second", false)
                },
            ],
            players_online: 9,
            games_created: 7,
        };
        let course = |_| String::new();
        let mut shown = |front: &mut Front, own| {
            front.set_lobby(view(), own, &course);
            assert_eq!(front.lobby.games_created, 7);
            let names = front.lobby.games.iter().map(|game| game.name.clone());
            names.collect::<Vec<String>>()
        };
        assert_eq!(shown(&mut front, Some(1)), ["Circuit", "Second"]);
        front.lobby_row = 1;
        // Sorted the other way, the row follows its game.
        front.order.press(Column::Connection);
        front.order.press(Column::Connection);
        assert_eq!(shown(&mut front, Some(1)), ["Second", "Circuit"]);
        assert_eq!(front.lobby_row, 0);
        front.options.any_class = false;
        assert_eq!(shown(&mut front, Some(1)), ["Matched"]);
        assert!(shown(&mut front, Some(0)).is_empty());
        assert!(shown(&mut front, None).is_empty());
        assert_eq!(front.lobby_row, 0);
        front.options = GameOptions {
            collisions: false,
            ..GameOptions::default()
        };
        assert_eq!(shown(&mut front, None), ["Ghosts"]);
        front.options = GameOptions {
            kind: kind::DRAG,
            ..GameOptions::default()
        };
        assert_eq!(shown(&mut front, None), ["Drag"]);
        // A join takes the game's settings (`0x58B070`).
        front.options.race_breaker = false;
        front.join(0, None, &mut None);
        assert!(front.options.race_breaker);
    }

    /// Two hosts of one name: the row stays on the second as the list is
    /// read again, and a game made again under a new id keeps it by name.
    #[test]
    fn the_lobbys_row_stays_on_its_game() {
        let view = |ids: &[(u16, &str)]| LobbyView {
            games: ids
                .iter()
                .map(|&(id, name)| LobbyGame {
                    id,
                    name: name.into(),
                    collisions: true,
                    race_breaker: true,
                    kind: GameOptions::default().kind,
                    ..LobbyGame::default()
                })
                .collect(),
            ..LobbyView::default()
        };
        let course = |_| String::new();
        let mut front = Front::default();
        front.set_lobby(view(&[(1, "Vita 5"), (2, "Vita 5")]), Some(0), &course);
        assert_eq!(front.lobby.games.len(), 2);
        front.lobby_row = 1;
        front.set_lobby(view(&[(1, "Vita 5"), (2, "Vita 5")]), Some(0), &course);
        assert_eq!(front.lobby.games[front.lobby_row].id, 2);
        front.set_lobby(view(&[(1, "Vita 7"), (3, "Vita 5")]), Some(0), &course);
        assert_eq!(front.lobby.games[front.lobby_row].id, 3);
    }

    /// The filter's page: four rows, the mode wrapping either way, Race
    /// Breaker No and greyed in a drift and Street X.
    #[test]
    fn the_filters_rows() {
        let mut front = Front::default();
        let mut settings = Settings::initial();
        front.open_filters();
        let rows: Vec<OptionRow> = front.option_rows.iter().map(|a| a.row).collect();
        assert_eq!(
            rows,
            [
                OptionRow::GameMode,
                OptionRow::Class,
                OptionRow::RaceBreaker,
                OptionRow::Collisions,
            ]
        );
        assert!(front.option_rows.iter().all(|a| a.enabled));
        assert_eq!(front.option, 0);
        let mut turn = |front: &mut Front, row, right| {
            edit(
                &mut settings,
                &mut front.options,
                &mut front.option_rows,
                row,
                right,
            );
        };
        let mut seen = vec![front.options.kind];
        for _ in 0..FILTER_MODES.len() {
            turn(&mut front, OptionRow::GameMode, true);
            seen.push(front.options.kind);
            let none = matches!(front.options.kind, kind::DRIFT | kind::STREET_X);
            assert_eq!(front.option_rows[2].enabled, !none);
            if none {
                assert!(!front.options.race_breaker);
            }
        }
        assert_eq!(seen[..7], FILTER_MODES);
        assert_eq!(seen[7], kind::CIRCUIT);
        turn(&mut front, OptionRow::GameMode, false);
        assert_eq!(front.options.kind, kind::OUTRUN);
        // Through the drift it was made No, and stays so.
        assert!(!front.options.race_breaker);
        turn(&mut front, OptionRow::RaceBreaker, true);
        turn(&mut front, OptionRow::Class, true);
        turn(&mut front, OptionRow::Collisions, true);
        assert!(front.options.race_breaker);
        assert!(!front.options.any_class && !front.options.collisions);
        // Outrun is kept, a mode the filter does not offer comes back a
        // circuit.
        front.open_filters();
        assert_eq!(front.options.kind, kind::OUTRUN);
        front.options.kind = kind::FREE_RUN;
        front.open_filters();
        assert_eq!(front.options.kind, kind::CIRCUIT);
    }

    /// The heads' order (`0x4FAA60`): each its own turn, up first; L and R
    /// along them, held at the ends; ties as the server sent them.
    #[test]
    fn the_lobbys_order() {
        let listed = |name: &str, players, track, ping_ms| LobbyGame {
            players,
            track,
            ping_ms,
            ..game(name, false)
        };
        let games = [
            listed("bravo", 3, 1, Some(90)),
            listed("Alpha", 1, 3, None),
            listed("Delta", 3, 2, Some(20)),
        ];
        let course = |track: u16| format!("Course {track}");
        let names = |order: &Order| -> String {
            let mut games = games.to_vec();
            order.sort(&mut games, &course);
            games.iter().map(|game| &game.name[..1]).collect()
        };
        let mut order = Order::default();
        assert_eq!(names(&order), "DbA");
        order.press(Column::Connection);
        assert_eq!(names(&order), "DbA");
        order.press(Column::Connection);
        assert_eq!(names(&order), "AbD");
        order.press(Column::Name);
        assert_eq!(names(&order), "AbD");
        order.press(Column::Racers);
        assert_eq!(names(&order), "AbD");
        order.press(Column::Racers);
        assert_eq!(names(&order), "bDA");
        order.press(Column::Type);
        assert_eq!(names(&order), "bAD");
        order.press(Column::Course);
        assert_eq!(names(&order), "bDA");
        // L and R: the Racers' head keeps its turn, the ends hold.
        order.step(false);
        assert_eq!((order.by, names(&order)), (Column::Racers, "bDA".into()));
        order.step(false);
        order.step(false);
        assert_eq!(order.by, Column::Name);
        for _ in 0..4 {
            order.step(true);
        }
        assert_eq!(
            (order.by, names(&order)),
            (Column::Connection, "AbD".into())
        );
        let mut front = Front::default();
        front.lobby_input(Input::Previous, true, &mut None);
        assert_eq!(front.order.by, Column::Course);
        front.lobby_input(Input::Reset, true, &mut None);
        assert_eq!(front.order.turned[Column::Course as usize], Some(false));
        // A head tapped, by its number.
        for (at, column) in COLUMNS.into_iter().enumerate() {
            assert_eq!(column as usize, at);
            let mut front = Front::default();
            front.lobby_input(Input::Head(at as u8), true, &mut None);
            assert_eq!(
                (front.order.by, front.order.turned[at]),
                (column, Some(true))
            );
        }
    }

    #[test]
    fn the_online_rows_follow_the_mode() {
        let mut settings = Settings::initial();
        let mut options = GameOptions {
            passworded: true,
            race_breaker: true,
            ..GameOptions::default()
        };
        let reverse = TrackFacts {
            id: 4021,
            reverse: true,
            drift_type: 0,
        };
        let rows = option_rows(&mut settings, &mut options, reverse, true);
        let names: Vec<OptionRow> = rows.iter().map(|a| a.row).collect();
        assert_eq!(
            names,
            [
                OptionRow::Passworded,
                OptionRow::EnterPassword,
                OptionRow::ConfirmPassword,
                OptionRow::Direction,
                OptionRow::Laps,
                OptionRow::MaxPlayers,
                OptionRow::Collisions,
                OptionRow::Class,
                OptionRow::RaceBreaker,
            ]
        );
        // The build clears the password's flag and sets the most players.
        assert!(!options.passworded);
        assert_eq!((options.max_players, options.min_players), (4, 2));
        assert!(!rows[1].enabled && !rows[2].enabled);
        // A drift: no Race Breaker; a sprint, no laps; outrun, its two.
        settings.kind = kind::DRIFT;
        let rows = option_rows(&mut settings, &mut options, reverse, false);
        assert!(rows.iter().all(|a| a.row != OptionRow::RaceBreaker));
        assert!(rows.iter().all(|a| a.row != OptionRow::Direction));
        assert!(!options.race_breaker);
        settings.kind = kind::SPRINT;
        let rows = option_rows(&mut settings, &mut options, reverse, true);
        assert!(rows.iter().all(|a| a.row != OptionRow::Laps));
        assert_eq!(settings.current().laps, 1);
        settings.kind = kind::OUTRUN;
        let rows = option_rows(&mut settings, &mut options, reverse, true);
        assert_eq!(rows[3].row, OptionRow::OutrunPoints);
        assert_eq!(rows[4].row, OptionRow::OutrunTime);
        // U.R.L. six, a drag on 4402 three.
        settings.kind = kind::URL;
        option_rows(&mut settings, &mut options, reverse, true);
        assert_eq!(options.max_players, 6);
        settings.kind = kind::DRAG;
        settings.current_mut().track = THREE_LANE_DRAG;
        option_rows(&mut settings, &mut options, reverse, true);
        assert_eq!(options.max_players, 3);
    }

    #[test]
    fn the_online_rows_edit_as_the_original() {
        let mut settings = Settings::initial();
        let mut options = GameOptions::default();
        let track = TrackFacts {
            id: 4021,
            reverse: false,
            drift_type: 0,
        };
        let mut rows = option_rows(&mut settings, &mut options, track, true);
        // Players wrap between two and four.
        edit(
            &mut settings,
            &mut options,
            &mut rows,
            OptionRow::MaxPlayers,
            true,
        );
        assert_eq!(options.max_players, 2);
        edit(
            &mut settings,
            &mut options,
            &mut rows,
            OptionRow::MaxPlayers,
            false,
        );
        assert_eq!(options.max_players, 4);
        // The flag enables the password's rows.
        edit(
            &mut settings,
            &mut options,
            &mut rows,
            OptionRow::Passworded,
            true,
        );
        assert!(options.passworded && rows[1].enabled && rows[2].enabled);
        assert!(!options_ready(&options));
        let mut front = Front {
            options: options.clone(),
            ..Front::default()
        };
        front.typed(Typing::Password, "abcdefghijklmnop");
        front.typed(Typing::Confirm, "abcdefghijkl");
        assert_eq!(front.options.password.len(), PASSWORD_MAX);
        assert!(options_ready(&front.options));
        // The outrun's cycles wrap.
        edit(
            &mut settings,
            &mut options,
            &mut rows,
            OptionRow::OutrunPoints,
            false,
        );
        assert_eq!(options.outrun_points, 1);
        edit(
            &mut settings,
            &mut options,
            &mut rows,
            OptionRow::OutrunTime,
            false,
        );
        assert_eq!(options.outrun_time, 4);
        // The toggles flip.
        edit(
            &mut settings,
            &mut options,
            &mut rows,
            OptionRow::Class,
            true,
        );
        edit(
            &mut settings,
            &mut options,
            &mut rows,
            OptionRow::Collisions,
            true,
        );
        assert!(!options.any_class && !options.collisions);
    }

    #[test]
    fn the_room_readies_starts_kicks_and_leaves() {
        let player = |name: &str, ready: bool| RoomPlayer {
            name: name.into(),
            ready,
            ping_ms: Some(30),
            ..RoomPlayer::default()
        };
        let mut front = Front::default();
        front.room = RoomView {
            host: true,
            players: vec![player("Host", false), player("Guest", false)],
            max_players: 4,
            min_players: 2,
            ..RoomView::default()
        };
        let mut asks = None;
        // Start Race needs a ready client.
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(asks, None);
        front.room.players[1].ready = true;
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(asks.take(), Some(Ask::Start));
        // The guest's menu: Kick Player, the fourth row.
        front.room_input(Input::Down, &mut asks);
        front.room_input(Input::Down, &mut asks);
        assert_eq!(front.room_row, 2);
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(front.room_menu, Some((1, 0)));
        for _ in 0..5 {
            front.room_input(Input::Down, &mut asks);
        }
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(asks.take(), Some(Ask::Kick(1)));
        assert_eq!(front.room_menu, None);
        front.dialog = None;
        // BACK: the host's question.
        front.room_input(Input::Back, &mut asks);
        assert_eq!(
            front.dialog.as_ref().map(|d| d.text),
            Some(text::SESSION_END)
        );
        // A client's button: Ready, then Cancel Ready.
        front.dialog = None;
        front.room.host = false;
        front.room.me = 1;
        front.room.players[1].ready = false;
        front.room_row = 0;
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(asks.take(), Some(Ask::Ready(true)));
        front.room.players[1].ready = true;
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(asks.take(), Some(Ask::Ready(false)));
        // The countdown: 10 at its start, 2 its last number, then done.
        front.room.countdown_ms = Some(0);
        assert_eq!(front.room.countdown(), Some(10));
        front.room.countdown_ms = Some(8 * 1200);
        assert_eq!(front.room.countdown(), Some(2));
        assert!(!front.room.countdown_done());
        front.room.countdown_ms = Some(11 * 1200);
        assert!(front.room.countdown_done());
    }

    /// View Track Map and View Car over the room: the car's wait and its
    /// Cancel, the view once the car has come, and what closes them; a
    /// player menu and a private line keep their player as others leave.
    #[test]
    fn the_player_menu_opens_its_views() {
        let player = |slot: u8, come: bool| RoomPlayer {
            slot,
            name: format!("Player {slot}"),
            look: come.then(|| CarLook {
                model: "RX8".into(),
                bars: [0.5; 3],
            }),
            ..RoomPlayer::default()
        };
        let room = |players: Vec<RoomPlayer>| RoomView {
            players,
            kind: kind::CIRCUIT,
            ..RoomView::default()
        };
        let mut asks = None;
        let mut front = Front::default();
        front.set_room(room(vec![
            player(0, true),
            player(1, true),
            player(3, false),
        ]));
        // The third player's menu: View Track Map first, View Car under it.
        front.room_row = 3;
        front.room_input(Input::Accept, &mut asks);
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(
            (front.viewing, front.room_menu),
            (Some(Viewing::Track), None)
        );
        front.viewing = None;
        front.room_input(Input::Accept, &mut asks);
        assert_eq!(front.room_menu, Some((2, 0)));
        // The second player gone, the menu is still the third's.
        front.set_room(room(vec![player(0, true), player(3, false)]));
        assert_eq!(front.room_menu, Some((1, 0)));
        front.room_input(Input::Down, &mut asks);
        front.room_input(Input::Accept, &mut asks);
        // Its car not in yet: the wait, which Cancel gives up.
        assert_eq!(front.viewing, Some(Viewing::Car(3)));
        assert_eq!(front.viewed(), None);
        let wait = front.dialog.as_mut().expect("the wait");
        assert_eq!(
            (wait.text, wait.buttons, wait.then),
            (text::RETRIEVING_CAR, Buttons::Cancel, Then::StopViewing)
        );
        assert_eq!(wait.input(Input::Accept), Some(true));
        // In: the view, the wait gone.
        front.set_room(room(vec![player(0, true), player(3, true)]));
        assert_eq!(front.dialog, None);
        assert_eq!(front.viewed().map(|(p, _)| p.slot), Some(3));
        // The countdown shows the room again.
        let mut counting = front.room.clone();
        counting.countdown_ms = Some(0);
        front.set_room(counting.clone());
        assert_eq!(front.viewing, None);
        // Opened during it, it stays, until its player leaves.
        front.viewing = Some(Viewing::Car(3));
        front.typing = Some(Typing::Private(1));
        front.set_room(counting);
        assert_eq!(front.viewing, Some(Viewing::Car(3)));
        assert_eq!(front.typing, Some(Typing::Private(1)));
        front.room_menu = Some((1, 0));
        front.set_room(room(vec![player(0, true)]));
        assert_eq!((front.viewing, front.room_menu), (None, None));
        assert_eq!(front.typing, Some(Typing::Private(usize::MAX)));
        assert_eq!(asks, None);
    }

    #[test]
    fn a_dialog_answers() {
        let mut ok = Dialog::ok(text::GAME_FULL, Then::Lobby);
        assert_eq!(ok.input(Input::Left), None);
        assert_eq!(ok.input(Input::Accept), Some(true));
        let mut question = Dialog::question(text::EXIT_ROOM, Then::LeaveRoom);
        assert_eq!(question.input(Input::Accept), Some(false));
        question.input(Input::Left);
        assert_eq!(question.input(Input::Accept), Some(true));
        let mut wait = Dialog::wait(text::JOINING, Some("Garage".into()));
        assert_eq!(wait.input(Input::Accept), None);
    }

    #[test]
    fn the_results_ask_by_role() {
        let mut view = ResultsView::default();
        assert_eq!(results_input(&view, Input::Accept), Some(ResultsAsk::Quit));
        assert_eq!(results_input(&view, Input::Reset), None);
        view.host = true;
        view.outrun = true;
        assert_eq!(results_input(&view, Input::Accept), Some(ResultsAsk::Next));
        assert_eq!(
            results_input(&view, Input::Reset),
            Some(ResultsAsk::Restart)
        );
        view.restart_asked = true;
        assert_eq!(
            results_input(&view, Input::Back),
            Some(ResultsAsk::RestartAnswer(false))
        );
    }

    /// `fengprobe --args` files of the screens filled with sample views,
    /// for a look at them drawn: `LAN_RENDER_DIR=<dir> cargo test
    /// --release --bin pcdrive -- --ignored lan_screens::tests::render_args`,
    /// then `fengprobe <nfsu2> <bundle> <package> out.png --args <file>`.
    #[test]
    #[ignore]
    fn render_args() {
        use crate::feng::rest_check::fonts_and_strings;
        let (Ok(dir), Some((fonts, strings))) =
            (std::env::var("LAN_RENDER_DIR"), fonts_and_strings())
        else {
            return;
        };
        let names: Vec<(u32, String)> = [
            "Highlight",
            "UnHighlight",
            "Hide",
            "Show",
            "Pulse",
            "Ready",
            "Not Ready",
            "Locked",
            "Unlocked",
            "Flash",
            "GreyedOut",
            "Init",
            "INIT_PULSE",
            "Off",
            "Unknown",
            "GoodConnection",
            "RegConnection",
            "BadConnection",
            "Sort Up",
            "Sort Down",
        ]
        .into_iter()
        .map(str::to_string)
        .map(|name| (feng_hash(&name), name))
        .collect();
        let args = |changes: &Changes| -> String {
            let mut out = String::new();
            for (hash, change) in &changes.by_hash {
                if let Some(text) = &change.text {
                    out.push_str(&format!("--text {hash:08X}={}\n", text.replace('\n', " ")));
                }
                if let Some(hidden) = change.hidden {
                    let flag = if hidden { "--hide" } else { "--show" };
                    out.push_str(&format!("{flag} {hash:08X}\n"));
                }
                if let Some([x, y]) = change.position {
                    out.push_str(&format!("--pos {hash:08X}={x},{y}\n"));
                }
                if let Some([w, h]) = change.size {
                    out.push_str(&format!("--size {hash:08X}={w},{h}\n"));
                }
                if let Some([r, g, b, _]) = change.colour {
                    out.push_str(&format!("--tint {hash:08X}={r},{g},{b}\n"));
                }
                if let Some((script, ms)) = change.script {
                    let (_, name) = names
                        .iter()
                        .find(|(id, _)| *id == script)
                        .unwrap_or_else(|| panic!("{script:08X} named for fengprobe"));
                    out.push_str(&format!("--script {hash:08X}={name}@{ms}\n"));
                }
            }
            out
        };
        let label =
            |name: &str| -> Option<String> { Some(strings.resolve_label(name).to_string()) };
        let lobby = LobbyView {
            games: vec![
                game("Garage", false),
                LobbyGame {
                    kind: kind::DRAG,
                    track: 4402,
                    ping_ms: Some(140),
                    ..game("Night Drag", true)
                },
                LobbyGame {
                    kind: kind::OUTRUN,
                    ping_ms: None,
                    players: 1,
                    ..game("Outrun", false)
                },
            ],
            players_online: 5,
            games_created: 3,
        };
        let room = RoomView {
            host: true,
            players: vec![
                RoomPlayer {
                    name: "Garage".into(),
                    ready: true,
                    ping_ms: Some(10),
                    car: "350Z".into(),
                    challenge: Some(0),
                    ..RoomPlayer::default()
                },
                RoomPlayer {
                    name: "Visitor".into(),
                    ready: true,
                    ping_ms: Some(90),
                    car: "Skyline".into(),
                    challenge: Some(-1),
                    slot: 1,
                    look: Some(CarLook {
                        model: "SKYLINE".into(),
                        bars: [0.25, 0.5, 0.9],
                    }),
                },
            ],
            max_players: 4,
            min_players: 2,
            kind: kind::CIRCUIT,
            track: 4021,
            laps: 3,
            countdown_ms: Some(2_500),
            ..RoomView::default()
        };
        // The widest a lobby's row gets: names of sixteen characters, the
        // longest mode and track.
        let wide = "WWWWWWWWWWWWWWWW";
        let tracks = (1000..=4999u16).filter_map(|id| {
            let name = strings.label(&format!("TRACK_NAME_{id}"))?;
            Some((name.len(), id))
        });
        let longest = tracks.max().map_or(4021, |(_, id)| id);
        let long = LobbyView {
            games: (0..17)
                .map(|n| LobbyGame {
                    kind: [kind::CIRCUIT, kind::STREET_X, kind::URL, kind::OUTRUN][n % 4],
                    track: longest,
                    ping_ms: Some(1250),
                    players: 6,
                    max_players: 6,
                    ..game(wide, true)
                })
                .collect(),
            players_online: 102,
            games_created: 17,
        };
        let mut ready = room.clone();
        ready.host = false;
        ready.me = 1;
        ready.countdown_ms = None;
        ready.players[0].name = wide.into();
        ready.players[1].name = wide.into();
        let mut chat = Chat::default();
        for n in 0..6 {
            chat.heard(said("Visitor", &format!("good race {n}")));
        }
        chat.lay(&strings, CHAT_WIDTH, &|_| 0.0);
        let pre = [
            PreRacePlayer {
                name: "Garage".into(),
                car: "350Z".into(),
                status: Status::Ready,
            },
            PreRacePlayer {
                name: "Visitor".into(),
                car: "Skyline".into(),
                status: Status::Loading,
            },
        ];
        let results = ResultsView {
            host: true,
            line: ResultsLine::NextRace(8),
            ..ResultsView::default()
        };
        let mut order = Order::default();
        order.press(Column::Course);
        order.press(Column::Name);
        order.press(Column::Name);
        let mut main = Changes::default();
        main_title(&mut main, &strings);
        let view = crate::feng::rest_check::package("FRONTEND/FrontB.lzc", VIEW_CAR);
        let look = room.players[1].look.clone().expect("a look");
        let mut car = view_car_changes(&view.expect(VIEW_CAR), &room.players[1], &look);
        // The shop's preview bars are not on this screen.
        for bar in crate::feng::PACKAGE_BARS {
            car.by_hash.remove(&feng_hash(bar.preview));
        }
        let mut options = GameOptions {
            kind: kind::STREET_X,
            ..GameOptions::default()
        };
        let rows: Vec<crate::feng::ListRow> = filter_rows(&mut options)
            .iter()
            .map(|row| crate::feng::ListRow {
                name: strings.resolve(row.row.label()).to_string(),
                value: value_text(row.row, &Settings::initial(), &options, &strings),
                arrows: row.enabled,
                slider: None,
                ours: false,
                greyed: !row.enabled,
                value_colour: None,
                skip: false,
            })
            .collect();
        let page = crate::feng::rest_check::package("FRONTEND/FrontB.lzc", FILTERS);
        let page = page.expect(FILTERS);
        let filters = crate::feng::options_list(&page, &fonts, &rows, 0, 0, None, None, 600.0);
        for (file, changes) in [
            ("filters.args", filters),
            ("lan_main.args", main),
            ("view_car.args", car),
            (
                "lobby.args",
                lobby_changes(&lobby, &order, 1, 1, &strings, &label, 600.0),
            ),
            (
                "lobby_long.args",
                lobby_changes(&long, &order, 0, 0, &strings, &label, 600.0),
            ),
            (
                "room.args",
                room_changes(&room, 2, &strings, &label, 0.0, &Chat::default(), false),
            ),
            (
                "room_button.args",
                room_changes(&room, 0, &strings, &label, 0.0, &Chat::default(), false),
            ),
            (
                "room_chat.args",
                room_changes(&room, 3, &strings, &label, 0.0, &chat, false),
            ),
            (
                "room_ready.args",
                room_changes(&ready, 1, &strings, &label, 0.0, &chat, false),
            ),
            (
                "host_menu.args",
                menu_changes(true, &menu_rows(true, kind::CIRCUIT, false), 3, &strings),
            ),
            ("pre_race.args", pre_race_changes(&pre, &strings)),
            ("results.args", results_changes(&results, &strings)),
        ] {
            std::fs::write(format!("{dir}/{file}"), args(&changes)).unwrap();
        }
    }

    /// Against the packages and the English file: every object written is
    /// the package's, the texts the language's.
    #[test]
    fn the_packages_take_the_changes() {
        use crate::feng::rest_check::{fonts_and_strings, package};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let Some(lobby_package) = package("FRONTEND/FrontB.lzc", LOBBY) else {
            return;
        };
        let has = |package: &crate::feng::Package, hash: u32| {
            package.objects.iter().any(|object| object.hash == hash)
        };
        let label =
            |name: &str| -> Option<String> { Some(strings.resolve_label(name).to_string()) };
        let view = LobbyView {
            games: vec![game("Garage", true)],
            players_online: 3,
            games_created: 1,
        };
        let mut order = Order::default();
        for column in [Column::Name, Column::Course, Column::Racers] {
            order.press(column);
        }
        order.press(Column::Course);
        let mut changes = lobby_changes(&view, &order, 0, 1, &strings, &label, 0.0);
        assert_eq!(SORT_UP, feng_hash("Sort Up"));
        assert_eq!(SORT_DOWN, feng_hash("Sort Down"));
        for (at, (head, arrow)) in lobby::HEADS.into_iter().enumerate() {
            assert!(has(&lobby_package, head), "{head:08X}");
            let arrowed = at != Column::Type as usize;
            assert_eq!(has(&lobby_package, arrow), arrowed, "{arrow:08X}");
        }
        list_bar(&mut changes, &lobby_package, 1, 0);
        // One game: nothing to scroll.
        assert_eq!(
            changes.by_hash[&feng_hash("ScrollBar_Handle")].hidden,
            Some(true)
        );
        for hash in changes.by_hash.keys() {
            assert!(has(&lobby_package, *hash), "{hash:08X} in the lobby");
        }
        let name = |slot: usize, pair: (u32, u32)| {
            changes.by_hash[&numbered(pair.0, pair.1, slot)]
                .text
                .clone()
                .unwrap_or_default()
        };
        assert_eq!(name(0, lobby::NAMES), "Garage");
        assert_eq!(name(0, lobby::MODES), "Circuit");
        assert_eq!(name(0, lobby::RACERS), "2/4");
        assert_eq!(name(0, lobby::PINGS), "12ms");
        assert!(!name(0, lobby::COURSES).is_empty());
        assert_eq!(name(1, lobby::NAMES), "");
        assert_eq!(changes.by_hash[&HEADER].text.as_deref(), Some("LAN Lobby"));
        assert_eq!(
            changes.by_hash[&numbered(lobby::LOCKS.0, lobby::LOCKS.1, 0)].script,
            Some((LOCKED, 0.0))
        );
        let room_package = package("FRONTEND/FrontB.lzc", ROOM).expect(ROOM);
        let room_view = RoomView {
            host: true,
            players: vec![RoomPlayer {
                name: "Host".into(),
                ping_ms: Some(10),
                car: "Skyline".into(),
                challenge: Some(0),
                ..RoomPlayer::default()
            }],
            max_players: 4,
            min_players: 2,
            kind: kind::SPRINT,
            track: 4021,
            countdown_ms: Some(1200),
            ..RoomView::default()
        };
        let mut chat = Chat::default();
        chat.heard(said("Vita 3", "good race"));
        chat.heard(ChatLine {
            private: true,
            ..said("Host", "rematch?")
        });
        let font = crate::feng::font_of(&room_package, room::CHAT, &fonts).expect("a font");
        chat.lay(&strings, CHAT_WIDTH, &|text| font.text_width(text));
        let mut changes = room_changes(&room_view, 1, &strings, &label, 0.0, &chat, true);
        chat.bar(&mut changes, &room_package);
        for hash in changes.by_hash.keys() {
            assert!(has(&room_package, *hash), "{hash:08X} in the room");
        }
        let text_of = |hash: u32| changes.by_hash[&hash].text.clone().unwrap_or_default();
        assert_eq!(text_of(room::NAMES + 1), "OPEN SLOT");
        assert_eq!(text_of(room::NAMES + 4), "");
        assert_eq!(text_of(room::LAPS), "N/A");
        assert_eq!(text_of(room::BUTTON), "Start Race");
        assert_eq!(text_of(room::CHALLENGE), "Even");
        assert_eq!(text_of(room::COUNTDOWN), "Race Countdown:  9");
        assert_eq!(
            text_of(room::CHAT),
            "Vita 3> good race\nHost [Private message]> rematch?"
        );
        assert_eq!(changes.by_hash[&room::DETAILS].script, Some((HIDE, 0.0)));
        assert_eq!(
            changes.by_hash[&room::BUTTON].script,
            Some((GREYED_OUT, 0.0))
        );
        for (host, name) in [(true, HOST_MENU), (false, CLIENT_MENU)] {
            let menu = package("FRONTEND/FrontB.lzc", name).expect(name);
            let rows = menu_rows(host, kind::CIRCUIT, false);
            let changes = menu_changes(host, &rows, 0, &strings);
            for hash in changes.by_hash.keys() {
                assert!(has(&menu, *hash), "{hash:08X} in {name}");
            }
        }
        let view = package("FRONTEND/FrontB.lzc", VIEW_CAR).expect(VIEW_CAR);
        let look = CarLook {
            model: "SKYLINE".into(),
            bars: [0.0, 0.5, 1.0],
        };
        let changes = view_car_changes(&view, &room_view.players[0], &look);
        assert_eq!(
            changes.by_hash[&crate::quick_race::HEADER_TEXT]
                .text
                .as_deref(),
            Some("Host")
        );
        for bar in crate::feng::PACKAGE_BARS {
            // The shop's preview bar is not on this screen.
            for name in [bar.backing, bar.current, bar.cap, bar.handle.unwrap()] {
                assert!(has(&view, feng_hash(name)), "{name} in {VIEW_CAR}");
            }
        }
        let width = |name: &str| changes.by_hash[&feng_hash(name)].size.unwrap()[0];
        assert_eq!(width("ACCEL_CUR"), 0.0);
        assert!((width("TOP_SPEED_CUR") * 2.0 - width("HANDLING_CUR")).abs() < 0.01);
        let pre = package(IN_GAME_BUNDLE, PRE_RACE).expect(PRE_RACE);
        let changes = pre_race_changes(
            &[PreRacePlayer {
                name: "Host".into(),
                car: "Skyline".into(),
                status: Status::Loading,
            }],
            &strings,
        );
        for hash in changes.by_hash.keys() {
            assert!(has(&pre, *hash), "{hash:08X} in the pre-race page");
        }
        assert_eq!(
            changes.by_hash[&feng_hash("Time_Data_1")].text.as_deref(),
            Some("Loading")
        );
        let results =
            package(IN_GAME_BUNDLE, crate::race_results::RESULTS).expect("UI_PostRaceResults.fng");
        let view = ResultsView {
            host: true,
            line: ResultsLine::NextRace(5),
            ..ResultsView::default()
        };
        let changes = results_changes(&view, &strings);
        for hash in changes.by_hash.keys() {
            assert!(has(&results, *hash), "{hash:08X} in the results");
        }
        assert_eq!(
            changes.by_hash[&feng_hash("OL_COUNTDOWN_TIMER")]
                .text
                .as_deref(),
            Some("Starting next race in 5 seconds")
        );
    }
}
