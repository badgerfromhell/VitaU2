//! The front touch's targets on the LAN screens (items 197 and 203): the
//! server list, the lobby, the room and its player menu, each as its
//! package was drawn (`fe_touch`).
//!
//! What a press does is the PC's mouse:
//!
//! - **The lists** (`0x54EB80`, the lobby's games with them): a press on
//!   another row makes it current, one on the current row acts. In the
//!   lobby that is Join Game (`0x4FAA60`: the current row's `High_Light_%d`
//!   pressed with the row unchanged sets the button to 1 and sends Accept).
//!   The server list's rows are taken the same way.
//! - **The lobby's buttons** (`0x4FAA60`): the pointer over one makes it
//!   the current button, a press does what it says, whichever was current.
//! - **The arrows of a list's bar** (`+0x16C`, `+0x170`: `0x444969FD`,
//!   `0x444969FE`) step it, as `0x72619778` and `0x911C0A4B` (UP, DOWN).
//! - **The room** (`0x4E4A30`): its button's frame (`0xB1000CC7`), "Chat
//!   Here" (`+0x1184`) and the players' list, a player pressed opening
//!   their menu.
//! - **The lobby's column heads** (`0x4FAA60`) sort the games, a second
//!   press on one the other way (`lan_screens::Order::press`).

use crate::fe_touch::{at_least_tall, hash_targets, hashes_rect, Axis, Rows, Tap};
use crate::feng::{Package, Quad};
use crate::lan_screens::{self as lan, lobby, room, Front};
use crate::pad_bindings::MenuAction;
use crate::pause_menu::menu_window_start;

/// The arrows at the ends of a list's scroll bar.
pub const SCROLL_UP: u32 = 0x4449_69FD;
pub const SCROLL_DOWN: u32 = 0x4449_69FE;

/// The lists' rows stand 19 apart in both packages, their text smaller.
const PITCH: f32 = 19.0;

/// The lobby's button frames, `Option_Button`-like bases left to right
/// under [`lobby::BUTTONS`]' texts, 102 by 24.
pub const LOBBY_FRAMES: [u32; 4] = [0x69BA_0835, 0x69BA_0836, 0x69BA_0837, 0x69BA_0838];

/// A list's arrows as UP and DOWN.
fn arrows(package: &Package, quads: &[Quad]) -> Vec<([f32; 4], Tap)> {
    hash_targets(
        package,
        quads,
        &[
            (&[SCROLL_UP], Tap::Key(MenuAction::Up.button())),
            (&[SCROLL_DOWN], Tap::Key(MenuAction::Down.button())),
        ],
    )
}

/// The server list (`front_end_menu::lan_changes`): its `servers` rows
/// that can be picked of the `rows` it shows, `row` the current one.
pub fn servers(package: &Package, quads: &[Quad], rows: usize, servers: usize, row: usize) -> Rows {
    use crate::front_end_menu::{LAN_ROW_BARS, LAN_ROW_NAMES, LAN_ROW_RACERS};
    let first = menu_window_start(row, rows, LAN_ROW_NAMES.len());
    let mut targets = arrows(package, quads);
    targets.extend((0..LAN_ROW_NAMES.len()).filter_map(|slot| {
        let index = first + slot;
        if index >= servers {
            return None;
        }
        let rect = hashes_rect(
            package,
            quads,
            &[
                LAN_ROW_NAMES[slot],
                LAN_ROW_RACERS[slot],
                LAN_ROW_BARS[slot],
            ],
        )?;
        let accept = index == row;
        Some((at_least_tall(rect, PITCH), Tap::Row { index, accept }))
    }));
    Rows {
        targets,
        selected: row,
        axis: Axis::Down,
    }
}

/// The lobby: the games down, then the buttons across, the current game
/// among them as Join Game.
pub fn lobby(package: &Package, quads: &[Quad], front: &Front) -> Vec<Rows> {
    let games = front.lobby.games.len();
    let first = menu_window_start(front.lobby_row, games, lan::LOBBY_ROWS);
    let mut rows = Rows {
        targets: arrows(package, quads),
        selected: front.lobby_row,
        axis: Axis::Down,
    };
    let mut buttons = Rows {
        targets: Vec::new(),
        selected: front.lobby_button,
        axis: Axis::Across,
    };
    for slot in 0..lan::LOBBY_ROWS {
        let index = first + slot;
        if index >= games {
            break;
        }
        let at = |pair: (u32, u32)| lan::numbered(pair.0, pair.1, slot);
        let objects = [
            lobby::NAMES,
            lobby::MODES,
            lobby::RACERS,
            lobby::COURSES,
            lobby::PINGS,
            lobby::LOCKS,
            lobby::BARS,
        ]
        .map(at);
        let Some(rect) = hashes_rect(package, quads, &objects) else {
            continue;
        };
        let rect = at_least_tall(rect, PITCH);
        if index == front.lobby_row {
            let join = lan::LOBBY_BUTTONS
                .iter()
                .position(|&button| button == lan::LobbyButton::JoinGame)
                .unwrap_or(0);
            buttons.targets.push((
                rect,
                Tap::Row {
                    index: join,
                    accept: true,
                },
            ));
        } else {
            rows.targets.push((
                rect,
                Tap::Row {
                    index,
                    accept: false,
                },
            ));
        }
    }
    for (index, frame) in LOBBY_FRAMES.into_iter().enumerate() {
        if let Some(rect) = hashes_rect(package, quads, &[lobby::BUTTONS[index], frame]) {
            buttons.targets.push((
                rect,
                Tap::Row {
                    index,
                    accept: true,
                },
            ));
        }
    }
    for (column, (head, arrow)) in (0u8..).zip(lobby::HEADS) {
        if let Some(rect) = hashes_rect(package, quads, &[head, arrow]) {
            buttons
                .targets
                .push((at_least_tall(rect, PITCH), Tap::Head(column)));
        }
    }
    vec![rows, buttons]
}

/// The room's rows (`lan_screens::room_changes`): the button, the players
/// there, "Chat Here". An open slot takes no tap.
pub fn room(package: &Package, quads: &[Quad], front: &Front) -> Rows {
    let players = front.room.players.len();
    let mut rows = vec![vec![room::BUTTON, room::BUTTON_FRAME]];
    rows.extend((0..players).map(|slot| {
        // Past the package's six slots there is nothing drawn to press.
        if slot >= lan::ROOM_SLOTS {
            return Vec::new();
        }
        [room::NAMES, room::READY, room::STATUS, room::BARS]
            .map(|base| base + slot as u32)
            .to_vec()
    }));
    rows.push(vec![room::CHAT_HERE]);
    pressed_rows(package, quads, &rows, front.room_row)
}

/// The room's player menu over it (`lan_screens::menu_changes`): its rows
/// alone, so the room under it takes no tap.
pub fn room_menu(package: &Package, quads: &[Quad], front: &Front) -> Rows {
    let Some((slot, focus)) = front.room_menu else {
        return Rows::default();
    };
    let host = front.room.host;
    let base = if host {
        room::HOST_ROWS
    } else {
        room::CLIENT_ROWS
    };
    let count = lan::menu_rows(host, front.room.kind, slot == front.room.me).len();
    let rows: Vec<Vec<u32>> = (0..count.min(room::MENU_ROWS))
        .map(|row| vec![base + row as u32])
        .collect();
    pressed_rows(package, quads, &rows, focus)
}

/// Rows down the screen, each made current and pressed by a tap.
fn pressed_rows(package: &Package, quads: &[Quad], rows: &[Vec<u32>], selected: usize) -> Rows {
    Rows {
        targets: rows
            .iter()
            .enumerate()
            .filter_map(|(index, hashes)| {
                Some((
                    hashes_rect(package, quads, hashes)?,
                    Tap::Row {
                        index,
                        accept: true,
                    },
                ))
            })
            .collect(),
        selected,
        axis: Axis::Down,
    }
}
