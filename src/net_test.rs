//! LAN play's stage 0 test on the console (item 203): Developer >
//! Streaming > LAN test's Host or Join over real sockets, before any of the
//! LAN screens exist. `main.rs` starts it after `net_vita::init`, pumps it
//! once a frame and writes its lines to the run log; `netpeer` on a PC is
//! the other side.
//!
//! Host: the server's port (UDP 9900) and the finder's (UDP 9999), the
//! server answering the list's broadcast and relaying every car. Join: the
//! finder asks the limited broadcast and the subnet's every 3 s and joins
//! the first server that answers, then reads the host's clock. Each car
//! heard is counted by slot; nothing is drawn yet (stage 2). Direct: the
//! same join to an address typed on the console (a server over the
//! internet, its port forwarded). A refused or lost join tries again after
//! [`RETRY_MS`]. List: the finder alone, for the main menu's LAN server list
//! (`UI_PC_LAN_ServerSelect.fng`), whose pick starts a Direct join;
//! [`LanTest::screen`] is what that screen shows.

use crate::net_clock::Clock;
use crate::net_node::{Client, ClientState, Event, Finder, Identity, Outgoing, Server};
use crate::net_wire::{CarBlock, Member, Refusal, MAX_SLOTS};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};

/// A status line in the run log this often.
pub const STATUS_EVERY_MS: f64 = 2000.0;
/// A refused or lost join waits this long before it tries again.
pub const RETRY_MS: f64 = 3000.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Host,
    Join,
    Direct(SocketAddrV4),
    /// The servers found, none joined (the main menu's server list).
    List,
}

/// The LAN server list's screen as a session stands: its title (`None`
/// keeps the package's "LAN Server Select"), its rows' two columns (Name,
/// Racers) and, while listing, the address behind each row.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LanScreen {
    pub title: Option<String>,
    pub rows: Vec<(String, String)>,
    pub servers: Vec<SocketAddrV4>,
}

/// The list's names cut to 12 (`tools/research-net`, the server list).
pub const LISTED_NAME_CHARS: usize = 12;

/// A refusal's line: the original's words where it has them (English.bin's
/// "This game session is full.", "This game has already started.",
/// "Incorrect password entered."), ours for the rest.
pub fn refusal_line(refusal: Refusal) -> &'static str {
    match refusal {
        Refusal::Full => "This game session is full.",
        Refusal::Started => "This game has already started.",
        Refusal::Password => "Incorrect password entered.",
        Refusal::Version => "The server runs another version of the game.",
        Refusal::Content => "The server has other game data.",
        Refusal::Kicked => "Kicked by the host.",
        Refusal::Closed => "The server closed.",
        Refusal::Busy => "The server is busy.",
    }
}

/// Where it listens: the console's ports, or a test's.
#[derive(Clone, Copy, Debug)]
pub struct Ports {
    pub bind: Ipv4Addr,
    pub game: u16,
    pub find: u16,
}

impl Ports {
    pub const CONSOLE: Ports = Ports {
        bind: Ipv4Addr::UNSPECIFIED,
        game: crate::net_wire::SERVER_PORT,
        find: crate::net_wire::DISCOVERY_PORT,
    };
}

pub struct LanTest {
    pub mode: Mode,
    game: UdpSocket,
    finds: Option<UdpSocket>,
    server: Option<Server>,
    finder: Option<Finder>,
    client: Option<Client>,
    broadcasts: Vec<Ipv4Addr>,
    me: Identity,
    nonce: u32,
    retry_at_ms: f64,
    pub clock: Clock,
    pub cars: [u64; MAX_SLOTS],
    last_status_ms: f64,
    pub errors: u64,
    /// A joiner's room, from the server's ROOM.
    room: Vec<Member>,
    /// Why the last join ended, until the next one connects.
    problem: Option<String>,
    /// The name this console's server goes by.
    server_name: String,
}

fn send(socket: &UdpSocket, out: Vec<Outgoing>, errors: &mut u64) {
    for o in out {
        if socket.send_to(&o.bytes, o.to).is_err() {
            *errors += 1;
        }
    }
}

/// Every datagram waiting on a non-blocking socket.
fn drain(socket: &UdpSocket, errors: &mut u64) -> Vec<(SocketAddrV4, Vec<u8>)> {
    let mut out = Vec::new();
    let mut buf = [0u8; 2048];
    loop {
        match socket.recv_from(&mut buf) {
            Ok((n, SocketAddr::V4(from))) => out.push((from, buf[..n].to_vec())),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
            Err(_) => {
                *errors += 1;
                break;
            }
        }
    }
    out
}

fn bound(ip: Ipv4Addr, port: u16) -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind((ip, port))?;
    socket.set_nonblocking(true)?;
    socket.set_broadcast(true)?;
    Ok(socket)
}

impl LanTest {
    /// `broadcasts`: where the finder asks (the limited broadcast and the
    /// subnet's). `secret` and `nonce`: unpredictable, from the caller.
    pub fn start(
        mode: Mode,
        me: Identity,
        server_name: &str,
        ports: Ports,
        broadcasts: Vec<Ipv4Addr>,
        secret: [u8; 16],
        nonce: u32,
    ) -> std::io::Result<Self> {
        let (game, finds, server, finder) = match mode {
            Mode::Host => (
                bound(ports.bind, ports.game)?,
                Some(bound(ports.bind, ports.find)?),
                Some(Server::new(me.clone(), server_name, ports.game, secret)),
                None,
            ),
            Mode::Join | Mode::List => {
                let mut finder = Finder::new(nonce);
                finder.port = ports.find;
                (bound(ports.bind, 0)?, None, None, Some(finder))
            }
            Mode::Direct(_) => (bound(ports.bind, 0)?, None, None, None),
        };
        Ok(LanTest {
            mode,
            game,
            finds,
            server,
            finder,
            client: None,
            broadcasts,
            me,
            nonce,
            retry_at_ms: f64::NEG_INFINITY,
            clock: Clock::new(),
            cars: [0; MAX_SLOTS],
            last_status_ms: f64::NEG_INFINITY,
            errors: 0,
            room: Vec::new(),
            problem: None,
            server_name: crate::net_wire::wire_name(
                server_name,
                crate::net_wire::SERVER_NAME_LEN + 1,
            ),
        })
    }

    /// The host's own car, or this joiner's, sent at the next pump.
    pub fn set_own_car(&mut self, block: CarBlock) {
        if let Some(server) = self.server.as_mut() {
            server.set_own_car(block);
        } else if let Some(client) = self.client.as_mut() {
            client.set_own_car(block);
        }
    }

    /// The host's clock now (this console's own when hosting), once known.
    pub fn host_ms(&self, now_ms: f64) -> Option<f64> {
        match self.mode {
            Mode::Host => Some(now_ms),
            Mode::Join | Mode::Direct(_) | Mode::List => self.clock.host_ms(now_ms),
        }
    }

    /// One frame: every datagram in, every answer out. Returns the lines
    /// for the run log: each event, and a status line every 2 s.
    pub fn pump(&mut self, now_ms: f64) -> Vec<String> {
        let mut lines = Vec::new();
        let mut events = Vec::new();
        if let Some(finds) = &self.finds {
            for (from, bytes) in drain(finds, &mut self.errors) {
                if let Some(advert) = self.server.as_mut().and_then(|s| s.on_find(from, &bytes)) {
                    send(finds, vec![advert], &mut self.errors);
                }
            }
        }
        for (from, bytes) in drain(&self.game, &mut self.errors) {
            if crate::net_node::is_find(&bytes) {
                if let Some(finder) = self.finder.as_mut() {
                    finder.on_advert(from, &bytes, now_ms);
                }
            } else if let Some(server) = self.server.as_mut() {
                let out = server.on_datagram(from, &bytes, now_ms);
                send(&self.game, out, &mut self.errors);
            } else if let Some(client) = self.client.as_mut() {
                let out = client.on_datagram(from, &bytes, now_ms);
                send(&self.game, out, &mut self.errors);
            }
        }
        if let Some(server) = self.server.as_mut() {
            let out = server.poll(now_ms);
            send(&self.game, out, &mut self.errors);
            events.extend(server.take_events());
        }
        if self.client.is_none() {
            let ready = now_ms >= self.retry_at_ms && self.mode != Mode::List;
            if let Some(finder) = self.finder.as_mut() {
                let out = finder.poll(now_ms, &self.broadcasts);
                send(&self.game, out, &mut self.errors);
                if let Some(first) = finder.servers(now_ms).first().cloned().filter(|_| ready) {
                    lines.push(format!(
                        "found \"{}\" at {} ({} racers); joining",
                        first.name, first.addr, first.players
                    ));
                    self.client =
                        Some(Client::new(self.me.clone(), first.addr, self.nonce, now_ms));
                }
            } else if let (Mode::Direct(to), true) = (self.mode, ready) {
                lines.push(format!("joining {to}"));
                self.client = Some(Client::new(self.me.clone(), to, self.nonce, now_ms));
            }
        }
        if let Some(client) = self.client.as_mut() {
            let out = client.poll(now_ms);
            send(&self.game, out, &mut self.errors);
            events.extend(client.take_events());
            // A refused or lost join looks again.
            if matches!(
                client.state,
                ClientState::Refused(_) | ClientState::Lost | ClientState::Closed
            ) {
                self.problem = Some(match client.state {
                    ClientState::Refused(refusal) => refusal_line(refusal).to_string(),
                    ClientState::Closed => "The server closed.".to_string(),
                    _ => "The connection has been lost".to_string(),
                });
                self.room.clear();
                self.client = None;
                self.clock = Clock::new();
                self.retry_at_ms = now_ms + RETRY_MS;
                self.nonce = self
                    .nonce
                    .wrapping_mul(747_796_405)
                    .wrapping_add(2_891_336_453)
                    | 1;
                let port = self.finder_port();
                if let Some(finder) = self.finder.as_mut() {
                    *finder = Finder::new(self.nonce);
                    finder.port = port;
                }
            }
        }
        for event in events {
            match event {
                Event::Car { spam, .. } => self.cars[spam.header().driver as usize] += 1,
                Event::ClockSample {
                    sent_ms,
                    host_ms,
                    received_ms,
                } => self.clock.sample(sent_ms, host_ms, received_ms),
                Event::Room(members) => {
                    lines.push(format!(
                        "room: {}",
                        members
                            .iter()
                            .map(|m| format!("{} {}", m.slot, m.name))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                    self.room = members;
                }
                Event::Connected { slot } => {
                    self.problem = None;
                    lines.push(format!("{:?}", Event::Connected { slot }));
                }
                other => lines.push(format!("{other:?}")),
            }
        }
        if now_ms - self.last_status_ms >= STATUS_EVERY_MS {
            self.last_status_ms = now_ms;
            lines.push(self.status(now_ms));
        }
        lines
    }

    fn finder_port(&self) -> u16 {
        self.finder
            .as_ref()
            .map_or(crate::net_wire::DISCOVERY_PORT, |f| f.port)
    }

    /// One line: the mode, the players, each link's round trip and loss,
    /// the cars heard by slot.
    pub fn status(&self, now_ms: f64) -> String {
        let ms = |v: Option<f64>| v.map_or("-".to_string(), |v| format!("{v:.0}"));
        let links = match (&self.server, &self.client) {
            (Some(server), _) => {
                let links: Vec<String> = server
                    .links()
                    .into_iter()
                    .map(|(slot, rtt, loss)| format!("{slot}:{}ms/{:.0}%", ms(rtt), loss * 100.0))
                    .collect();
                format!(
                    "host, {} players [{}] {:?}",
                    server.players(),
                    links.join(" "),
                    server.stats
                )
            }
            (None, Some(client)) => format!(
                "{:?} to {}, rtt {}ms loss {:.0}%, clock {}",
                client.state,
                client.server,
                ms(client.rtt_ms()),
                client.loss() * 100.0,
                ms(self.clock.offset_ms())
            ),
            (None, None) => match self.mode {
                Mode::Direct(to) => format!("waiting to join {to}"),
                Mode::List => "listing LAN servers".to_string(),
                _ => "looking for LAN servers".to_string(),
            },
        };
        format!(
            "t {:.1} s, {links}, cars {:?}, errors {}",
            now_ms / 1000.0,
            self.cars,
            self.errors
        )
    }

    /// What the server list's screen shows (ours past the list itself,
    /// standing in for the lobby and room screens until stage 1's): while
    /// listing, each server found, its name cut to 12 and its racers; while
    /// hosting, "Hosting" and the room with each joiner's round trip; while
    /// joining, the address and then the room, or why the last try ended.
    pub fn screen(&mut self, now_ms: f64) -> LanScreen {
        let ms = |rtt: Option<f64>| rtt.map_or("-".to_string(), |v| format!("{v:.0} ms"));
        if let Some(server) = &self.server {
            let links = server.links();
            let rows = server
                .room()
                .into_iter()
                .map(|m| {
                    let ping = match m.slot {
                        0 => "host".to_string(),
                        slot => ms(links
                            .iter()
                            .find(|(s, _, _)| *s == slot)
                            .and_then(|(_, rtt, _)| *rtt)),
                    };
                    (m.name, ping)
                })
                .collect();
            return LanScreen {
                title: Some(format!("Hosting {}", self.server_name)),
                rows,
                servers: Vec::new(),
            };
        }
        if let Some(client) = &self.client {
            let title = match client.state {
                ClientState::Connected { .. } if !client.server_name.is_empty() => {
                    format!("Joined {}", client.server_name)
                }
                ClientState::Connected { .. } => format!("Joined {}", client.server),
                _ => format!("Joining {}", client.server),
            };
            let rtt = ms(client.rtt_ms());
            let rows = self
                .room
                .iter()
                .map(|m| {
                    let ping = if m.slot == 0 {
                        rtt.clone()
                    } else {
                        String::new()
                    };
                    (m.name.clone(), ping)
                })
                .collect();
            return LanScreen {
                title: Some(title),
                rows,
                servers: Vec::new(),
            };
        }
        match self.mode {
            Mode::List | Mode::Join => {
                let found: Vec<_> = self
                    .finder
                    .as_mut()
                    .map(|f| f.servers(now_ms).to_vec())
                    .unwrap_or_default();
                LanScreen {
                    title: None,
                    rows: found
                        .iter()
                        .map(|s| {
                            (
                                s.name.chars().take(LISTED_NAME_CHARS).collect(),
                                s.players.to_string(),
                            )
                        })
                        .collect(),
                    servers: found.iter().map(|s| s.addr).collect(),
                }
            }
            Mode::Direct(to) => LanScreen {
                title: Some(match &self.problem {
                    Some(problem) => format!("{problem} Retrying {to}"),
                    None => format!("Joining {to}"),
                }),
                rows: Vec::new(),
                servers: Vec::new(),
            },
            Mode::Host => LanScreen::default(),
        }
    }

    /// Leaving: SERVERQUIT or CLIENTQUIT, at once.
    pub fn close(&mut self, now_ms: f64) {
        let out = match (self.server.as_mut(), self.client.as_mut()) {
            (Some(server), _) => server.close(now_ms),
            (None, Some(client)) => client.quit(now_ms),
            _ => Vec::new(),
        };
        send(&self.game, out, &mut self.errors);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_wire::Pose;
    use std::time::{Duration, Instant};

    /// A host and a joiner on this machine's loopback, on their own ports:
    /// the joiner finds the host by its query, joins, hears the host's
    /// clock and car, and the host hears the joiner's.
    #[test]
    fn a_host_and_a_joiner_meet_over_real_sockets() {
        let me = |name: &str| Identity {
            name: name.into(),
            build: 1,
            content: 2,
        };
        let ports = Ports {
            bind: Ipv4Addr::LOCALHOST,
            game: 39_900,
            find: 39_999,
        };
        let mut host = LanTest::start(
            Mode::Host,
            me("Host"),
            "Test",
            ports,
            Vec::new(),
            [5; 16],
            1,
        )
        .unwrap();
        let mut join = LanTest::start(
            Mode::Join,
            me("Joiner"),
            "",
            ports,
            vec![Ipv4Addr::LOCALHOST],
            [0; 16],
            77,
        )
        .unwrap();
        let started = Instant::now();
        let mut lines = Vec::new();
        let car = |time_ms: u32| CarBlock {
            time_ms,
            pose: Some(Pose {
                rotation: [0.0, 0.0, 0.0, 1.0],
                ..Pose::default()
            }),
            ..CarBlock::default()
        };
        while started.elapsed() < Duration::from_millis(3000) {
            let now = started.elapsed().as_secs_f64() * 1000.0;
            host.set_own_car(car(now as u32));
            if let Some(h) = join.host_ms(now) {
                join.set_own_car(car(h as u32));
            }
            lines.extend(host.pump(now));
            lines.extend(join.pump(now));
            std::thread::sleep(Duration::from_millis(5));
        }
        let text = lines.join("\n");
        assert!(text.contains("found \"Test\" at 127.0.0.1:39900"), "{text}");
        assert!(
            text.contains("Joined { slot: 1, name: \"Joiner\" }"),
            "{text}"
        );
        assert!(join.clock.offset_ms().is_some(), "{text}");
        assert!(join.cars[0] > 20, "{:?}", join.cars);
        assert!(host.cars[1] > 20, "{:?}", host.cars);
        assert_eq!((host.errors, join.errors), (0, 0));
        join.close(3000.0);
        std::thread::sleep(Duration::from_millis(20));
        let after = host.pump(3020.0).join("\n");
        assert!(after.contains("Left { slot: 1, reason: Quit }"), "{after}");
    }

    /// A join to a typed address: no finder, the server at the address
    /// joined; with nobody there, it waits and tries again after
    /// [`RETRY_MS`].
    #[test]
    fn a_typed_address_joins_and_an_empty_one_retries() {
        let me = |name: &str| Identity {
            name: name.into(),
            build: 1,
            content: 2,
        };
        let ports = Ports {
            bind: Ipv4Addr::LOCALHOST,
            game: 39_901,
            find: 39_998,
        };
        let typed = SocketAddrV4::new(Ipv4Addr::LOCALHOST, ports.game);
        let mut host = LanTest::start(
            Mode::Host,
            me("Host"),
            "Test",
            ports,
            Vec::new(),
            [6; 16],
            1,
        )
        .unwrap();
        let mut direct = LanTest::start(
            Mode::Direct(typed),
            me("Typed"),
            "",
            ports,
            Vec::new(),
            [0; 16],
            99,
        )
        .unwrap();
        let started = Instant::now();
        let mut lines = Vec::new();
        while started.elapsed() < Duration::from_millis(1500) {
            let now = started.elapsed().as_secs_f64() * 1000.0;
            lines.extend(host.pump(now));
            lines.extend(direct.pump(now));
            std::thread::sleep(Duration::from_millis(5));
        }
        let text = lines.join("\n");
        assert!(text.contains("joining 127.0.0.1:39901"), "{text}");
        assert!(
            text.contains("Joined { slot: 1, name: \"Typed\" }"),
            "{text}"
        );
        assert!(direct.clock.offset_ms().is_some(), "{text}");
        // Nobody at the address: CONNECTs for 5 s, lost, a 3 s wait, again.
        let nobody = SocketAddrV4::new(Ipv4Addr::LOCALHOST, 39_902);
        let mut alone = LanTest::start(
            Mode::Direct(nobody),
            me("Alone"),
            "",
            ports,
            Vec::new(),
            [0; 16],
            3,
        )
        .unwrap();
        let mut lines = Vec::new();
        for step in 0..=1000 {
            lines.extend(alone.pump(step as f64 * 10.0));
        }
        let joins: Vec<&String> = lines.iter().filter(|l| l.starts_with("joining")).collect();
        assert_eq!(joins.len(), 2, "{lines:?}");
        assert!(lines.iter().any(|l| l == "Lost"), "{lines:?}");
        // Between tries the screen says why.
        let mut waiting = LanTest::start(
            Mode::Direct(nobody),
            me("Alone"),
            "",
            ports,
            Vec::new(),
            [0; 16],
            5,
        )
        .unwrap();
        for step in 0..=550 {
            waiting.pump(step as f64 * 10.0);
        }
        assert_eq!(
            waiting.screen(5500.0).title.as_deref(),
            Some("The connection has been lost Retrying 127.0.0.1:39902")
        );
    }

    /// The main menu's server list: List finds the host and joins nothing,
    /// its row the server's name cut to 12 and its racers; the pick's
    /// Direct join shows on both screens.
    #[test]
    fn the_server_list_lists_and_its_pick_joins() {
        let me = |name: &str| Identity {
            name: name.into(),
            build: 1,
            content: 2,
        };
        let ports = Ports {
            bind: Ipv4Addr::LOCALHOST,
            game: 39_903,
            find: 39_997,
        };
        let mut host = LanTest::start(
            Mode::Host,
            me("Vita 12"),
            "Docks garage 2",
            ports,
            Vec::new(),
            [7; 16],
            1,
        )
        .unwrap();
        let mut list = LanTest::start(
            Mode::List,
            me("Lister"),
            "",
            ports,
            vec![Ipv4Addr::LOCALHOST],
            [0; 16],
            91,
        )
        .unwrap();
        let started = Instant::now();
        let mut lines = Vec::new();
        let mut shown = LanScreen::default();
        while started.elapsed() < Duration::from_millis(1500) {
            let now = started.elapsed().as_secs_f64() * 1000.0;
            lines.extend(host.pump(now));
            lines.extend(list.pump(now));
            shown = list.screen(now);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!lines.iter().any(|l| l.contains("joining")), "{lines:?}");
        assert_eq!(shown.title, None);
        assert_eq!(
            shown.rows,
            vec![("Docks garage".to_string(), "1".to_string())]
        );
        let to = shown.servers[0];
        assert_eq!(to, SocketAddrV4::new(Ipv4Addr::LOCALHOST, 39_903));
        let ports = Ports {
            find: 39_996,
            ..ports
        };
        let mut pick = LanTest::start(
            Mode::Direct(to),
            me("Picker"),
            "",
            Ports { game: 0, ..ports },
            Vec::new(),
            [0; 16],
            93,
        )
        .unwrap();
        let started = Instant::now();
        while started.elapsed() < Duration::from_millis(1500) {
            let now = started.elapsed().as_secs_f64() * 1000.0;
            host.pump(now);
            pick.pump(now);
            std::thread::sleep(Duration::from_millis(5));
        }
        let now = started.elapsed().as_secs_f64() * 1000.0;
        let hosting = host.screen(now);
        assert_eq!(hosting.title.as_deref(), Some("Hosting Docks garage"));
        assert_eq!(hosting.rows.len(), 2, "{hosting:?}");
        assert_eq!(hosting.rows[0], ("Vita 12".to_string(), "host".to_string()));
        assert_eq!(hosting.rows[1].0, "Picker");
        assert!(hosting.rows[1].1.ends_with(" ms"), "{hosting:?}");
        let joined = pick.screen(now);
        assert_eq!(joined.title.as_deref(), Some("Joined Docks garage"));
        assert_eq!(joined.rows.len(), 2, "{joined:?}");
    }
}
