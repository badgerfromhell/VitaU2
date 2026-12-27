//! Hostile packets (ours, item 203): the LAN server listens on a port its
//! player may have forwarded, so anyone's datagrams reach it, and a joiner
//! hears whatever server it joined. Random and mutated datagrams into the
//! readers, joiners that say anything at all into a hosting session beside
//! an honest player (through its races and restarts, its outruns, and both
//! consoles starting themselves again between them), and a server that says
//! anything into a joined one
//! ([`lied_to`], for the race's own reading of it too, `lan_race`). What
//! must hold: no panic, the honest player's seat and the host's kept, a
//! remote car's place finite and in the world, the run log's lines few.
//!
//! The same numbers each run. `NET_FUZZ=n` runs `n` times as many seeds
//! (`NET_FUZZ=2000 cargo test --release net_fuzz`, best with
//! `RUSTFLAGS="-C overflow-checks=on"`).

use crate::lan_outrun::Verdict;
use crate::net_link::tests::Rng;
use crate::net_node::Identity;
use crate::net_session::{
    host_port, Carry, OwnCar, Phase, Session, SessionEvent, Timing, MODES, MODE_OUTRUN,
    RESULT_LOST, SNAPSHOT_AHEAD_MS,
};
use crate::net_wire::{self, *};
use std::net::{Ipv4Addr, SocketAddrV4};

const FAST: Timing = Timing {
    countdown_step_ms: 20.0,
    start_deadline_ms: 3000.0,
    ready_wait_ms: 100.0,
    next_race_ms: 500.0,
};

/// The seeds of a test: `few`, or `NET_FUZZ` times as many.
pub fn seeds(few: u64) -> impl Iterator<Item = u64> {
    let times = std::env::var("NET_FUZZ")
        .ok()
        .and_then(|n| n.parse::<u64>().ok())
        .unwrap_or(1);
    (1..=few * times).map(|n| n.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
}

pub fn below(rng: &mut Rng, n: u64) -> u64 {
    (rng.next() >> 11) % n
}

pub fn text(rng: &mut Rng, len: usize) -> String {
    (0..below(rng, len as u64 + 1))
        .map(|_| (0x20 + below(rng, 0x5F) as u8) as char)
        .collect()
}

/// A small number mostly, any byte now and then.
fn small(rng: &mut Rng, most: u64) -> u8 {
    if rng.chance(0.9) {
        below(rng, most + 1) as u8
    } else {
        rng.next() as u8
    }
}

/// Any finite float, the everyday ones first.
fn float(rng: &mut Rng) -> f32 {
    match below(rng, 4) {
        0 => rng.uniform(-10.0, 10.0) as f32,
        1 => rng.uniform(-20_000.0, 20_000.0) as f32,
        2 => [0.0, f32::MAX, f32::MIN, f32::MIN_POSITIVE, 1.0e-40][below(rng, 5) as usize],
        _ => Some(f32::from_bits(rng.next() as u32))
            .filter(|v| v.is_finite())
            .unwrap_or(0.0),
    }
}

fn settings(rng: &mut Rng) -> GameSettings {
    let wild = rng.chance(0.2);
    let mut any = |most: u64| {
        if wild {
            rng.next() as u8
        } else {
            below(rng, most) as u8
        }
    };
    let mode = any(MODES.len() as u64);
    GameSettings {
        mode: if wild { mode } else { MODES[usize::from(mode)] },
        max_players: 2 + any(3) % 254,
        class: any(2),
        laps: 1 + any(4) % 255,
        outrun_points: any(7),
        outrun_time: any(5),
        name: format!("G{}", any(200)),
        track: if wild { rng.next() as u32 } else { 4001 },
        collisions: rng.chance(0.5),
        race_breaker: rng.chance(0.5),
        reverse: rng.chance(0.5),
        password: if rng.chance(0.2) {
            text(rng, PASSWORD_LEN)
        } else {
            String::new()
        },
    }
}

/// A CARSPAM of `driver`, stamped about `now_s` or anywhere.
fn car(rng: &mut Rng, driver: u8, now_s: f64) -> RawSpam {
    let mut three = || [float(rng), float(rng), float(rng)];
    let (position, velocity, acceleration, angular_velocity) = (three(), three(), three(), three());
    let spam = CarSpam {
        sim_time: if rng.chance(0.7) {
            (now_s + rng.uniform(-1.0, 0.5)) as f32
        } else {
            float(rng)
        },
        driver: driver % MAX_SLOTS as u8,
        real_time: float(rng),
        pose: Some(SpamPose {
            position,
            rotation: [float(rng), float(rng), float(rng), 1.0],
            acceleration,
            nitrous: float(rng),
            flags: rng.next() as u8 & 0x1F,
            drag_control: Some(0.5),
        }),
        motion: rng.chance(0.5).then_some(SpamMotion {
            velocity,
            angular_velocity,
            gear: rng.next() as u8 & 7,
        }),
        hydraulics: rng.chance(0.3).then_some([0.5; 4]),
        controls: rng.chance(0.3).then_some(SpamControls {
            steering: float(rng),
            gas: 1.0,
            brake: 0.0,
            handbrake: 0.0,
            rpm: float(rng),
        }),
    };
    RawSpam::encode(&spam, rng.chance(0.2)).expect("it has its place")
}

/// A room, one a server could send most of the time.
fn room(rng: &mut Rng) -> RoomState {
    let count = 1 + below(rng, 6) as u8;
    let mut slots: Vec<u8> = (0..6).collect();
    for i in (1..6).rev() {
        slots.swap(i, below(rng, i as u64 + 1) as usize);
    }
    slots.truncate(count as usize);
    if rng.chance(0.1) {
        let at = below(rng, u64::from(count)) as usize;
        slots[at] = rng.next() as u8;
    }
    let ms = |rng: &mut Rng| rng.chance(0.5).then(|| rng.next() as u32 >> below(rng, 24));
    RoomState {
        id: 1 + below(rng, 2) as u16,
        settings: GameSettings {
            password: String::new(),
            ..settings(rng)
        },
        locked: rng.chance(0.2),
        seed: rng.next() as u32,
        you: if rng.chance(0.9) {
            slots[0]
        } else {
            rng.next() as u8
        },
        host_state: small(rng, 6),
        phase: small(rng, 6),
        countdown_ms: ms(rng),
        start_ms: ms(rng),
        deadline_ms: ms(rng),
        members: slots
            .iter()
            .map(|&slot| RoomMember {
                slot,
                name: text(rng, PLAYER_NAME_LEN),
                ready: rng.chance(0.5),
                state: small(rng, 7),
                ping_ms: rng.next() as u16,
                car: rng.chance(0.5),
            })
            .collect(),
        results: slots
            .iter()
            .filter_map(|&slot| {
                rng.chance(0.5).then(|| ResultRow {
                    slot,
                    name: "R".into(),
                    result: rng.next() as u8,
                    race_ms: rng.next() as u32,
                    best_lap_ms: rng.next() as u32,
                    points: rng.next() as i32,
                    order: rng.next() as u8,
                })
            })
            .collect(),
        leader: small(rng, 5),
    }
}

/// Any message of either side's, its fields in and out of their ranges.
fn message(rng: &mut Rng, now_s: f64) -> Message {
    let member = |rng: &mut Rng| Member {
        slot: small(rng, 15),
        name: text(rng, PLAYER_NAME_LEN),
    };
    match below(rng, 42) {
        0..=5 => {
            let driver = below(rng, 6) as u8;
            Message::CarSpam(car(rng, driver, now_s))
        }
        6 | 7 => {
            let fragments = 1 + below(rng, 4) as u8;
            let len = below(rng, 300);
            Message::CarDescription {
                slot: small(rng, 6),
                fragment: if rng.chance(0.7) {
                    0
                } else {
                    below(rng, u64::from(fragments)) as u8
                },
                fragments: if rng.chance(0.6) { 1 } else { fragments },
                bytes: (0..len).map(|_| rng.next() as u8).collect(),
            }
        }
        8 => Message::ClockSync {
            client_ms: rng.next() as u32,
            host_ms: rng.next() as u32,
        },
        9 => Message::CarSpamClockSync {
            echo: float(rng),
            host_sim: float(rng),
            host_real: float(rng),
        },
        10 | 11 => Message::Score {
            slot: small(rng, 6),
            lap: rng.next() as u8,
            distance: float(rng),
            points: rng.next() as i32,
        },
        12 => Message::DriverFinish {
            slot: small(rng, 6),
            result: small(rng, 12),
            race_ms: rng.next() as u32,
            best_lap_ms: rng.next() as u32,
            points: rng.next() as i32,
        },
        13 => Message::ClientLeft {
            slot: small(rng, 15),
            reason: rng.next() as u8,
        },
        14..=16 => Message::CStateChange {
            state: small(rng, 7),
        },
        17 | 18 => Message::SStateChange {
            state: small(rng, 6),
            at_ms: (now_s * 1000.0) as u32 ^ (rng.next() as u32 >> below(rng, 32)),
        },
        19 => Message::RestartLoad {
            at_ms: rng.next() as u32,
        },
        20 => Message::Room((0..below(rng, 17)).map(|_| member(rng)).collect()),
        21 | 22 => Message::Ready {
            ready: rng.chance(0.7),
        },
        23 => Message::CreateGame(settings(rng)),
        24 => Message::Kick {
            slot: small(rng, 5),
        },
        25 => Message::StartRace,
        26 | 27 => Message::JoinGame {
            id: 1 + below(rng, 3) as u16,
            password: String::new(),
        },
        28 => Message::LeaveGame,
        29 => Message::Games(
            (0..below(rng, 16))
                .map(|_| Listing {
                    id: rng.next() as u16,
                    settings: GameSettings {
                        password: String::new(),
                        ..settings(rng)
                    },
                    locked: false,
                    started: rng.chance(0.5),
                    players: rng.next() as u8,
                })
                .collect(),
        ),
        30..=32 => Message::GameRoom(Box::new(room(rng))),
        33 => Message::GameNotice {
            notice: [
                Notice::Kicked,
                Notice::HostQuit,
                Notice::Full,
                Notice::NoGame,
            ][below(rng, 4) as usize],
            slot: rng.next() as u8,
            name: text(rng, PLAYER_NAME_LEN),
        },
        34 | 35 => Message::Rejoin {
            id: 1 + below(rng, 3) as u16,
            slot: small(rng, 5),
            token: rng.next() as u32,
        },
        36 => Message::Chat {
            to: small(rng, 6),
            text: text(rng, CHAT_LEN),
        },
        37 => Message::ChatLine {
            from: small(rng, 6),
            to: small(rng, 6),
            name: text(rng, PLAYER_NAME_LEN),
            text: text(rng, CHAT_LEN),
        },
        38 => Message::Welcome {
            nonce: rng.next() as u32,
            key: rng.next() as u32,
            slot: rng.next() as u8,
            host_ms: rng.next() as u32,
            name: "S".into(),
        },
        39 => Message::OutrunLeads {
            slot: small(rng, 5),
            at_ms: rng.next() as u32 >> below(rng, 32),
        },
        40 => Message::OutrunLost {
            slot: small(rng, 5),
            at_ms: rng.next() as u32 >> below(rng, 32),
        },
        _ if rng.chance(0.02) => {
            if rng.chance(0.5) {
                Message::ClientQuit { reason: 1 }
            } else {
                Message::ServerQuit { reason: 0 }
            }
        }
        _ => Message::KeepAlive,
    }
}

/// `bytes` spoiled a little: bits, bytes, its length, two run together.
fn spoil(rng: &mut Rng, bytes: &mut Vec<u8>, from: usize) {
    if bytes.len() <= from {
        return;
    }
    let at = from + below(rng, (bytes.len() - from) as u64) as usize;
    match below(rng, 5) {
        0 => bytes[at] ^= 1 << below(rng, 8),
        1 => bytes[at] = rng.next() as u8,
        2 => bytes.truncate(at),
        3 => {
            let tail = bytes[at..].to_vec();
            bytes.extend(tail);
        }
        _ => bytes.extend((0..below(rng, 40)).map(|_| rng.next() as u8)),
    }
}

/// One end of a link that keeps its own rules: the right key, a sequence
/// that mostly moves on, any messages.
struct Liar {
    key: u32,
    slot: u8,
    seq: u16,
    ack: u16,
    reliable: u16,
    /// What it has been told that a REJOIN could name: its key, and its
    /// room's game and seed.
    told: Vec<u32>,
    game: u16,
    /// Its last datagram, to send again.
    kept: Vec<u8>,
}

impl Liar {
    fn new(key: u32, slot: u8) -> Liar {
        Liar {
            key,
            slot,
            seq: 1,
            ack: 0,
            reliable: 0,
            told: vec![key],
            game: 1,
            kept: Vec::new(),
        }
    }

    fn heard(&mut self, bytes: &[u8]) {
        let Some((header, framed)) = decode_packet(bytes) else {
            return;
        };
        if header.key != self.key {
            return;
        }
        self.ack = header.seq;
        for f in framed {
            if let Message::GameRoom(room) = f.message {
                self.game = room.id;
                self.told.truncate(4);
                self.told.insert(0, room.seed);
            }
        }
    }

    fn header(&mut self, rng: &mut Rng) -> Header {
        let header = Header {
            key: self.key,
            slot: self.slot,
            seq: self.seq,
            ack: if rng.chance(0.98) {
                self.ack
            } else {
                rng.next() as u16
            },
            ack_bits: u32::MAX,
        };
        self.seq = self.seq.wrapping_add(1);
        header
    }

    fn datagram(&mut self, rng: &mut Rng, now_s: f64) -> Vec<u8> {
        if rng.chance(0.03) && !self.kept.is_empty() {
            return self.kept.clone();
        }
        let header = self.header(rng);
        let mut framed = Vec::new();
        let mut room = MAX_DATAGRAM - HEADER_LEN;
        for _ in 0..below(rng, 9) {
            let reliable = rng.chance(0.5).then(|| {
                if rng.chance(0.02) {
                    rng.next() as u16
                } else {
                    self.reliable
                }
            });
            let mut message = message(rng, now_s);
            if let Message::Rejoin { id, token, .. } = &mut message {
                if rng.chance(0.8) {
                    *id = self.game;
                    *token = self.told[below(rng, self.told.len() as u64) as usize];
                }
            }
            let f = Framed { reliable, message };
            let len = net_wire::framed_len(&f);
            if len > room {
                break;
            }
            room -= len;
            if reliable == Some(self.reliable) {
                self.reliable = self.reliable.wrapping_add(1);
            }
            framed.push(f);
        }
        let mut bytes = net_wire::encode_packet(&header, &framed, 0);
        if rng.chance(0.1) {
            spoil(rng, &mut bytes, HEADER_LEN);
        }
        self.kept = bytes.clone();
        bytes
    }
}

fn me(name: &str) -> Identity {
    Identity {
        name: name.into(),
        build: 91,
        content: 0xC0FFEE,
    }
}

fn addr(last: u8, port: u16) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::new(192, 168, 1, last), port)
}

fn driving(t_ms: f64) -> OwnCar {
    OwnCar {
        position: [(t_ms / 100.0) as f32 % 500.0, 3.0, 1.0],
        rotation: [0.0, 0.0, 0.0, 1.0],
        velocity: [10.0, 0.0, 0.0],
        ..OwnCar::default()
    }
}

/// The remote cars as the race draws them: finite, in the world.
fn check_cars(session: &mut Session, now: f64) {
    for slot in 0..8 {
        if let Some(pose) = session.remote_pose(slot, now) {
            for v in pose.position {
                assert!(v.is_finite() && v.abs() < 20_000.0, "{pose:?}");
            }
            for v in pose.velocity.iter().chain(&pose.angular_velocity) {
                assert!(v.is_finite() && v.abs() < 1000.0, "{pose:?}");
            }
            let length = pose.rotation.iter().map(|v| v * v).sum::<f32>().sqrt();
            assert!((length - 1.0).abs() < 0.01, "{pose:?}");
        }
        if let Some(controls) = session.remote(slot).and_then(|r| r.controls) {
            assert!(controls.steering.abs() <= 1.0, "{controls:?}");
        }
        let _ = session.remote_link(slot, now);
        let _ = session.car_description(slot);
    }
}

/// What the readers read, written again reads the same; the rest is
/// refused, never a panic.
#[test]
fn the_readers_take_anything() {
    let mut read = 0;
    for seed in seeds(4) {
        let mut rng = Rng(seed);
        let rng = &mut rng;
        let carry = {
            let mut session = Session::host(me("Host"), "Garage", 9900, [3; 16], FAST, 0.0);
            session.set_car(b"model=SUPRA\nparts=1,2\n");
            session.create_game(GameSettings {
                name: "Host".into(),
                max_players: 4,
                laps: 2,
                ..GameSettings::default()
            });
            session.poll(1.0);
            session.carry().expect("in its game").to_text()
        };
        for _ in 0..10_000 {
            let mut liar = Liar::new(rng.next() as u32, 0);
            let mut bytes = liar.datagram(rng, 10.0);
            if rng.chance(0.5) {
                spoil(rng, &mut bytes, 0);
            }
            if let Some((header, framed)) = decode_packet(&bytes) {
                read += 1;
                assert_eq!(peek_key(&bytes), Some(header.key));
                let again = net_wire::encode_packet(&header, &framed, 0);
                assert_eq!(decode_packet(&again), Some((header, framed)));
            }
            let mut find = encode_find(&Find::Query {
                proto: PROTO,
                nonce: 1,
            });
            spoil(rng, &mut find, 0);
            let _ = decode_find(&find);
            let mut spam = car(rng, 1, 1.0).bytes().to_vec();
            spoil(rng, &mut spam, 0);
            for drag in [false, true] {
                let _ = CarSpam::decode(&spam, drag);
            }
            let mut spoiled = carry.clone().into_bytes();
            for _ in 0..=below(rng, 3) {
                let at = below(rng, spoiled.len() as u64) as usize;
                spoiled[at] = b"0123456789abcdef"[below(rng, 16) as usize];
            }
            if rng.chance(0.2) {
                spoiled.truncate(below(rng, spoiled.len() as u64) as usize);
            }
            if let Some(read) = Carry::from_text(std::str::from_utf8(&spoiled).unwrap()) {
                assert!(read.room.members.iter().any(|m| m.slot == read.room.you));
                let mut session = Session::resume(me("Host"), &read, 9, FAST, 0.0);
                session.poll(10.0);
            }
            let typed = text(rng, 40);
            let _ = host_port(&format!("port={typed}"));
            let _ = crate::net_node::parse_address(&typed);
        }
    }
    assert!(read > 1000, "{read}");
}

/// A hosting console and an honest player in its game, beside joiners who
/// say anything: both keep their seats and their connection, whatever the
/// others do, and the hosting console's list stays in its bounds. Every
/// second game is outruns, whose losers are only those its host names; in
/// two of three both consoles start themselves again at each race and each
/// way back, carried as the game carries them.
#[test]
fn a_server_keeps_its_players_among_liars() {
    let (mut raced, mut back, mut chats) = (0, 0, 0);
    let (mut again, mut asked, mut judged) = (0, 0, 0);
    for (nth, seed) in seeds(6).enumerate() {
        let (outrun, relaunch) = (nth % 2 == 1, nth % 3 != 0);
        let mut rng = Rng(seed);
        let rng = &mut rng;
        let host_at = addr(10, 9900);
        let mut honest_at = addr(20, 50_020);
        let mut host = Session::host(me("Host"), "Garage", 9900, [7; 16], FAST, 0.0);
        let mut honest = Session::join(me("Honest"), host_at, 77, FAST, 0.0);
        // The liars: an address, its nonce, and its link once welcomed.
        let mut liars: Vec<(SocketAddrV4, u32, Option<Liar>)> = Vec::new();
        // What each was told before its server started again.
        let mut told: [Vec<u32>; 3] = Default::default();
        for i in 0..3u8 {
            liars.push((addr(30 + i, 40_000), 500 + u32::from(i), None));
        }
        // The host's console and the honest one: told to start itself again
        // since when; gone until when, with its carry; its race loaded when.
        let mut leaving = [None::<f64>; 2];
        let mut away: [Option<(f64, String)>; 2] = [None, None];
        let mut loaded = [None::<f64>; 2];
        // The slots the host has named the losers of its outrun, by bit.
        let mut lost = 0u8;
        let fast = rng.chance(0.3);
        let mut to_honest: Vec<Vec<u8>> = Vec::new();
        let (mut seated, mut lines) = (false, 0);
        for step in 1..3000u32 {
            let now = f64::from(step) * 12.0;
            let now_s = now / 1000.0;
            for i in 0..2 {
                let Some((_, text)) = away[i].take_if(|(until, _)| now >= *until) else {
                    continue;
                };
                let carry = Carry::from_text(&text).expect("its own carry");
                if i == 0 {
                    host = Session::resume(me("Host"), &carry, step, FAST, now);
                    for (liar, told) in liars.iter_mut().zip(&mut told) {
                        if let Some(liar) = liar.2.take() {
                            *told = liar.told;
                        }
                    }
                } else {
                    honest_at.set_port(honest_at.port() + 1);
                    honest = Session::resume(me("Honest"), &carry, step, FAST, now);
                }
                if carry.room.phase != Phase::Room as u8 {
                    loaded[i] = Some(now + rng.uniform(0.0, 1500.0));
                }
                again += 1;
            }
            let here = [away[0].is_none(), away[1].is_none()];
            let mut out = Vec::new();
            for o in honest.poll(now).into_iter().filter(|_| here[1]) {
                if here[0] {
                    out.extend(host.on_datagram(honest_at, &o.bytes, now));
                }
            }
            for (at, nonce, liar) in liars.iter_mut().filter(|_| here[0]) {
                let mut again = false;
                match liar {
                    None if step % 25 == 0 => {
                        // A CONNECT, and again with the cookie it is given.
                        let mut connect = Connect {
                            proto: PROTO,
                            build: 91,
                            content: 0xC0FFEE,
                            nonce: *nonce,
                            cookie: 0,
                            name: text(rng, PLAYER_NAME_LEN),
                        };
                        let bytes = |connect: &Connect| {
                            let framed = Framed {
                                reliable: None,
                                message: Message::Connect(connect.clone()),
                            };
                            net_wire::encode_packet(&Header::default(), &[framed], CONNECT_LEN)
                        };
                        for answer in host.on_datagram(*at, &bytes(&connect), now) {
                            assert_eq!(answer.to, *at);
                            assert!(answer.bytes.len() <= CONNECT_LEN);
                            let (_, framed) = decode_packet(&answer.bytes).unwrap();
                            if let Message::Challenge { cookie, .. } = framed[0].message {
                                connect.cookie = cookie;
                                host.on_datagram(*at, &bytes(&connect), now);
                            }
                        }
                    }
                    None => {}
                    Some(liar) => {
                        let most = if fast { 40 } else { 2 };
                        for _ in 0..below(rng, most) {
                            let bytes = liar.datagram(rng, now_s);
                            out.extend(host.on_datagram(*at, &bytes, now));
                        }
                        // Gone, and here again, from its port or another.
                        if rng.chance(0.002) {
                            if rng.chance(0.5) {
                                at.set_port(at.port() + 1);
                            }
                            *nonce += 100;
                            again = true;
                        }
                    }
                }
                if again {
                    *liar = None;
                }
            }
            // A stranger's.
            let mut stranger = Liar::new(rng.next() as u32, 1);
            let bytes = stranger.datagram(rng, now_s);
            if here[0] {
                assert!(host.on_datagram(addr(99, 9), &bytes, now).is_empty());
                out.extend(host.poll(now));
            }
            for o in out {
                assert!(o.bytes.len() <= MAX_DATAGRAM);
                if o.to == honest_at {
                    to_honest.push(o.bytes);
                    continue;
                }
                let found = liars.iter_mut().zip(&told).find(|(l, _)| l.0 == o.to);
                let Some(((_, nonce, liar), told)) = found else {
                    continue;
                };
                let (header, framed) = decode_packet(&o.bytes).expect("the server's own");
                for f in &framed {
                    if let Message::Welcome {
                        nonce: of,
                        key,
                        slot,
                        ..
                    } = &f.message
                    {
                        if of == nonce && liar.as_ref().map_or(true, |l| l.key != *key) {
                            let mut new = Liar::new(*key, *slot);
                            new.told.extend(told);
                            *liar = Some(new);
                        }
                    }
                }
                if let Some(liar) = liar {
                    if header.key == liar.key {
                        liar.heard(&o.bytes);
                    }
                }
            }
            for bytes in to_honest.drain(..).filter(|_| here[1]) {
                honest.on_datagram(host_at, &bytes, now);
            }

            // The two play on.
            if step == 40 {
                host.set_car(b"model=SUPRA\nparts=\n");
                host.create_game(GameSettings {
                    name: "Host".into(),
                    mode: if outrun { MODE_OUTRUN } else { MODES[0] },
                    max_players: 4,
                    laps: 2,
                    ..GameSettings::default()
                });
            }
            let game = host.snapshot(now).game;
            if let Some(game) = game.as_ref().filter(|_| outrun && here[0]) {
                if game.phase == Phase::Racing && rng.chance(0.01) {
                    let slot = below(rng, 7) as u8;
                    let at_ms = (now_s * 1000.0) as u32 ^ (rng.next() as u32 >> below(rng, 32));
                    if rng.chance(0.6) {
                        host.outrun_says(Verdict::Leads(slot), at_ms);
                    } else {
                        lost |= 1 << slot;
                        host.outrun_says(Verdict::Lost(slot), at_ms);
                    }
                }
                for row in &game.results {
                    assert!((0..=10_000).contains(&row.points), "{row:?}");
                    assert!(f64::from(row.race_ms) <= now + 31_000.0, "{row:?}");
                    assert!(f64::from(row.best_lap_ms) <= now + 31_000.0, "{row:?}");
                    if row.result == RESULT_LOST {
                        judged += 1;
                        assert!(lost & (1 << row.slot) != 0, "{row:?}, named {lost:b}");
                    }
                }
            }
            if let (Some(game), true) = (&game, !seated && step % 25 == 0) {
                honest.join_game(game.id, "");
            }
            if step % 20 == 0 && game.as_ref().is_some_and(|g| g.phase == Phase::Room) {
                honest.set_ready(true);
                host.start_race();
            }
            for (i, session) in [&mut host, &mut honest].into_iter().enumerate() {
                if !here[i] {
                    continue;
                }
                for event in session.take_events() {
                    if matches!(
                        event,
                        SessionEvent::LoadRace { .. } | SessionEvent::BackToRoom
                    ) && relaunch
                    {
                        leaving[i].get_or_insert(now);
                        loaded[i] = None;
                    }
                    match event {
                        SessionEvent::LoadRace { .. } => {
                            if i == 0 {
                                lost = 0;
                            }
                            if !relaunch {
                                session.race_loaded();
                            }
                        }
                        SessionEvent::Notice {
                            notice: Notice::RestartRequested,
                            ..
                        } => {
                            assert_eq!(i, 1, "the host asked of itself");
                            asked += 1;
                            session.set_ready(true);
                        }
                        SessionEvent::RaceStart { start_ms } => {
                            assert!((start_ms - now).abs() <= 31_000.0, "{start_ms}");
                            raced += 1;
                        }
                        SessionEvent::BackToRoom => back += 1,
                        SessionEvent::Chat {
                            text, sent: false, ..
                        } => {
                            assert!(text.len() < CHAT_LEN);
                            chats += usize::from(text == "hello");
                        }
                        SessionEvent::ConnectionLost => panic!("seed {seed:#x} step {step}: lost"),
                        _ => {}
                    }
                }
                lines += session.take_log().len();
                session.set_own_car(&driving(now), now);
                if step % 100 == 0 {
                    session.finish_as(rng.next() as u8, 60_000, 30_000, 0);
                }
                if step % 500 == 250 {
                    session.chat(None, "hello");
                }
                check_cars(session, now);
                if loaded[i].take_if(|at| now >= *at).is_some() {
                    session.race_loaded();
                }
                // Gone once all it said is heard, or after its second
                // (`lan_race::departs`), for as long as a console takes.
                let settled = session.settled();
                if leaving[i].is_some_and(|since| settled || now - since >= 1000.0) {
                    leaving[i] = None;
                    if let Some(carry) = session.carry() {
                        let boot = rng.uniform(1500.0, 3500.0);
                        away[i] = Some((now + boot, carry.to_text()));
                    }
                }
            }
            if game.as_ref().is_some_and(|g| g.phase == Phase::Results) && rng.chance(0.02) {
                host.restart_race();
            }
            let theirs = honest.snapshot(now).game;
            assert!(host.snapshot(now).games.len() <= MAX_GAMES);
            if let Some(game) = &game {
                assert!(game.is_host, "seed {seed:#x} step {step}");
                assert!(game.members.len() <= 4);
                let honest_in = game.members.iter().any(|m| m.name == "Honest");
                assert!(honest_in || !seated, "seed {seed:#x} step {step}: unseated");
                seated |= honest_in && theirs.is_some();
            } else {
                assert!(step <= 41, "seed {seed:#x} step {step}: the game gone");
            }
            assert!(!seated || theirs.is_some(), "seed {seed:#x} step {step}");
        }
        assert!(seated || fast, "seed {seed:#x}: never seated");
        // Its lines go to the card: 36 s of three liars' worth.
        assert!(lines < 6000, "seed {seed:#x}: {lines} lines");
    }
    assert!(raced > 0 && back > 0 && chats > 0, "{raced} {back} {chats}");
    assert!(
        again > 0 && asked > 0 && judged > 0,
        "{again} {asked} {judged}"
    );
}

/// A joiner of a server that says anything, 48 s of it: `look` has the
/// session, now, and what it told its console, each step.
pub fn lied_to(seed: u64, mut look: impl FnMut(&mut Session, f64, &[SessionEvent])) {
    let mut rng = Rng(seed ^ 0xA5A5_0000);
    let rng = &mut rng;
    let server = addr(10, 9900);
    let mut session = Session::join(me("A"), server, 7, FAST, 0.0);
    let mut liar: Option<Liar> = None;
    for step in 1..4000u32 {
        let now = f64::from(step) * 12.0;
        for o in session.poll(now) {
            let Some((header, framed)) = decode_packet(&o.bytes) else {
                panic!("its own datagram reads");
            };
            for f in framed {
                match f.message {
                    Message::Connect(c) if liar.is_none() => {
                        let key = rng.next() as u32 | 1;
                        let mut new = Liar::new(key, 1);
                        let header = new.header(rng);
                        let welcome = Framed {
                            reliable: Some(0),
                            message: Message::Welcome {
                                nonce: c.nonce,
                                key,
                                slot: 1,
                                host_ms: 0,
                                name: "S".into(),
                            },
                        };
                        new.reliable = 1;
                        let bytes = net_wire::encode_packet(&header, &[welcome], 0);
                        session.on_datagram(server, &bytes, now);
                        liar = Some(new);
                    }
                    // The true clock, half the time: the cars need one.
                    Message::ClockSync { client_ms, .. } if rng.chance(0.5) => {
                        if let Some(liar) = &mut liar {
                            let header = liar.header(rng);
                            let framed = Framed {
                                reliable: None,
                                message: Message::ClockSync {
                                    client_ms,
                                    host_ms: now as u32,
                                },
                            };
                            let bytes = net_wire::encode_packet(&header, &[framed], 0);
                            session.on_datagram(server, &bytes, now);
                        }
                    }
                    _ => {}
                }
            }
            if let Some(liar) = &mut liar {
                if header.key == liar.key {
                    liar.ack = header.seq;
                }
            }
        }
        if let Some(liar) = &mut liar {
            for _ in 0..below(rng, 3) {
                let bytes = liar.datagram(rng, now / 1000.0);
                session.on_datagram(server, &bytes, now);
            }
        }
        session.set_own_car(&driving(now), now);
        let events = session.take_events();
        let mut lost = false;
        for event in &events {
            match event {
                SessionEvent::LoadRace { .. } => session.race_loaded(),
                SessionEvent::ConnectionLost | SessionEvent::Refused(_) => lost = true,
                _ => {}
            }
        }
        look(&mut session, now, &events);
        session.take_log();
        if step % 50 == 0 && rng.chance(0.1) {
            if let Some(carry) = session.carry() {
                session = Session::resume(me("A"), &carry, 9, FAST, now);
                liar = None;
            }
        }
        if lost {
            session = Session::join(me("A"), server, 7, FAST, now);
            liar = None;
        }
    }
}

/// No panic, no car out of the world, no start hours away, and the
/// joiner's carry reads back whenever it has one.
#[test]
fn a_joiner_survives_a_lying_server() {
    let (mut races, mut carried, mut step) = (0, 0, 0);
    for seed in seeds(6) {
        lied_to(seed, |session, now, events| {
            step += 1;
            check_cars(session, now);
            if let Some(game) = session.snapshot(now).game {
                assert!(MODES.contains(&game.settings.mode));
                assert!(game.members.iter().any(|m| m.slot == game.you));
            }
            for event in events {
                if let SessionEvent::RaceStart { start_ms } = event {
                    assert!((start_ms - now).abs() <= 30_000.0, "{start_ms}");
                    races += 1;
                }
            }
            if let Some(carry) = session.carry().filter(|_| step % 50 == 0) {
                carried += 1;
                assert_eq!(Carry::from_text(&carry.to_text()).as_ref(), Some(&carry));
            }
        });
    }
    assert!(races > 0 && carried > 0, "{races} {carried}");
    // The bound the cars are held to, for the record.
    assert!(SNAPSHOT_AHEAD_MS < 1000.0);
}
