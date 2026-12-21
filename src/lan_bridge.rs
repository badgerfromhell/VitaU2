//! The LAN session (`net_session`) behind the LAN screens (`lan_screens`),
//! item 203: the lobby's and the room's views from the session's snapshot,
//! a screen's ask carried out on the session, and the session's events as
//! the screens take them. `main.rs` only calls these once a frame.
//!
//! The two sides were built apart (`tools/research-lan/BUILD_PLAN.md`):
//! the screens speak Quick Race's kinds and rows, the session the wire's
//! game record. The kinds are the same numbers (`quick_race::kind` and
//! `net_session::MODE_*`: 0 Circuit, 1 Sprint, 2 Drag, 3 Drift, 4 URL, 8
//! Outrun, 10 Street X).

use crate::lan_screens::{text, Ask, Event, GameSetup, LobbyGame, LobbyView, RoomPlayer, RoomView};
use crate::net_session::{GameView, Phase, Session, SessionEvent, Snapshot};
use crate::net_wire::{GameSettings, Notice};

/// Two players at the least: the session's start rule (ours, `0x4D1EA0`'s
/// unread, the plan's parked ruling).
pub const MIN_PLAYERS: u8 = 2;

/// The lobby's rows from the games the server sent. Players Online is the
/// games' players summed (ours: the server's own count is not sent).
pub fn lobby_view(snapshot: &Snapshot) -> LobbyView {
    let ping = if snapshot.hosting {
        Some(0)
    } else {
        snapshot.rtt_ms.map(|rtt| rtt.round().max(0.0) as u32)
    };
    LobbyView {
        games: snapshot
            .games
            .iter()
            .map(|game| LobbyGame {
                name: game.settings.name.clone(),
                kind: u32::from(game.settings.mode),
                track: game.settings.track as u16,
                players: game.players,
                max_players: game.settings.max_players,
                ping_ms: ping,
                password: game.locked,
            })
            .collect(),
        players_online: snapshot
            .games
            .iter()
            .map(|game| u32::from(game.players))
            .sum(),
        games_created: snapshot.games.len() as u32,
    }
}

/// The room from the game this player is in: the host first, then by
/// slot; a member's car its description's text (the car's handle).
pub fn room_view(
    game: &GameView,
    cars: impl Fn(u8) -> Option<String>,
    starting_ms: Option<u32>,
) -> RoomView {
    let mut members = game.members.clone();
    members.sort_by_key(|member| member.slot);
    let me = members
        .iter()
        .position(|member| member.slot == game.you)
        .unwrap_or(0);
    RoomView {
        host: game.is_host,
        players: members
            .iter()
            .map(|member| RoomPlayer {
                name: member.name.clone(),
                ready: member.ready,
                ping_ms: Some(u32::from(member.ping_ms)),
                car: cars(member.slot).unwrap_or_default(),
                challenge: None,
            })
            .collect(),
        me,
        max_players: game.settings.max_players,
        min_players: MIN_PLAYERS,
        kind: u32::from(game.settings.mode),
        track: game.settings.track as u16,
        reverse: game.settings.reverse,
        laps: u16::from(game.settings.laps),
        // The session counts from 10 at 1.2 s; the screen's number again.
        countdown_ms: game.countdown.map(|shown| {
            ((crate::lan_screens::COUNTDOWN_FROM - shown).max(0) as u32)
                * crate::lan_screens::COUNTDOWN_STEP_MS
        }),
        starting_ms: match game.phase {
            Phase::Starting | Phase::Loading | Phase::Ready => Some(starting_ms.unwrap_or(0)),
            _ => None,
        },
    }
}

/// Create Game's choices as the wire's game record, named for its host.
pub fn settings_of(setup: &GameSetup, host: &str) -> GameSettings {
    let options = &setup.options;
    GameSettings {
        name: host.to_string(),
        mode: setup.kind as u8,
        max_players: options.max_players,
        collisions: options.collisions,
        // The wire's 0 None, 1 Evenly Matched; the screens' "None" is
        // `any_class` (both read `0x85008C`, their senses differ: no race
        // effect either way).
        class: u8::from(!options.any_class),
        race_breaker: options.race_breaker,
        laps: setup.laps.min(u16::from(u8::MAX)) as u8,
        password: if options.passworded {
            options.password.clone()
        } else {
            String::new()
        },
        outrun_points: options.outrun_points,
        outrun_time: options.outrun_time,
        track: u32::from(setup.track),
        reverse: setup.reverse,
    }
}

/// A screen's ask on the session. `host` is this player's name, the game's
/// name when it creates one.
pub fn carry(ask: Ask, session: &mut Session, snapshot: &Snapshot, host: &str) -> Option<Event> {
    match ask {
        // The server sends its games whenever they change.
        Ask::Games => None,
        Ask::Join { game, password } => match snapshot.games.get(game) {
            Some(listing) => {
                session.join_game(listing.id, password.as_deref().unwrap_or(""));
                None
            }
            None => Some(Event::Refused(text::CANNOT_JOIN)),
        },
        Ask::Create(setup) => {
            session.set_car(setup.car.as_bytes());
            session.create_game(settings_of(&setup, host));
            None
        }
        Ask::Ready(ready) => {
            session.set_ready(ready);
            None
        }
        Ask::Start => {
            session.start_race();
            None
        }
        Ask::Kick(row) => {
            if let Some(slot) = slot_of_row(snapshot, row) {
                session.kick(slot);
            }
            None
        }
        Ask::Chat { to, text } => {
            match to {
                None => session.chat(None, &text),
                Some(row) => {
                    if let Some(slot) = slot_of_row(snapshot, row) {
                        session.chat(Some(slot), &text);
                    }
                }
            }
            None
        }
        Ask::LeaveRoom => {
            session.leave_game();
            None
        }
        Ask::Car(handle) => {
            session.set_car(handle.as_bytes());
            None
        }
    }
}

/// A room row's player's slot: the members by slot, as the room lists them.
fn slot_of_row(snapshot: &Snapshot, row: usize) -> Option<u8> {
    snapshot.game.as_ref().and_then(|game| {
        let mut slots: Vec<u8> = game.members.iter().map(|m| m.slot).collect();
        slots.sort_unstable();
        slots.get(row).copied()
    })
}

/// The session's event as the screens take it; none for what the room's
/// view already shows or the race takes.
pub fn event_of(event: &SessionEvent, hosting: bool) -> Option<Event> {
    Some(match event {
        SessionEvent::Connected => Event::Connected { hosting },
        SessionEvent::Refused(_) | SessionEvent::ConnectionLost => Event::ServerLost,
        SessionEvent::JoinedGame { .. } => Event::InRoom,
        SessionEvent::Chat {
            name,
            text,
            private,
            sent,
        } => Event::Chat(crate::lan_screens::ChatLine {
            name: name.clone(),
            text: text.clone(),
            private: *private,
            sent: *sent,
        }),
        SessionEvent::Notice { notice, .. } => match notice {
            Notice::Full => Event::Refused(text::GAME_FULL),
            Notice::Started => Event::Refused(text::ALREADY_STARTED),
            Notice::Password => Event::Refused(text::WRONG_PASSWORD),
            Notice::NoGame => Event::Refused(text::CANNOT_JOIN),
            Notice::Invalid => Event::Refused(text::CREATE_FAILED),
            Notice::Kicked => Event::RoomClosed(text::KICKED),
            Notice::HostQuit => Event::RoomClosed(text::HOST_QUIT),
            // The room shows the rest: the countdown stopped, a member
            // gone, a start that failed and the room again (ours: the
            // original's message for a failed start not yet drawn).
            _ => return None,
        },
        _ => return None,
    })
}

/// A player's car as the other consoles build it (the CARDESCRIPTION's
/// text, ours: the original sends its car record's parts by index): the
/// model's folder and the fitted parts' hashes, as a preset gives an
/// opponent's (`career_dday::Preset`).
pub fn car_text(model: &str, parts: &[u32]) -> String {
    let parts: Vec<String> = parts.iter().map(|hash| format!("{hash:08X}")).collect();
    format!("model={model}\nparts={}\n", parts.join(","))
}

/// `car_text` read back: the model and its parts; none without a model.
pub fn car_of_text(text: &str) -> Option<(String, Vec<u32>)> {
    let mut model = None;
    let mut parts = Vec::new();
    for line in text.lines() {
        match line.split_once('=') {
            Some(("model", name)) if !name.trim().is_empty() => {
                model = Some(name.trim().to_string());
            }
            Some(("parts", list)) => {
                parts = list
                    .split(',')
                    .filter_map(|hash| u32::from_str_radix(hash.trim(), 16).ok())
                    .collect();
            }
            _ => {}
        }
    }
    model.map(|model| (model, parts))
}

/// The race a room's game names, as Quick Race runs it for the network:
/// no opponents of the game's own and no traffic (`0x4D27EC` sets the
/// network race's flag; `tools/research-lan/REPORT.md`).
pub fn race_setup(settings: &GameSettings) -> crate::quick_race::RaceSetup {
    crate::quick_race::RaceSetup {
        kind: u32::from(settings.mode),
        track: settings.track as u16,
        reverse: settings.reverse,
        laps: u16::from(settings.laps.max(1)),
        opponents: 0,
        difficulty: 0,
        catch_up: false,
        traffic: 0,
        lap_knockout: false,
    }
}

/// A car's axes in the world (its x, y and z, as `ai_test_race::Pose`
/// keeps them) as the wire's unit quaternion `x, y, z, w`.
pub fn quat_of_axes(axes: [[f32; 3]; 3]) -> [f32; 4] {
    // The rotation's columns are the axes: m[r][c] = axes[c][r].
    let m = |r: usize, c: usize| axes[c][r];
    let trace = m(0, 0) + m(1, 1) + m(2, 2);
    let q = if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        [
            (m(2, 1) - m(1, 2)) / s,
            (m(0, 2) - m(2, 0)) / s,
            (m(1, 0) - m(0, 1)) / s,
            0.25 * s,
        ]
    } else if m(0, 0) > m(1, 1) && m(0, 0) > m(2, 2) {
        let s = (1.0 + m(0, 0) - m(1, 1) - m(2, 2)).sqrt() * 2.0;
        [
            0.25 * s,
            (m(0, 1) + m(1, 0)) / s,
            (m(0, 2) + m(2, 0)) / s,
            (m(2, 1) - m(1, 2)) / s,
        ]
    } else if m(1, 1) > m(2, 2) {
        let s = (1.0 + m(1, 1) - m(0, 0) - m(2, 2)).sqrt() * 2.0;
        [
            (m(0, 1) + m(1, 0)) / s,
            0.25 * s,
            (m(1, 2) + m(2, 1)) / s,
            (m(0, 2) - m(2, 0)) / s,
        ]
    } else {
        let s = (1.0 + m(2, 2) - m(0, 0) - m(1, 1)).sqrt() * 2.0;
        [
            (m(0, 2) + m(2, 0)) / s,
            (m(1, 2) + m(2, 1)) / s,
            0.25 * s,
            (m(1, 0) - m(0, 1)) / s,
        ]
    };
    let length = q
        .iter()
        .map(|v| v * v)
        .sum::<f32>()
        .sqrt()
        .max(f32::EPSILON);
    q.map(|v| v / length)
}

/// `quat_of_axes` back: the car's x, y and z axes in the world.
pub fn axes_of_quat(q: [f32; 4]) -> [[f32; 3]; 3] {
    let [x, y, z, w] = q;
    [
        [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + z * w),
            2.0 * (x * z - y * w),
        ],
        [
            2.0 * (x * y - z * w),
            1.0 - 2.0 * (x * x + z * z),
            2.0 * (y * z + x * w),
        ],
        [
            2.0 * (x * z + y * w),
            2.0 * (y * z - x * w),
            1.0 - 2.0 * (x * x + y * y),
        ],
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lan_screens::GameOptions;
    use crate::net_wire::{Listing, RoomMember};

    fn settings() -> GameSettings {
        GameSettings {
            name: "Vita 3".into(),
            mode: 1,
            max_players: 4,
            collisions: true,
            class: 0,
            race_breaker: false,
            laps: 1,
            password: String::new(),
            outrun_points: 0,
            outrun_time: 0,
            track: 1402,
            reverse: true,
        }
    }

    fn snapshot(games: Vec<Listing>) -> Snapshot {
        Snapshot {
            hosting: false,
            connected: true,
            server_name: "PC".into(),
            rtt_ms: Some(62.4),
            host_ms: None,
            games,
            game: None,
        }
    }

    #[test]
    fn the_lobby_lists_the_servers_games() {
        let listing = Listing {
            id: 7,
            settings: settings(),
            locked: true,
            started: false,
            players: 2,
        };
        let view = lobby_view(&snapshot(vec![listing]));
        assert_eq!(view.games_created, 1);
        assert_eq!(view.players_online, 2);
        let game = &view.games[0];
        assert_eq!(
            (game.kind, game.track, game.players, game.max_players),
            (1, 1402, 2, 4)
        );
        assert_eq!((game.ping_ms, game.password), (Some(62), true));
        assert_eq!(game.name, "Vita 3");
    }

    #[test]
    fn the_room_puts_the_host_first_and_counts_down() {
        let member = |slot, name: &str, ready| RoomMember {
            slot,
            name: name.into(),
            ready,
            state: 0,
            ping_ms: 40,
            car: true,
        };
        let game = GameView {
            id: 7,
            settings: settings(),
            locked: false,
            seed: 1,
            you: 1,
            is_host: false,
            phase: Phase::Countdown,
            host_state: 1,
            own_state: 0,
            countdown: Some(8),
            start_ms: None,
            deadline_ms: None,
            can_start: false,
            members: vec![member(1, "Vita 3", true), member(0, "PC", false)],
            results: Vec::new(),
        };
        let view = room_view(&game, |slot| Some(format!("car {slot}")), None);
        assert_eq!(view.players[0].name, "PC");
        assert_eq!(view.me, 1);
        assert_eq!(view.players[1].car, "car 1");
        assert_eq!(view.countdown(), Some(8));
        assert!(!view.countdown_done());
        assert_eq!(view.starting_ms, None);
        assert_eq!((view.laps, view.reverse, view.min_players), (1, true, 2));
    }

    #[test]
    fn create_games_record_keeps_its_password_only_when_asked() {
        let options = GameOptions {
            passworded: false,
            password: "secret".into(),
            max_players: 3,
            collisions: true,
            any_class: true,
            ..GameOptions::default()
        };
        let setup = GameSetup {
            kind: 2,
            track: 4402,
            reverse: false,
            laps: 1,
            options,
            car: "SUPRA".into(),
        };
        let record = settings_of(&setup, "Vita 3");
        assert_eq!(
            (record.mode, record.track, record.max_players),
            (2, 4402, 3)
        );
        assert_eq!((record.password.as_str(), record.class), ("", 0));
        assert_eq!(record.name, "Vita 3");
    }

    #[test]
    fn a_cars_axes_go_as_a_quaternion_and_back() {
        // Turned 30 degrees about z, then pitched 10 about its own y.
        let (h, p) = (30f32.to_radians(), 10f32.to_radians());
        let x = [h.cos() * p.cos(), h.sin() * p.cos(), -p.sin()];
        let y = [-h.sin(), h.cos(), 0.0];
        let z = [
            x[1] * y[2] - x[2] * y[1],
            x[2] * y[0] - x[0] * y[2],
            x[0] * y[1] - x[1] * y[0],
        ];
        for axes in [
            [x, y, z],
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [[-1.0, 0.0, 0.0], [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]],
        ] {
            let back = axes_of_quat(quat_of_axes(axes));
            for (a, b) in axes.iter().zip(&back) {
                for (u, v) in a.iter().zip(b) {
                    assert!((u - v).abs() < 1e-5, "{axes:?} {back:?}");
                }
            }
        }
    }

    #[test]
    fn a_car_goes_as_its_model_and_parts() {
        let text = car_text("SUPRA", &[0x0123_ABCD, 0xFFFF_0000]);
        assert_eq!(
            car_of_text(&text),
            Some(("SUPRA".into(), vec![0x0123_ABCD, 0xFFFF_0000]))
        );
        assert_eq!(
            car_of_text("model=RX8\nparts=\n"),
            Some(("RX8".into(), vec![]))
        );
        assert_eq!(car_of_text("stock:SUPRA"), None);
        let setup = race_setup(&settings());
        assert_eq!(
            (setup.kind, setup.track, setup.reverse, setup.laps),
            (1, 1402, true, 1)
        );
        assert_eq!((setup.opponents, setup.traffic), (0, 0));
    }

    #[test]
    fn the_sessions_refusals_are_the_originals_messages() {
        let notice = |notice| SessionEvent::Notice {
            notice,
            slot: 0,
            name: String::new(),
        };
        assert_eq!(
            event_of(&notice(Notice::Full), false),
            Some(Event::Refused(text::GAME_FULL))
        );
        assert_eq!(
            event_of(&notice(Notice::Password), false),
            Some(Event::Refused(text::WRONG_PASSWORD))
        );
        assert_eq!(
            event_of(&notice(Notice::Kicked), false),
            Some(Event::RoomClosed(text::KICKED))
        );
        assert_eq!(event_of(&notice(Notice::Disconnected), false), None);
        assert_eq!(
            event_of(&SessionEvent::Connected, true),
            Some(Event::Connected { hosting: true })
        );
        assert_eq!(
            event_of(&SessionEvent::ConnectionLost, false),
            Some(Event::ServerLost)
        );
        assert_eq!(
            event_of(&SessionEvent::JoinedGame { id: 7 }, false),
            Some(Event::InRoom)
        );
    }
}
