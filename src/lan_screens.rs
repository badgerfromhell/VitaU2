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
//! Ours: the PC's lobby and room are driven by the mouse; the pad's focus
//! on the lobby's four buttons (their glow pulsing) is ours, the moves
//! between them the original's (`0x4FCDA0`: LEFT and RIGHT, held at the
//! ends). The password and the game's password rows take the Vita's
//! system keyboard, as the server name's box does. The dialogs are drawn
//! on `GenericDialog_SMALL.fng` (the connection warning's
//! `GenericDialog_LARGE.fng` is not built). Filter (`UI_OLFilters.fng`),
//! View Track Map and View Car are not built: their rows are shown and
//! take nothing. The room's chat (`0x4E4A30` case 4, the online service's
//! "chat" and "priv" lines in the original) runs on the LAN server: "Chat
//! Here" and Send Private Message take the system keyboard, 160
//! characters; the newest lines show in the package's chat line (ours: the
//! scroll bar's history is not built).

use crate::feng::{feng_hash, Changes};
use crate::front_end_menu::Input;
use crate::language::Strings;
use crate::quick_race::{kind, Settings, TrackFacts};
use crate::test_panel::{printf, Arg};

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
pub const PRE_RACE: &str = "UI_OLPreRaceStart.fng";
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
pub const READY: u32 = 0x039D_A474;
pub const NOT_READY: u32 = 0xF4E4_5F25;
pub const LOCKED: u32 = 0x6A09_6871;
pub const UNLOCKED: u32 = 0x28A1_65B4;
pub const FLASH: u32 = 0x02C8_56ED;
pub const GREYED_OUT: u32 = 0x8BA3_B617;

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
const fn numbered(first: u32, second: u32, n: usize) -> u32 {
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
    /// Their glows (`Hide`, `Pulse` looping at 1200 ms).
    pub const GLOWS: [u32; 4] = [0xE0AF_7B8D, 0xE0AF_7B8E, 0xE0AF_7B8F, 0xE0AF_7B90];
}

/// One game on the LAN server, as the lobby's row reads it (`0x4D1380`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyGame {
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
}

/// What `main.rs` gives the lobby each frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyView {
    pub games: Vec<LobbyGame>,
    /// "Players Online:" and "Games Created:" (`0x4F1150`'s tick).
    pub players_online: u32,
    pub games_created: u32,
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
    /// `UI_OLFilters.fng`, not built.
    Filter,
}

pub const LOBBY_BUTTONS: [LobbyButton; 4] = [
    LobbyButton::CreateGame,
    LobbyButton::JoinGame,
    LobbyButton::Refresh,
    LobbyButton::Filter,
];

/// The lobby's changes: the header, the counts, the games in their rows
/// from `first` with `row` highlighted, the rows past them blank, and the
/// focused button's glow. `label` reads a language label by name (the
/// tracks' `TRACK_NAME_<id>`).
pub fn lobby_changes(
    view: &LobbyView,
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
    // Ours: the pad's button pulses its glow, the PC's mouse-over.
    for (at, glow) in lobby::GLOWS.into_iter().enumerate() {
        if at == button {
            set_script(&mut changes, glow, PULSE, pulse);
        } else {
            set_script(&mut changes, glow, HIDE, 0.0);
        }
    }
    changes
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

/// The online settings Create Game writes besides the Quick Race record's
/// kind, track, direction and laps. They start zero (`.bss`): no
/// password, no collisions, Evenly Matched, no Race Breaker, Outrun's 10
/// points and no time limit.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameOptions {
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
    /// `STATUS_1..6`, the ping's bars by script ([`super::ping_script`]).
    pub const STATUS: u32 = 0x04B6_E833;
    /// `High_Light_1..6`.
    pub const BARS: u32 = 0x949F_4946;
    /// The button's text (`Option_Button_1`) and its frame.
    pub const BUTTON: u32 = 0xBA9B_A7E3;
    pub const BUTTON_FRAME: u32 = 0xB100_0CC7;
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
    pub const MENU_ROWS: usize = 7;
}

/// One player in the room, host first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RoomPlayer {
    pub name: String,
    /// A client's Ready (the player's flag `0x8000000`); the host's is not
    /// shown as such (I: its row reads its own flag).
    pub ready: bool,
    pub ping_ms: Option<u32>,
    /// The player's car's shown name (`0x5120B0`), empty for none ("--").
    pub car: String,
    /// The car's class against the player's own (`0x5B5330`'s difference,
    /// `-3..=3`, `CHALLENGE_DATA_*`); none blank.
    pub challenge: Option<i8>,
}

/// What `main.rs` gives the room each frame.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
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

/// The ping's bars by its time (`0x7F44BC`): to 25 ms the plain scripts,
/// to 75 `D1_`, 150 `D2_`, 300 `D3_`, past it `D4_`; `Highlight` on the
/// focused row, `UnHighlight` off it. An unknown ping takes `D4_` (I).
pub fn ping_script(ping_ms: Option<u32>, focused: bool) -> u32 {
    let prefix = match ping_ms {
        Some(ms) if ms <= 25 => "",
        Some(ms) if ms <= 75 => "D1_",
        Some(ms) if ms <= 150 => "D2_",
        Some(ms) if ms <= 300 => "D3_",
        _ => "D4_",
    };
    let name = if focused { "Highlight" } else { "UnHighlight" };
    feng_hash(&format!("{prefix}{name}"))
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

/// The chat lines kept, and how many characters a drawn line holds before
/// the package's 825 wraps it (ours, an estimate of the font's width) and
/// how many drawn lines the box shows above "Chat Here".
pub const CHAT_KEPT: usize = 32;
/// A line's most characters (`0x555F80`'s 0xA0).
pub const CHAT_MAX: usize = 160;
pub const CHAT_LINE_CHARS: usize = 64;
pub const CHAT_SHOWN_LINES: usize = 4;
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

/// The newest lines that fit the box, oldest first, one a line.
pub fn chat_text(lines: &[ChatLine], strings: &Strings) -> String {
    let mut shown = Vec::new();
    let mut used = 0;
    for line in lines.iter().rev() {
        let text = line.shown(strings);
        let rows = text.chars().count().div_ceil(CHAT_LINE_CHARS).max(1);
        if used + rows > CHAT_SHOWN_LINES {
            break;
        }
        used += rows;
        shown.push(text);
    }
    shown.reverse();
    shown.join("\n")
}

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
    chat: &[ChatLine],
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
    set_text(&mut changes, room::CHAT, chat_text(chat, strings));
    set_script(
        &mut changes,
        room::CHAT_HERE,
        if row == view.players.len() + 1 {
            HIGHLIGHT
        } else {
            UNHIGHLIGHT
        },
        0.0,
    );
    // The game's details shown, the online service's private room's text
    // hidden (`0x4BBB..`: `+0x11BD` and `+0x11BC` clear in a LAN game).
    set_script(
        &mut changes,
        room::DETAILS,
        if menu_open { HIDE } else { SHOW },
        0.0,
    );
    set_script(&mut changes, room::PRIVATE, HIDE, 0.0);
    // The button (`0x4D1EA0`, `0x49EFE0`).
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
    if view.host && !view.can_start() {
        set_script(&mut changes, room::BUTTON, GREYED_OUT, 0.0);
        set_script(&mut changes, room::BUTTON_FRAME, UNHIGHLIGHT, 0.0);
    } else if row == 0 {
        set_script(&mut changes, room::BUTTON, HIGHLIGHT, pulse);
        set_script(&mut changes, room::BUTTON_FRAME, HIGHLIGHT, 0.0);
    } else {
        set_script(&mut changes, room::BUTTON, UNHIGHLIGHT, 0.0);
        set_script(&mut changes, room::BUTTON_FRAME, UNHIGHLIGHT, 0.0);
    }
    let open = usize::from(view.max_players).min(ROOM_SLOTS);
    for slot in 0..ROOM_SLOTS {
        let at = |base: u32| base + slot as u32;
        let focused = row == slot + 1 && slot < view.players.len();
        match view.players.get(slot) {
            Some(player) => {
                set_text(&mut changes, at(room::NAMES), player.name.clone());
                set_script(
                    &mut changes,
                    at(room::READY),
                    if player.ready { READY } else { NOT_READY },
                    0.0,
                );
                set_script(
                    &mut changes,
                    at(room::STATUS),
                    ping_script(player.ping_ms, focused),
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
                set_script(&mut changes, at(room::STATUS), HIDE, 0.0);
            }
        }
        set_script(
            &mut changes,
            at(room::BARS),
            if focused { HIGHLIGHT } else { UNHIGHLIGHT },
            0.0,
        );
    }
    // The focused player's details: blank off a player's row.
    match row.checked_sub(1).and_then(|slot| view.players.get(slot)) {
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
    let base = if host {
        room::HOST_ROWS
    } else {
        room::CLIENT_ROWS
    };
    for slot in 0..room::MENU_ROWS {
        let object = base + slot as u32;
        let change = changes.by_hash.entry(object).or_default();
        change.text = Some(
            rows.get(slot)
                .map(|row| word(strings, row.label()))
                .unwrap_or_default(),
        );
        change.script = Some((
            if slot == focus && slot < rows.len() {
                HIGHLIGHT
            } else {
                UNHIGHLIGHT
            },
            0.0,
        ));
    }
    changes
}

// ------------------------------------------------------ The front end's

/// What the front end asks of `main.rs` (taken with its requests).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ask {
    /// The lobby opened, or Refresh (`0x4BB3F0`): the server's games.
    Games,
    /// Join the lobby's game at this row, with the password typed for a
    /// locked one (`0x4F1620`); answered by [`Event::InRoom`] or
    /// [`Event::Refused`].
    Join {
        game: usize,
        password: Option<String>,
    },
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
}

/// A dialog over a LAN screen, on `GenericDialog_SMALL.fng`.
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
            (Buttons::Ok, Input::Accept | Input::Back) => Some(true),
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
    /// A locked game's password (`UI_OLPassword.fng`), the lobby's row.
    Join(usize),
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

/// The LAN screens' state in the front end, and the views `main.rs` fills.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Front {
    pub lobby: LobbyView,
    pub room: RoomView,
    /// Hosting the LAN server (its BACK question's words).
    pub hosting: bool,
    pub main_row: usize,
    pub lobby_row: usize,
    pub lobby_button: usize,
    pub room_row: usize,
    /// A player menu over the room: the player's slot and its row.
    pub room_menu: Option<(usize, usize)>,
    pub options: GameOptions,
    pub option_rows: Vec<Admitted>,
    pub option: usize,
    pub flow: Flow,
    /// The car Select Car chose, a handle.
    pub car: Option<String>,
    pub dialog: Option<Dialog>,
    pub typing: Option<Typing>,
    /// LAN Main's Options open (its BACK comes back here).
    pub in_options: bool,
    /// The room's chat, oldest first, at most [`CHAT_KEPT`].
    pub chat: Vec<ChatLine>,
}

/// A lobby press's outcome for the front end to carry out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LobbyStep {
    Create,
    /// A locked game: its password first.
    Password(usize),
    Back,
}

impl Front {
    /// A press on the lobby (`0x4FCDA0`): UP and DOWN the games, LEFT and
    /// RIGHT the buttons, held at the ends; ACCEPT the focused button;
    /// BACK to LAN Main (`0x50D180(5)`, `UI_OLMain.fng`).
    pub fn lobby_input(&mut self, input: Input, asks: &mut Option<Ask>) -> Option<LobbyStep> {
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
                    if game.password {
                        return Some(LobbyStep::Password(self.lobby_row));
                    }
                    self.join(self.lobby_row, None, asks);
                }
                LobbyButton::Refresh => *asks = Some(Ask::Games),
                LobbyButton::Filter => {}
            },
            Input::Back => return Some(LobbyStep::Back),
            _ => {}
        }
        None
    }

    /// A join asked: "Joining game '%s'..." until the session answers.
    pub fn join(&mut self, game: usize, password: Option<String>, asks: &mut Option<Ask>) {
        let name = self.lobby.games.get(game).map(|g| g.name.clone());
        self.dialog = Some(Dialog::wait(text::JOINING, name));
        *asks = Some(Ask::Join { game, password });
    }

    /// The room's rows: the button, the players, then "Chat Here".
    pub fn room_rows(&self) -> usize {
        2 + self.room.players.len()
    }

    /// A chat line heard, the oldest dropped past [`CHAT_KEPT`].
    pub fn heard(&mut self, line: ChatLine) {
        self.chat.push(line);
        if self.chat.len() > CHAT_KEPT {
            self.chat.remove(0);
        }
    }

    /// A press in the room (`0x4E4A30`, `0x4D1BD0`): UP and DOWN the rows,
    /// ACCEPT the button or a player's menu, BACK the leave question.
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
        for n in 0..CHAT_KEPT + 3 {
            front.heard(ChatLine {
                name: "Host".into(),
                text: format!("{n}"),
                private: false,
                sent: false,
            });
        }
        assert_eq!(front.chat.len(), CHAT_KEPT);
        assert_eq!(front.chat[0].text, "3");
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
        assert_eq!(ping_script(Some(20), true), feng_hash("Highlight"));
        assert_eq!(ping_script(Some(100), false), feng_hash("D2_UnHighlight"));
        assert_eq!(ping_script(None, false), feng_hash("D4_UnHighlight"));
    }

    #[test]
    fn the_lobby_moves_joins_and_creates() {
        let mut front = Front::default();
        front.lobby.games = vec![game("Garage", false), game("Locked", true)];
        let mut asks = None;
        // Held at the ends, the buttons as the rows.
        front.lobby_input(Input::Up, &mut asks);
        front.lobby_input(Input::Left, &mut asks);
        assert_eq!((front.lobby_row, front.lobby_button), (0, 0));
        assert_eq!(
            front.lobby_input(Input::Accept, &mut asks),
            Some(LobbyStep::Create)
        );
        for _ in 0..5 {
            front.lobby_input(Input::Right, &mut asks);
        }
        assert_eq!(front.lobby_button, 3);
        // Filter takes nothing; Refresh asks the games.
        assert_eq!(front.lobby_input(Input::Accept, &mut asks), None);
        assert_eq!(asks, None);
        front.lobby_input(Input::Left, &mut asks);
        front.lobby_input(Input::Accept, &mut asks);
        assert_eq!(asks.take(), Some(Ask::Games));
        // Join: the open game at once, the locked one its password first.
        front.lobby_input(Input::Left, &mut asks);
        front.lobby_input(Input::Accept, &mut asks);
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
            front.lobby_input(Input::Down, &mut asks);
        }
        assert_eq!(front.lobby_row, 1);
        assert_eq!(
            front.lobby_input(Input::Accept, &mut asks),
            Some(LobbyStep::Password(1))
        );
        assert_eq!(asks, None);
        assert_eq!(
            front.lobby_input(Input::Back, &mut asks),
            Some(LobbyStep::Back)
        );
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
        assert_eq!(options.outrun_points, 6);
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
        assert!(options.any_class && options.collisions);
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
        let (Ok(dir), Some((_fonts, strings))) =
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
        ]
        .into_iter()
        .map(str::to_string)
        .chain(
            ["D1_", "D2_", "D3_", "D4_"]
                .into_iter()
                .flat_map(|prefix| [format!("{prefix}Highlight"), format!("{prefix}UnHighlight")]),
        )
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
                if let Some((script, ms)) = change.script {
                    if let Some((_, name)) = names.iter().find(|(id, _)| *id == script) {
                        out.push_str(&format!("--script {hash:08X}={name}@{ms}\n"));
                    }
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
                },
                RoomPlayer {
                    name: "Visitor".into(),
                    ready: true,
                    ping_ms: Some(90),
                    car: "Skyline".into(),
                    challenge: Some(-1),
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
        let mut main = Changes::default();
        main_title(&mut main, &strings);
        for (file, changes) in [
            ("lan_main.args", main),
            (
                "lobby.args",
                lobby_changes(&lobby, 1, 1, &strings, &label, 0.0),
            ),
            (
                "room.args",
                room_changes(&room, 2, &strings, &label, 0.0, &[], false),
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
        let Some((_fonts, strings)) = fonts_and_strings() else {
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
        let changes = lobby_changes(&view, 0, 1, &strings, &label, 0.0);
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
        let chat = [
            ChatLine {
                name: "Vita 3".into(),
                text: "good race".into(),
                private: false,
                sent: false,
            },
            ChatLine {
                name: "Host".into(),
                text: "rematch?".into(),
                private: true,
                sent: false,
            },
        ];
        let changes = room_changes(&room_view, 1, &strings, &label, 0.0, &chat, true);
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
            let changes = menu_changes(host, &menu_rows(host, kind::CIRCUIT, false), 0, &strings);
            for hash in changes.by_hash.keys() {
                assert!(has(&menu, *hash), "{hash:08X} in {name}");
            }
        }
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
