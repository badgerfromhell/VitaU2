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

use crate::lan_screens::{
    text, Ask, CarLook, Event, GameOptions, GameSetup, LobbyGame, LobbyView, RoomPlayer, RoomView,
    Typing, UNRATED_CLASS,
};
use crate::net_session::{GameView, Phase, Session, SessionEvent, Snapshot};
use crate::net_wire::{GameSettings, Notice};
use crate::savegame::CarSave;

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
                id: game.id,
                name: game.settings.name.clone(),
                kind: u32::from(game.settings.mode),
                track: game.settings.track as u16,
                players: game.players,
                max_players: game.settings.max_players,
                ping_ms: ping,
                password: game.locked,
                started: game.started,
                collisions: game.settings.collisions,
                race_breaker: game.settings.race_breaker,
                class: game.settings.class.checked_sub(1),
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

/// A member's car as the room shows it: its shown name, its class
/// (`0x5B5330`, 0 the best), none where it cannot be rated, and what View
/// Car shows of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomCar {
    pub name: String,
    pub class: Option<u8>,
    pub look: CarLook,
}

/// The room from the game this player is in: the host first, then by
/// slot. A member's Challenge is its car's class less this player's own
/// (`0x4BBA20`: `(3 - own) - (3 - theirs)`), "--" on one's own row.
pub fn room_view(
    game: &GameView,
    cars: impl Fn(u8) -> Option<RoomCar>,
    starting_ms: Option<u32>,
) -> RoomView {
    let own = cars(game.you).and_then(|car| car.class);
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
            .map(|member| {
                let car = cars(member.slot);
                let theirs = car
                    .as_ref()
                    .and_then(|car| car.class)
                    .filter(|_| member.slot != game.you);
                let (name, look) =
                    car.map_or((String::new(), None), |car| (car.name, Some(car.look)));
                RoomPlayer {
                    slot: member.slot,
                    name: member.name.clone(),
                    ready: member.ready,
                    ping_ms: Some(u32::from(member.ping_ms)),
                    car: name,
                    look,
                    challenge: own
                        .zip(theirs)
                        .map(|(own, theirs)| theirs as i8 - own as i8),
                }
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
        // The wire's 0 None, else Evenly Matched, one past the host's
        // car's class (the original's search flags name it, `0x5904C0`).
        class: if options.any_class {
            0
        } else {
            1 + setup.class.unwrap_or(UNRATED_CLASS).min(UNRATED_CLASS)
        },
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
        Ask::Join { game, password } => {
            if snapshot.games.iter().any(|listing| listing.id == game) {
                session.join_game(game, password.as_deref().unwrap_or(""));
                None
            } else {
                Some(Event::Refused(text::CANNOT_JOIN))
            }
        }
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

fn characters(text: &str) -> String {
    format!("{} characters", text.chars().count())
}

/// A screen's ask for the run log, which its player may hand on: passwords
/// and chat by their length alone (ours).
pub fn ask_line(ask: &Ask) -> String {
    match ask {
        Ask::Join { game, password } => format!(
            "Join {{ game: {game}, password: {} }}",
            password.as_deref().map_or("none".to_string(), characters)
        ),
        Ask::Create(setup) => {
            let mut shown = setup.clone();
            for typed in [&mut shown.options.password, &mut shown.options.confirm] {
                *typed = characters(typed);
            }
            format!("{:?}", Ask::Create(shown))
        }
        Ask::Chat { to, text } => format!("Chat {{ to: {to:?}, {} }}", characters(text)),
        other => format!("{other:?}"),
    }
}

/// The LAN keyboard's answer for the run log: `typing` is the box it was
/// for, `None` the server name's, whose address is given in part.
pub fn typed_line(typing: Option<Typing>, answer: Option<&str>) -> String {
    let what = match typing {
        None => "name",
        Some(Typing::Chat | Typing::Private(_)) => "chat",
        Some(Typing::Join(_) | Typing::Password | Typing::Confirm) => "password",
    };
    let how = match (typing, answer) {
        (_, None) => "cancelled".to_string(),
        (None, Some(text)) => format!("typed {}", crate::net_node::logged_typed(text)),
        (Some(_), Some(text)) => format!("typed {}", characters(text)),
    };
    format!("the {what} box {how}")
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

/// How a round trip rates, by the room's circles (`0x4BBA20`): to 50 ms
/// good, to 150 fair, past it bad.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Connection {
    #[default]
    Good,
    Fair,
    Bad,
}

/// A LAN race's connection beside the frame rate (ours, the Author's ask):
/// "HOST" on the console holding the server, a joiner's round trip to it,
/// "-- ms" before one is measured. Written only when it changes, so a frame
/// that shows it makes nothing.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectionMark {
    shown: Option<(bool, Option<u32>)>,
    pub text: String,
    pub connection: Connection,
}

impl ConnectionMark {
    pub fn update(&mut self, hosting: bool, rtt_ms: Option<f64>) {
        let rtt = rtt_ms
            .filter(|rtt| !hosting && rtt.is_finite())
            .map(|rtt| rtt.round().clamp(0.0, 9999.0) as u32);
        if self.shown == Some((hosting, rtt)) {
            return;
        }
        self.shown = Some((hosting, rtt));
        self.text = match rtt {
            _ if hosting => "HOST".to_string(),
            Some(rtt) => format!("{rtt} ms"),
            None => "-- ms".to_string(),
        };
        self.connection = match rtt {
            Some(151..) => Connection::Bad,
            Some(51..) => Connection::Fair,
            _ => Connection::Good,
        };
    }
}

/// The car slots a car's look has (`career_dday::Preset`'s hashes).
const CAR_SLOTS: usize = 170;
/// A slot left at its stock part, among a preset's hashes
/// (`racer_dress::Dresser::preset`).
const STOCK_PART: u32 = 1;

/// [`car_text`] of a car as the garage keeps it: its parts by car slot, as
/// a preset's, and its performance (`perf`, the levels; `fitted`, the
/// parts' ids where they are not the levels' packages) for View Car's
/// bars and the room's Challenge.
pub fn save_text(car: &CarSave) -> String {
    let mut parts = [STOCK_PART; CAR_SLOTS];
    let body = car
        .parts
        .iter()
        .map(|&(slot, hash)| (slot.car_slot() as usize, hash));
    let custom = car
        .custom
        .iter()
        .map(|&(slot, hash)| (usize::from(slot), hash));
    for (slot, hash) in body.chain(custom) {
        if let Some(part) = parts.get_mut(slot) {
            *part = hash;
        }
    }
    let end = parts
        .iter()
        .rposition(|&hash| hash != STOCK_PART)
        .map_or(0, |last| last + 1);
    car_text(&car.model, &parts[..end]) + &performance_text(car)
}

/// The performance lines of a car's text.
pub fn performance_text(car: &CarSave) -> String {
    let list = |bytes: &[u8]| {
        let bytes: Vec<String> = bytes.iter().map(u8::to_string).collect();
        bytes.join(",")
    };
    let mut text = format!("perf={}\n", list(&car.performance));
    if let Some(ids) = &car.perf_parts {
        text += &format!("fitted={}\n", list(ids));
    }
    text
}

/// A car's text as a car to show: its parts fitted as a preset's, its
/// performance as sent, stock where it was not; none without a model. The
/// text is another console's: a value out of range is dropped, and the
/// caller takes only a model it knows.
pub fn save_of_text(text: &str) -> Option<CarSave> {
    let (model, mut parts) = car_of_text(text)?;
    parts.truncate(CAR_SLOTS);
    for hash in &mut parts {
        if *hash == STOCK_PART {
            *hash = 0;
        }
    }
    let mut car = crate::career_dday::preset_car(&crate::career_dday::Preset {
        model,
        name: String::new(),
        hash: 0,
        performance_level: 0,
        parts,
        performance: Vec::new(),
    });
    let list = |line: &str| -> Vec<u8> {
        line.split(',')
            .filter_map(|n| n.trim().parse().ok())
            .collect()
    };
    for line in text.lines() {
        match line.split_once('=') {
            Some(("perf", levels)) => {
                for (level, sent) in car.performance.iter_mut().zip(list(levels)) {
                    *level = sent.min(3);
                }
            }
            Some(("fitted", ids)) => {
                let mut ids = list(ids);
                ids.retain(|&id| usize::from(id) < crate::car_upgrades::PART_COUNT);
                ids.truncate(crate::car_upgrades::PART_COUNT);
                car.perf_parts = Some(ids);
            }
            _ => {}
        }
    }
    Some(car)
}

/// This player's online settings back from a race, which the original
/// keeps and the port's race, a run of its own, drops: the game's own, as
/// its host set them and a join copied them (`0x58B070`), the restriction
/// the host's alone.
pub fn options_back(settings: &GameSettings, hosting: bool) -> GameOptions {
    GameOptions {
        kind: u32::from(settings.mode),
        collisions: settings.collisions,
        race_breaker: settings.race_breaker,
        any_class: !hosting || settings.class == 0,
        ..GameOptions::default()
    }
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
    use crate::net_wire::{Listing, RoomMember};

    /// Every mode the lobby offers loads a race of its own kind, with nobody
    /// the computer drives.
    #[test]
    fn every_mode_offered_loads_its_race() {
        use crate::net_session as net;
        for (mode, race_type) in [
            (net::MODE_CIRCUIT, 0),
            (net::MODE_SPRINT, 1),
            (net::MODE_DRAG, 4),
            (net::MODE_DRIFT, 5),
            (net::MODE_URL, 0),
            (net::MODE_OUTRUN, 0),
            (net::MODE_STREET_X, 2),
        ] {
            let setup = race_setup(&GameSettings { mode, ..settings() });
            assert_eq!(setup.race_type(), Some(race_type), "{mode}");
            assert_eq!((setup.opponents, setup.traffic), (0, 0));
        }
    }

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
        assert_eq!((game.id, game.started, game.class), (7, false, None));
        assert!(game.collisions && !game.race_breaker);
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
        let car = |slot| {
            Some(RoomCar {
                name: format!("car {slot}"),
                class: Some(2 * slot),
                look: CarLook::default(),
            })
        };
        let view = room_view(&game, car, None);
        assert_eq!(view.players[0].name, "PC");
        assert_eq!(view.me, 1);
        assert_eq!(view.players[1].car, "car 1");
        // The host's class 0 against this player's own 2, and one's own row.
        assert_eq!(view.players[0].challenge, Some(-2));
        assert_eq!(view.players[1].challenge, None);
        let unrated = room_view(&game, |_| None, None);
        assert_eq!(unrated.players[0].challenge, None);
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
            class: Some(2),
        };
        let record = settings_of(&setup, "Vita 3");
        assert_eq!(
            (record.mode, record.track, record.max_players),
            (2, 4402, 3)
        );
        assert_eq!((record.password.as_str(), record.class), ("", 0));
        assert_eq!(record.name, "Vita 3");
        // Evenly Matched goes as the host's class after 0, none; a car not
        // rated as the lowest.
        let mut setup = setup;
        setup.options.any_class = false;
        assert_eq!(settings_of(&setup, "Vita 3").class, 3);
        setup.class = None;
        assert_eq!(settings_of(&setup, "Vita 3").class, 4);
        let mut listed = settings();
        listed.class = 3;
        let back = |hosting| {
            let options = options_back(&listed, hosting);
            assert!(options.collisions && !options.race_breaker);
            (options.kind, options.any_class)
        };
        assert_eq!((back(true), back(false)), ((1, false), (1, true)));
        let view = lobby_view(&snapshot(vec![Listing {
            id: 1,
            settings: listed,
            locked: false,
            started: false,
            players: 1,
        }]));
        assert_eq!(view.games[0].class, Some(2));
        // An Outrun as Create Game makes it, on another player's lobby: the
        // filter on Outrun lists it, on a circuit it does not.
        setup.kind = crate::quick_race::kind::OUTRUN;
        setup.options.any_class = true;
        let view = lobby_view(&snapshot(vec![Listing {
            id: 1,
            settings: settings_of(&setup, "Vita 3"),
            locked: false,
            started: false,
            players: 1,
        }]));
        let filter = |kind| GameOptions {
            kind,
            ..setup.options.clone()
        };
        let outrun = crate::quick_race::kind::OUTRUN;
        assert!(crate::lan_screens::FILTER_MODES.contains(&outrun));
        assert!(filter(outrun).admits(&view.games[0], 0));
        assert!(!filter(0).admits(&view.games[0], 0));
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
    fn the_connection_mark_names_the_host_or_the_round_trip() {
        let mut mark = ConnectionMark::default();
        assert_eq!(mark.text, "");
        let mut shows = |hosting, rtt| {
            mark.update(hosting, rtt);
            (mark.text.clone(), mark.connection)
        };
        assert_eq!(shows(false, None), ("-- ms".into(), Connection::Good));
        assert_eq!(shows(false, Some(23.4)), ("23 ms".into(), Connection::Good));
        assert_eq!(shows(false, Some(50.6)), ("51 ms".into(), Connection::Fair));
        assert_eq!(
            shows(false, Some(400.0)),
            ("400 ms".into(), Connection::Bad)
        );
        assert_eq!(
            shows(false, Some(f64::NAN)),
            ("-- ms".into(), Connection::Good)
        );
        assert_eq!(shows(true, Some(400.0)), ("HOST".into(), Connection::Good));
    }

    #[test]
    fn a_garage_car_goes_by_its_slots_with_its_performance() {
        use crate::car_body::BodySlot;
        let mut car = CarSave::stock("SUPRA");
        let slot = BodySlot::ALL[3];
        car.parts = vec![(slot, 0x0123_ABCD)];
        car.custom = vec![(63, 0xFFFF_0000), (153, 0x55)];
        car.performance[2] = 3;
        let text = save_text(&car);
        assert!(text.len() < crate::net_wire::DESCRIPTION_MAX);
        // A racer is dressed by the slots; the rest stay stock.
        let (model, parts) = car_of_text(&text).unwrap();
        assert_eq!(model, "SUPRA");
        assert_eq!(parts.len(), 154);
        assert_eq!(parts[slot.car_slot() as usize], 0x0123_ABCD);
        assert_eq!((parts[63], parts[64], parts[153]), (0xFFFF_0000, 1, 0x55));
        assert_eq!(save_of_text(&text), Some(car.clone()));
        // Its fitted parts by id, and what another console may not send.
        car.perf_parts = Some(vec![4, 67]);
        assert_eq!(save_of_text(&save_text(&car)), Some(car));
        let odd = save_of_text("model=RX8\nparts=\nperf=9,x,1\nfitted=2,68,300\n").unwrap();
        assert_eq!(odd.performance[..3], [3, 1, 0]);
        assert_eq!(odd.perf_parts, Some(vec![2]));
        // An older console's text has no performance.
        assert_eq!(
            save_of_text("model=RX8\nparts=\n"),
            Some(CarSave::stock("RX8"))
        );
        assert_eq!(save_of_text("stock:SUPRA"), None);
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

    /// Nothing typed as a password, and no chat, in the run log's lines.
    #[test]
    fn passwords_and_chat_stay_out_of_the_run_log() {
        let options = GameOptions {
            passworded: true,
            password: "hunter2".into(),
            confirm: "hunter2".into(),
            ..GameOptions::default()
        };
        let setup = GameSetup {
            kind: 1,
            track: 1402,
            reverse: false,
            laps: 1,
            options,
            car: "SUPRA".into(),
            class: None,
        };
        let asks = [
            Ask::Create(setup),
            Ask::Join {
                game: 2,
                password: Some("hunter2".into()),
            },
            Ask::Chat {
                to: Some(1),
                text: "hunter2".into(),
            },
        ];
        for ask in &asks {
            let line = ask_line(ask);
            assert!(!line.contains("hunter2"), "{line}");
            assert!(line.contains("7 characters"), "{line}");
        }
        assert_eq!(ask_line(&Ask::Start), "Start");
        for typing in [
            Typing::Join(0),
            Typing::Password,
            Typing::Confirm,
            Typing::Chat,
            Typing::Private(1),
        ] {
            let line = typed_line(Some(typing), Some("hunter2"));
            assert!(line.ends_with("box typed 7 characters"), "{line}");
        }
        assert_eq!(
            typed_line(None, Some("81.2.3.4:9900")),
            "the name box typed 81.2.x.x:9900"
        );
        assert_eq!(typed_line(None, None), "the name box cancelled");
    }
}
