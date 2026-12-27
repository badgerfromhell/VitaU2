//! The LAN server and its joiners, without sockets (item 203): the finder's
//! broadcast, the connection with its cookie, the room, and the server as
//! the hub that relays every car.
//!
//! The original's LAN: the list asks the network every 3 s (`0x4FB847`,
//! DirtySock's advert module on UDP 9999, `0x750190`); "Host LAN Server"
//! runs EA's lobby (`server.dll`, which `server.cfg` calls the LAN server)
//! on the hosting PC, listening on its real interface (`ADDR=%%bind(..)`),
//! so it took any connection that reached it; in a race the host relays
//! each car's CARSPAM to the others when its stamp is newer (`0x5895C0`).
//! The port keeps that shape on one UDP port (`net_wire::SERVER_PORT`): the
//! finder lists only what answers a broadcast, so only the LAN's servers,
//! and a server takes whoever reaches its port, typed as an address
//! (`parse_address`; the Author, 2026-12-19, `tools/research-lan/REPORT.md`).
//!
//! The server never takes a slot for a CONNECT it has not seen come back
//! with its cookie (a keyed hash of the joiner's address and the time), so a
//! forged source costs it nothing; a first CONNECT is padded past every
//! answer, so it cannot amplify; CONNECTs are rate-limited per address.
//!
//! Sans-IO: the caller owns the sockets and the clock and routes datagrams
//! (`is_find` tells the finder's from the game's); the tests run whole
//! sessions over a simulated network.
//!
//! The games on a server are `net_session`'s: this layer hands it every
//! message it does not handle itself ([`Event::Message`]), sends its
//! answers ([`Server::send_to`]) and relays each car by the routes it sets
//! ([`Server::set_route`]): a CARSPAM from a peer is taken only for the
//! driver number its route names, newest first, answered with a
//! CARSPAMCLOCKSYNC (`0x588220`) and forwarded unread to the peers its
//! route lists (`0x5895C0`). With no routes set (stage 0's test), every car
//! goes to every peer, its driver number the peer's slot.

use crate::net_link::Link;
use crate::net_wire::{
    self, Advert, CarBlock, Connect, Find, Framed, Header, Member, Message, RawSpam, Refusal,
    CONNECT_LEN, DISCOVERY_PORT, MAX_PEERS, MAX_SLOTS, PLAYER_NAME_LEN, PROTO, SERVER_NAME_LEN,
    SERVER_PORT,
};
use std::net::{Ipv4Addr, SocketAddrV4};

/// The finder's query, every 3 s (`0x4FB847`, 3.0 at `0x787ADC`).
pub const FIND_EVERY_MS: f64 = 3000.0;
/// A listed server unheard for three queries leaves the list.
pub const SERVER_GONE_MS: f64 = 9000.0;
/// A joiner's CONNECT, every 250 ms (`tools/research-net` Q4)...
pub const CONNECT_EVERY_MS: f64 = 250.0;
/// ...for up to 5 s.
pub const CONNECT_GIVE_UP_MS: f64 = 5000.0;
/// A silent peer dropped in the lobby: the original's LAN server pings
/// every 20 s and waits 30 for the answer (`server.cfg` PINGTIME,
/// PINGWAIT).
pub const LOBBY_SILENCE_MS: f64 = 50_000.0;
/// A silent peer dropped from a game session, either way: the host drops a
/// peer and a client the host after 20 s with no message of any kind
/// (`0x7A0E4C`; the host's `0x58EF35`, the client's `0x58BEF0`), with a
/// KEEPALIVE every second (`0x7A0E48`). The stage 0 session is a game
/// session: its default.
pub const PEER_SILENCE_MS: f64 = 20_000.0;
/// In the lobby and a room a silent peer goes sooner, so a console gone
/// does not hold a seat (ours, the Author's 10 s; a join's timeout is the
/// same, `net_session::JOIN_TIMEOUT_MS`).
pub const ROOM_SILENCE_MS: f64 = 10_000.0;
/// A console starting itself again for a race's load, or for the room
/// after one, is silent 10 to 25 s: what either side waits then, and how
/// long the console back first keeps asking (ours: the original keeps one
/// process through the load).
pub const RELAUNCH_SILENCE_MS: f64 = 30_000.0;
/// A joiner's CLOCKSYNC while connected (`net_clock`'s cadence).
pub const CLOCK_EVERY_MS: f64 = 1000.0;
/// CONNECTs per second from one address, and their burst.
const CONNECT_RATE: f64 = 4.0;
const CONNECT_BURST: f64 = 8.0;
/// A held slot's port: nothing comes from it, nothing goes to it. Its
/// address stays, so its seat still counts as that address's
/// ([`MAX_PER_ADDRESS`]).
const NO_PORT: u16 = 0;
/// Addresses the rate limit remembers.
const RATE_ENTRIES: usize = 256;
/// Joiners from one address at most: consoles behind one router share
/// theirs, a game's five joiners at the most, each with two seats while it
/// starts itself again, until its REJOIN. This machine's own (a test's) are
/// not counted.
const MAX_PER_ADDRESS: usize = 2 * (MAX_SLOTS - 1);
/// Servers the list holds at most.
const MAX_LISTED: usize = 64;
/// A joiner's CARSPAM is taken stamped this far past the server's clock at
/// most. The receivers refuse one past theirs + 0.4 s (`0x7A56B8`); taken
/// here it would be its slot's newest, and every later car of that driver
/// stale (ours).
const STAMP_AHEAD_MS: f64 = 1000.0;
/// What the server hears of one joiner, a second, and its burst: messages
/// of any kind (a player sends about 70), and reliable ones delivered (a
/// player a few, its car's description four). Past it the joiner's
/// datagrams are dropped as though lost, so it resends them (ours).
const HEARD_RATE: f64 = 1000.0;
const HEARD_BURST: f64 = 2000.0;
const ASKED_RATE: f64 = 20.0;
const ASKED_BURST: f64 = 128.0;
/// A cookie is good for its 10 s and the next.
const COOKIE_MS: f64 = 10_000.0;

/// What a player in this session is: its name and what it runs.
#[derive(Clone, Debug)]
pub struct Identity {
    pub name: String,
    /// The build (`BUILD_LABEL`'s number); a joiner on another is refused.
    pub build: u32,
    /// The data's fingerprint (the cook); a joiner on another is refused.
    pub content: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Outgoing {
    pub to: SocketAddrV4,
    pub bytes: Vec<u8>,
}

/// Why a player left.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Leave {
    Quit = 1,
    Silent = 2,
    Stuck = 3,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Event {
    /// A joiner's: the server took it, in this slot.
    Connected {
        slot: u8,
    },
    /// A joiner's: the server said no.
    Refused(Refusal),
    /// A joiner's: no answer, or the server fell silent.
    Lost,
    /// A joiner's: the server closed.
    Closed,
    Joined {
        slot: u8,
        name: String,
    },
    Left {
        slot: u8,
        reason: Leave,
    },
    Room(Vec<Member>),
    /// A car's CARSPAM: on the server `from` is the peer's slot, on a
    /// joiner 0 (the server relayed it).
    Car {
        from: u8,
        spam: RawSpam,
    },
    /// A message this layer leaves to the session (`net_session`): the
    /// games, the room and the race's. `slot` is the sender's on the
    /// server, 0 on a joiner.
    Message {
        slot: u8,
        message: Message,
    },
    /// One clock exchange, for `net_clock::Clock::sample` or
    /// `net_clock::SyncClock::sample`: CLOCKSYNC's, or CARSPAMCLOCKSYNC's.
    ClockSample {
        sent_ms: f64,
        host_ms: f64,
        received_ms: f64,
    },
}

/// Whether a datagram is the finder's (else the game's).
pub fn is_find(bytes: &[u8]) -> bool {
    bytes.starts_with(b"NU2D")
}

/// What was typed in the server name box, when it is an address: a dotted
/// IPv4 address, with or without `:port`, or a host name with `:port` (a
/// name alone stays a server name).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Typed {
    Address(SocketAddrV4),
    Name(String, u16),
}

pub fn parse_address(text: &str) -> Option<Typed> {
    let text = text.trim();
    let (host, port) = match text.rsplit_once(':') {
        Some((host, port)) => {
            let port: u16 = port.parse().ok().filter(|&p| p != 0)?;
            (host, Some(port))
        }
        None => (text, None),
    };
    let dotted = host.split('.').count() == 4
        && host
            .split('.')
            .all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    if dotted {
        let ip: Ipv4Addr = host.parse().ok()?;
        return Some(Typed::Address(SocketAddrV4::new(
            ip,
            port.unwrap_or(SERVER_PORT),
        )));
    }
    let port = port?;
    let hostname = (1..=253).contains(&host.len())
        && host
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'.' || b == b'-')
        && host.bytes().any(|b| b.is_ascii_alphabetic())
        && !host.starts_with(['.', '-'])
        && !host.ends_with(['.', '-']);
    hostname.then(|| Typed::Name(host.to_string(), port))
}

/// An address as the run log has it, a file its player may hand on: one of
/// the player's own network whole, a public one without its last two
/// numbers (ours).
pub fn logged(address: SocketAddrV4) -> String {
    let ip = address.ip();
    if ip.is_private() || ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
        return address.to_string();
    }
    let [a, b, ..] = ip.octets();
    format!("{a}.{b}.x.x:{}", address.port())
}

/// The same of what was typed in the server name box: a server's name, or
/// an address, a mistyped one too.
pub fn logged_typed(text: &str) -> String {
    match parse_address(text) {
        Some(Typed::Address(to)) => logged(to),
        Some(Typed::Name(..)) => "a host's name".to_string(),
        None => {
            let dotted = text
                .split(|c: char| !c.is_ascii_digit() && c != '.')
                .any(|part| part.split('.').filter(|n| !n.is_empty()).count() >= 4);
            if dotted {
                "an address not read".to_string()
            } else {
                format!("\"{text}\"")
            }
        }
    }
}

// ---------------------------------------------------------------------------
// The finder: the server list's broadcast.

#[derive(Clone, Debug, PartialEq)]
pub struct Listed {
    pub addr: SocketAddrV4,
    pub name: String,
    pub players: u8,
    pub games: u8,
    pub build: u32,
    pub proto: u16,
    pub seen_ms: f64,
}

pub struct Finder {
    /// The port asked (the original's 9999; another in a test).
    pub port: u16,
    nonce: u32,
    last_query_ms: f64,
    servers: Vec<Listed>,
}

impl Finder {
    pub fn new(nonce: u32) -> Self {
        Finder {
            port: DISCOVERY_PORT,
            nonce,
            last_query_ms: f64::NEG_INFINITY,
            servers: Vec::new(),
        }
    }

    /// The query when it is due, to each broadcast address (the limited
    /// one and the subnet's: some networks pass only one).
    pub fn poll(&mut self, now_ms: f64, broadcasts: &[Ipv4Addr]) -> Vec<Outgoing> {
        if now_ms - self.last_query_ms < FIND_EVERY_MS {
            return Vec::new();
        }
        self.last_query_ms = now_ms;
        let bytes = net_wire::encode_find(&Find::Query {
            proto: PROTO,
            nonce: self.nonce,
        });
        broadcasts
            .iter()
            .map(|&ip| Outgoing {
                to: SocketAddrV4::new(ip, self.port),
                bytes: bytes.clone(),
            })
            .collect()
    }

    pub fn on_advert(&mut self, from: SocketAddrV4, bytes: &[u8], now_ms: f64) {
        let Some(Find::Advert(a)) = net_wire::decode_find(bytes) else {
            return;
        };
        if a.nonce != self.nonce || a.port == 0 {
            return;
        }
        let addr = SocketAddrV4::new(*from.ip(), a.port);
        let listed = Listed {
            addr,
            name: a.name,
            players: a.players,
            games: a.games,
            build: a.build,
            proto: a.proto,
            seen_ms: now_ms,
        };
        let full = self.servers.len() >= MAX_LISTED;
        match self.servers.iter_mut().find(|s| s.addr == addr) {
            Some(known) => *known = listed,
            None if full => {}
            None => self.servers.push(listed),
        }
    }

    /// The servers heard lately, in the order first heard.
    pub fn servers(&mut self, now_ms: f64) -> &[Listed] {
        self.servers.retain(|s| now_ms - s.seen_ms < SERVER_GONE_MS);
        &self.servers
    }
}

// ---------------------------------------------------------------------------
// The LAN server.

/// What the other side may still say now ([`HEARD_RATE`], [`ASKED_RATE`]).
struct Budget {
    heard: f64,
    asked: f64,
    at_ms: f64,
}

impl Budget {
    fn new(now_ms: f64) -> Self {
        Budget {
            heard: HEARD_BURST,
            asked: ASKED_BURST,
            at_ms: now_ms,
        }
    }

    fn open(&mut self, now_ms: f64) -> bool {
        let seconds = ((now_ms - self.at_ms) / 1000.0).max(0.0);
        self.at_ms = now_ms;
        self.heard = (self.heard + seconds * HEARD_RATE).min(HEARD_BURST);
        self.asked = (self.asked + seconds * ASKED_RATE).min(ASKED_BURST);
        self.heard >= 1.0 && self.asked >= 1.0
    }

    /// A datagram's messages, one at the least, and the unreliable ones.
    fn cost(messages: &[Framed]) -> (usize, usize) {
        let unreliable = messages.iter().filter(|f| f.reliable.is_none()).count();
        (messages.len().max(1), unreliable)
    }

    /// A datagram heard: the reliable messages it `delivered` (its own, or
    /// ones its own let go) asked, the rest only heard.
    fn spend(&mut self, heard: usize, delivered: usize, unreliable: usize) {
        self.heard -= heard as f64;
        self.asked -= delivered.saturating_sub(unreliable) as f64;
    }
}

struct Peer {
    addr: SocketAddrV4,
    link: Link,
    budget: Budget,
    name: String,
    nonce: u32,
    /// The newest CARSPAM's sim time heard from this slot (`+0x26C`).
    newest_car: Option<f32>,
    /// The driver number its CARSPAM must carry.
    driver: u8,
    /// The peers its cars go to, a bit a slot.
    relay: u32,
    /// Its own silence allowed ([`Server::set_silence`]), else the
    /// server's.
    silence_ms: Option<f64>,
}

#[derive(Default, Debug, Clone, Copy)]
pub struct ServerStats {
    pub bad: u64,
    pub challenged: u64,
    pub limited: u64,
    pub refused: u64,
    pub forged: u64,
    /// Datagrams of a joiner past its budget.
    pub flooded: u64,
}

pub struct Server {
    me: Identity,
    pub name: String,
    port: u16,
    secret: [u8; 16],
    keys_made: u64,
    /// Slot 0 is the server's own player, who has no link.
    peers: Vec<Option<Peer>>,
    /// The games it holds, for the finder's advert (1 in stage 0's test).
    pub games: u8,
    /// Joins accepted: false once a race starts ("This game has already
    /// started.").
    pub open: bool,
    /// Players at most, the host included: stage 0's test one game of up
    /// to 6 (`0x4B3110`); a server of games up to [`MAX_PEERS`].
    pub max_players: usize,
    pub silence_ms: f64,
    /// `netpeer`'s test switch: take any build and data, the first
    /// joiner's becoming the server's. Never on a console.
    pub accept_any: bool,
    rate: Vec<(Ipv4Addr, f64, f64)>,
    /// Stage 0's car, made a CARSPAM at the next poll.
    own_car: Option<CarBlock>,
    own_spam: Option<RawSpam>,
    /// The peers the server's own player's cars go to.
    own_relay: u32,
    fresh: Vec<Option<RawSpam>>,
    events: Vec<Event>,
    pub stats: ServerStats,
}

impl Server {
    /// Whether every peer has all the server sent it.
    pub fn settled(&self) -> bool {
        self.peers.iter().flatten().all(|p| p.link.unacked() == 0)
    }

    /// `secret`: 16 unpredictable bytes from the caller.
    pub fn new(me: Identity, name: &str, port: u16, secret: [u8; 16]) -> Self {
        Server {
            me,
            name: net_wire::wire_name(name, SERVER_NAME_LEN + 1),
            port,
            secret,
            keys_made: 0,
            peers: (0..MAX_PEERS).map(|_| None).collect(),
            games: 1,
            open: true,
            max_players: MAX_SLOTS,
            silence_ms: PEER_SILENCE_MS,
            accept_any: false,
            rate: Vec::new(),
            own_car: None,
            own_spam: None,
            own_relay: u32::MAX,
            fresh: vec![None; MAX_PEERS],
            events: Vec::new(),
            stats: ServerStats::default(),
        }
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn players(&self) -> usize {
        1 + self.peers.iter().flatten().count()
    }

    pub fn room(&self) -> Vec<Member> {
        let mut members = vec![Member {
            slot: 0,
            name: net_wire::wire_name(&self.me.name, PLAYER_NAME_LEN),
        }];
        for (slot, peer) in self.peers.iter().enumerate() {
            if let Some(peer) = peer {
                members.push(Member {
                    slot: slot as u8,
                    name: peer.name.clone(),
                });
            }
        }
        members
    }

    /// A joiner's round trip and loss, by slot, for the readout.
    pub fn links(&self) -> Vec<(u8, Option<f64>, f64)> {
        self.peers
            .iter()
            .enumerate()
            .filter_map(|(slot, p)| {
                p.as_ref()
                    .map(|p| (slot as u8, p.link.rtt_ms(), p.link.loss()))
            })
            .collect()
    }

    /// Stage 0's own car, a CARSPAM to every joiner at the next poll.
    pub fn set_own_car(&mut self, block: CarBlock) {
        self.own_car = Some(CarBlock { slot: 0, ..block });
    }

    /// The server's own player's CARSPAM, relayed by its route at the next
    /// poll.
    pub fn set_own_spam(&mut self, spam: RawSpam) {
        self.own_spam = Some(spam);
    }

    /// A slot's route: the driver number its CARSPAM must carry and the
    /// peers (a bit a slot) its cars go to. Slot 0 is the server's own
    /// player, whose driver number is its own business.
    pub fn set_route(&mut self, slot: u8, driver: u8, relay: u32) {
        if slot == 0 {
            self.own_relay = relay;
        } else if let Some(Some(peer)) = self.peers.get_mut(slot as usize) {
            if peer.driver != driver {
                peer.newest_car = None;
            }
            peer.driver = driver;
            peer.relay = relay;
        }
    }

    /// How long a joiner may be silent before it is dropped: what it is
    /// doing decides (`net_session`: the room, a race, a console starting
    /// itself again).
    pub fn set_silence(&mut self, slot: u8, ms: f64) {
        if let Some(Some(peer)) = self.peers.get_mut(slot as usize) {
            peer.silence_ms = Some(ms);
        }
    }

    /// A message to a joiner, reliable or not; false when there is no such
    /// joiner or its reliable queue is full (it is dropped at the next
    /// poll).
    pub fn send_to(&mut self, slot: u8, message: Message, reliable: bool) -> bool {
        let Some(Some(peer)) = self.peers.get_mut(slot as usize) else {
            return false;
        };
        if reliable {
            peer.link.send_reliable(message).is_ok()
        } else {
            peer.link.send(message);
            true
        }
    }

    /// A joiner's name, when the slot is taken.
    pub fn peer_name(&self, slot: u8) -> Option<&str> {
        self.peers
            .get(slot as usize)
            .and_then(|p| p.as_ref())
            .map(|p| p.name.as_str())
    }

    /// A joiner's session key, which the server and it alone know: what it
    /// proves itself with after its console starts again (`Rejoin`).
    pub fn key(&self, slot: u8) -> Option<u32> {
        self.peers
            .get(slot as usize)
            .and_then(|p| p.as_ref())
            .map(|p| p.link.key)
    }

    /// A joiner's smoothed round trip, ms.
    pub fn rtt_ms(&self, slot: u8) -> Option<f64> {
        self.peers
            .get(slot as usize)
            .and_then(|p| p.as_ref())
            .and_then(|p| p.link.rtt_ms())
    }

    /// Drops a joiner as though it had gone silent (a session's own
    /// decision).
    pub fn drop_slot(&mut self, slot: u8, reason: Leave) {
        if (1..MAX_PEERS).contains(&(slot as usize)) {
            self.drop_peer(slot as usize, reason);
        }
    }

    fn cookie(&self, from: SocketAddrV4, bucket: u64) -> u64 {
        let mut data = [0u8; 14];
        data[..4].copy_from_slice(&from.ip().octets());
        data[4..6].copy_from_slice(&from.port().to_le_bytes());
        data[6..].copy_from_slice(&bucket.to_le_bytes());
        net_wire::siphash24(&self.secret, &data) | 1
    }

    fn allowed(&mut self, ip: Ipv4Addr, now_ms: f64) -> bool {
        let entry = match self.rate.iter_mut().position(|e| e.0 == ip) {
            Some(i) => &mut self.rate[i],
            None => {
                if self.rate.len() >= RATE_ENTRIES {
                    self.rate.remove(0);
                }
                self.rate.push((ip, CONNECT_BURST, now_ms));
                self.rate.last_mut().unwrap()
            }
        };
        entry.1 = (entry.1 + (now_ms - entry.2) / 1000.0 * CONNECT_RATE).min(CONNECT_BURST);
        entry.2 = now_ms;
        if entry.1 >= 1.0 {
            entry.1 -= 1.0;
            true
        } else {
            false
        }
    }

    /// A query on the finder's port: the advert to its source.
    pub fn on_find(&mut self, from: SocketAddrV4, bytes: &[u8]) -> Option<Outgoing> {
        let Some(Find::Query { nonce, .. }) = net_wire::decode_find(bytes) else {
            return None;
        };
        let advert = Find::Advert(Advert {
            proto: PROTO,
            nonce,
            build: self.me.build,
            port: self.port,
            players: self.players() as u8,
            games: self.games,
            name: self.name.clone(),
        });
        Some(Outgoing {
            to: from,
            bytes: net_wire::encode_find(&advert),
        })
    }

    fn answer(&self, to: SocketAddrV4, message: Message) -> Outgoing {
        let header = Header {
            slot: 0xFF,
            ..Header::default()
        };
        Outgoing {
            to,
            bytes: net_wire::encode_packet(
                &header,
                &[Framed {
                    reliable: None,
                    message,
                }],
                0,
            ),
        }
    }

    /// A datagram on the server's port. Answers to a CONNECT go out at
    /// once; everything else at the next poll.
    pub fn on_datagram(&mut self, from: SocketAddrV4, bytes: &[u8], now_ms: f64) -> Vec<Outgoing> {
        let key = net_wire::peek_key(bytes).filter(|_| from.port() != NO_PORT);
        let Some(key) = key else {
            self.stats.bad += 1;
            return Vec::new();
        };
        // A joiner is its address and its key: anyone else's datagram, and
        // a joiner's past its budget, goes unread.
        let slot = self.peers.iter().position(|p| {
            p.as_ref()
                .is_some_and(|p| p.addr == from && p.link.key == key)
        });
        if key != 0 {
            let Some(peer) = slot.and_then(|slot| self.peers[slot].as_mut()) else {
                self.stats.forged += 1;
                return Vec::new();
            };
            if !peer.budget.open(now_ms) {
                self.stats.flooded += 1;
                return Vec::new();
            }
        }
        let Some((header, messages)) = net_wire::decode_packet(bytes) else {
            self.stats.bad += 1;
            return Vec::new();
        };
        let Some(slot) = slot else {
            let [Framed {
                message: Message::Connect(c),
                ..
            }] = &messages[..]
            else {
                self.stats.bad += 1;
                return Vec::new();
            };
            return self.on_connect(from, bytes.len(), c.clone(), now_ms);
        };
        let peer = self.peers[slot].as_mut().unwrap();
        let (heard, unreliable) = Budget::cost(&messages);
        let delivered = peer.link.receive(&header, messages, now_ms);
        peer.budget.spend(heard, delivered.len(), unreliable);
        for message in delivered {
            match message {
                Message::ClockSync { client_ms, .. } => {
                    let peer = self.peers[slot].as_mut().unwrap();
                    peer.link.send(Message::ClockSync {
                        client_ms,
                        host_ms: now_ms as u32,
                    });
                }
                Message::CarSpam(spam) => {
                    // A joiner speaks only for its own car, newest first
                    // (`0x5895C0`'s stamp test).
                    let header = spam.header();
                    let peer = self.peers[slot].as_mut().unwrap();
                    if header.driver != peer.driver
                        || f64::from(header.sim_time) * 1000.0 > now_ms + STAMP_AHEAD_MS
                        || peer.newest_car.is_some_and(|t| header.sim_time <= t)
                    {
                        continue;
                    }
                    peer.newest_car = Some(header.sim_time);
                    // Every client CARSPAM answered (`0x588220`): its real
                    // time echoed, the host's times.
                    let host = (now_ms / 1000.0) as f32;
                    peer.link.send(Message::CarSpamClockSync {
                        echo: header.real_time,
                        host_sim: host,
                        host_real: host,
                    });
                    self.events.push(Event::Car {
                        from: slot as u8,
                        spam: spam.clone(),
                    });
                    self.fresh[slot] = Some(spam);
                }
                Message::ClientQuit { .. } => {
                    self.drop_peer(slot, Leave::Quit);
                    return Vec::new();
                }
                Message::KeepAlive | Message::CarSpamClockSync { .. } => {}
                message => self.events.push(Event::Message {
                    slot: slot as u8,
                    message,
                }),
            }
        }
        Vec::new()
    }

    fn on_connect(
        &mut self,
        from: SocketAddrV4,
        len: usize,
        c: Connect,
        now_ms: f64,
    ) -> Vec<Outgoing> {
        // A joiner whose WELCOME was lost asks again: its link resends it.
        if let Some(peer) = self.peers.iter().flatten().find(|p| p.addr == from) {
            if peer.nonce == c.nonce {
                return Vec::new();
            }
        }
        if !self.allowed(*from.ip(), now_ms) {
            self.stats.limited += 1;
            return Vec::new();
        }
        if self.accept_any {
            self.me.build = c.build;
            self.me.content = c.content;
        }
        let refuse = |reason| Message::Refuse {
            nonce: c.nonce,
            reason,
            build: self.me.build,
            content: self.me.content,
        };
        if c.proto != PROTO || c.build != self.me.build {
            self.stats.refused += 1;
            return vec![self.answer(from, refuse(Refusal::Version))];
        }
        if c.content != self.me.content {
            self.stats.refused += 1;
            return vec![self.answer(from, refuse(Refusal::Content))];
        }
        let bucket = (now_ms / COOKIE_MS).max(0.0) as u64;
        let good = c.cookie != 0
            && (c.cookie == self.cookie(from, bucket)
                || bucket > 0 && c.cookie == self.cookie(from, bucket - 1));
        if !good {
            if len < CONNECT_LEN {
                self.stats.bad += 1;
                return Vec::new();
            }
            self.stats.challenged += 1;
            let cookie = self.cookie(from, bucket);
            return vec![self.answer(
                from,
                Message::Challenge {
                    nonce: c.nonce,
                    cookie,
                },
            )];
        }
        if !self.open {
            self.stats.refused += 1;
            return vec![self.answer(from, refuse(Refusal::Started))];
        }
        let free = (1..MAX_PEERS).find(|&s| self.peers[s].is_none());
        let theirs = self
            .peers
            .iter()
            .flatten()
            .filter(|p| p.addr.ip() == from.ip() && !from.ip().is_loopback())
            .count();
        let room = self.players() < self.max_players.min(MAX_PEERS) && theirs < MAX_PER_ADDRESS;
        let (Some(slot), true) = (free, room) else {
            self.stats.refused += 1;
            return vec![self.answer(from, refuse(Refusal::Full))];
        };
        // A slot left by someone else at this address is theirs no more;
        // one whose console may be starting itself again is held, silent,
        // for its REJOIN (`net_session`; the same port taken twice).
        if let Some(old) = self
            .peers
            .iter()
            .position(|p| p.as_ref().is_some_and(|p| p.addr == from))
        {
            let peer = self.peers[old].as_mut().unwrap();
            if peer.silence_ms.is_some_and(|ms| ms >= RELAUNCH_SILENCE_MS) {
                peer.addr.set_port(NO_PORT);
            } else {
                self.drop_peer(old, Leave::Quit);
            }
        }
        let key = self.new_key(from, c.nonce, now_ms);
        let mut link = Link::new(key, 0, now_ms);
        let name = net_wire::wire_name(&c.name, PLAYER_NAME_LEN);
        let _ = link.send_reliable(Message::Welcome {
            nonce: c.nonce,
            key,
            slot: slot as u8,
            host_ms: now_ms as u32,
            name: self.name.clone(),
        });
        self.peers[slot] = Some(Peer {
            addr: from,
            link,
            name: name.clone(),
            nonce: c.nonce,
            budget: Budget::new(now_ms),
            newest_car: None,
            driver: slot.min(MAX_SLOTS - 1) as u8,
            relay: u32::MAX,
            silence_ms: None,
        });
        self.events.push(Event::Joined {
            slot: slot as u8,
            name,
        });
        self.send_room();
        Vec::new()
    }

    /// A joiner's key. The secret alone does not make it new: a hosting
    /// console keeps its secret across its start for a race
    /// (`net_session::Carry`) while the count begins again.
    fn new_key(&mut self, from: SocketAddrV4, nonce: u32, now_ms: f64) -> u32 {
        self.keys_made += 1;
        let mut data = [0u8; 26];
        data[..8].copy_from_slice(&self.keys_made.to_le_bytes());
        data[8..16].copy_from_slice(&now_ms.to_le_bytes());
        data[16..20].copy_from_slice(&nonce.to_le_bytes());
        data[20..24].copy_from_slice(&from.ip().octets());
        data[24..].copy_from_slice(&from.port().to_le_bytes());
        (net_wire::siphash24(&self.secret, &data) as u32) | 1
    }

    fn send_room(&mut self) {
        let room = self.room();
        let mut stuck = Vec::new();
        for (slot, peer) in self.peers.iter_mut().enumerate() {
            if let Some(peer) = peer {
                if peer
                    .link
                    .send_reliable(Message::Room(room.clone()))
                    .is_err()
                {
                    stuck.push(slot);
                }
            }
        }
        self.events.push(Event::Room(room));
        for slot in stuck {
            self.drop_peer(slot, Leave::Stuck);
        }
    }

    fn drop_peer(&mut self, slot: usize, reason: Leave) {
        if self.peers[slot].take().is_none() {
            return;
        }
        self.fresh[slot] = None;
        self.events.push(Event::Left {
            slot: slot as u8,
            reason,
        });
        for peer in self.peers.iter_mut().flatten() {
            let _ = peer.link.send_reliable(Message::ClientLeft {
                slot: slot as u8,
                reason: reason as u8,
            });
        }
        self.send_room();
    }

    pub fn poll(&mut self, now_ms: f64) -> Vec<Outgoing> {
        for slot in 1..MAX_PEERS {
            let gone = match &self.peers[slot] {
                Some(p) if p.link.silent_ms(now_ms) > p.silence_ms.unwrap_or(self.silence_ms) => {
                    Some(Leave::Silent)
                }
                Some(p) if p.link.unacked() >= crate::net_link::MAX_RELIABLE => Some(Leave::Stuck),
                _ => None,
            };
            if let Some(reason) = gone {
                self.drop_peer(slot, reason);
            }
        }
        // The hub: each joiner gets, by the routes, every other car heard
        // since the last poll and the server's own player's, each its own
        // CARSPAM as it came (`0x5895C0`).
        if let Some(block) = self.own_car.take() {
            self.own_spam = RawSpam::encode(&block.to_spam((now_ms / 1000.0) as f32), false);
        }
        let own = self.own_spam.take();
        let relays: Vec<u32> = self
            .peers
            .iter()
            .enumerate()
            .map(|(slot, p)| match (slot, p) {
                (0, _) => self.own_relay,
                (_, Some(p)) => p.relay,
                _ => 0,
            })
            .collect();
        for slot in 1..MAX_PEERS {
            let Some(peer) = self.peers[slot].as_mut() else {
                continue;
            };
            let bit = 1u32 << slot;
            for (from, spam) in self.fresh.iter().enumerate() {
                let spam = if from == 0 {
                    own.as_ref()
                } else {
                    spam.as_ref()
                };
                if let Some(spam) = spam.filter(|_| from != slot && relays[from] & bit != 0) {
                    peer.link.send(Message::CarSpam(spam.clone()));
                }
            }
        }
        self.fresh.iter_mut().for_each(|b| *b = None);
        self.peers
            .iter_mut()
            .flatten()
            .filter(|p| p.addr.port() != NO_PORT)
            .filter_map(|p| {
                p.link
                    .poll(now_ms)
                    .map(|bytes| Outgoing { to: p.addr, bytes })
            })
            .collect()
    }

    /// The server closing: SERVERQUIT to everyone, then nothing.
    pub fn close(&mut self, now_ms: f64) -> Vec<Outgoing> {
        let mut out = Vec::new();
        for peer in self.peers.iter_mut().flatten() {
            peer.link.send(Message::ServerQuit { reason: 0 });
            if let Some(bytes) = peer.link.poll(now_ms) {
                out.push(Outgoing {
                    to: peer.addr,
                    bytes,
                });
            }
        }
        self.peers.iter_mut().for_each(|p| *p = None);
        out
    }
}

// ---------------------------------------------------------------------------
// A joiner.

#[derive(Clone, Debug, PartialEq)]
pub enum ClientState {
    Connecting,
    Connected { slot: u8 },
    Refused(Refusal),
    Lost,
    Closed,
}

pub struct Client {
    me: Identity,
    pub server: SocketAddrV4,
    nonce: u32,
    cookie: u64,
    started_ms: f64,
    last_connect_ms: f64,
    last_clock_ms: f64,
    link: Option<Link>,
    pub state: ClientState,
    pub silence_ms: f64,
    /// How long it asks before giving up, [`CONNECT_GIVE_UP_MS`]; a
    /// console back before its host keeps asking [`RELAUNCH_SILENCE_MS`].
    pub give_up_ms: f64,
    pub server_name: String,
    /// The server's build and data, from its refusal.
    pub server_runs: Option<(u32, u32)>,
    /// Stage 0's car, made a CARSPAM at the next poll.
    own_car: Option<CarBlock>,
    own_spam: Option<RawSpam>,
    /// The newest sim time heard by driver number.
    newest_car: [Option<f32>; MAX_SLOTS],
    /// What the server may still say: a joiner reads it at the pace the
    /// server reads a joiner, a server's own being well under it.
    budget: Budget,
    events: Vec<Event>,
}

impl Client {
    /// Whether the server has all this client sent it.
    pub fn settled(&self) -> bool {
        self.link.as_ref().is_none_or(|link| link.unacked() == 0)
    }

    /// `nonce`: unpredictable, nonzero, from the caller.
    pub fn new(me: Identity, server: SocketAddrV4, nonce: u32, now_ms: f64) -> Self {
        Client {
            me,
            server,
            nonce,
            cookie: 0,
            started_ms: now_ms,
            last_connect_ms: f64::NEG_INFINITY,
            last_clock_ms: f64::NEG_INFINITY,
            link: None,
            state: ClientState::Connecting,
            silence_ms: PEER_SILENCE_MS,
            give_up_ms: CONNECT_GIVE_UP_MS,
            server_name: String::new(),
            server_runs: None,
            own_car: None,
            own_spam: None,
            newest_car: [None; MAX_SLOTS],
            budget: Budget::new(now_ms),
            events: Vec::new(),
        }
    }

    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    pub fn rtt_ms(&self) -> Option<f64> {
        self.link.as_ref().and_then(|l| l.rtt_ms())
    }

    pub fn loss(&self) -> f64 {
        self.link.as_ref().map_or(0.0, |l| l.loss())
    }

    /// Stage 0's car, its driver number this joiner's slot, a CARSPAM at
    /// the next poll.
    pub fn set_own_car(&mut self, block: CarBlock) {
        if let ClientState::Connected { slot } = self.state {
            self.own_car = Some(CarBlock { slot, ..block });
        }
    }

    /// This player's CARSPAM, sent at the next poll.
    pub fn set_own_spam(&mut self, spam: RawSpam) {
        if let ClientState::Connected { .. } = self.state {
            self.own_spam = Some(spam);
        }
    }

    /// This joiner's session key, once connected ([`Server::key`]).
    pub fn key(&self) -> Option<u32> {
        self.link.as_ref().map(|l| l.key)
    }

    /// A message to the server, reliable or not; false when not connected
    /// or its reliable queue is full.
    pub fn send(&mut self, message: Message, reliable: bool) -> bool {
        let (ClientState::Connected { .. }, Some(link)) = (&self.state, self.link.as_mut()) else {
            return false;
        };
        if reliable {
            link.send_reliable(message).is_ok()
        } else {
            link.send(message);
            true
        }
    }

    /// Forgets the cars' newest stamps (a new game's drivers).
    pub fn reset_cars(&mut self) {
        self.newest_car = [None; MAX_SLOTS];
    }

    fn connect_bytes(&self) -> Vec<u8> {
        let connect = Message::Connect(Connect {
            proto: PROTO,
            build: self.me.build,
            content: self.me.content,
            nonce: self.nonce,
            cookie: self.cookie,
            name: net_wire::wire_name(&self.me.name, PLAYER_NAME_LEN),
        });
        let header = Header {
            slot: 0xFF,
            ..Header::default()
        };
        net_wire::encode_packet(
            &header,
            &[Framed {
                reliable: None,
                message: connect,
            }],
            CONNECT_LEN,
        )
    }

    pub fn on_datagram(&mut self, from: SocketAddrV4, bytes: &[u8], now_ms: f64) -> Vec<Outgoing> {
        if from != self.server
            || matches!(
                self.state,
                ClientState::Refused(_) | ClientState::Lost | ClientState::Closed
            )
        {
            return Vec::new();
        }
        if !self.budget.open(now_ms) {
            return Vec::new();
        }
        let Some((header, messages)) = net_wire::decode_packet(bytes) else {
            return Vec::new();
        };
        if header.key == 0 {
            if self.link.is_some() {
                return Vec::new();
            }
            for framed in messages {
                match framed.message {
                    Message::Challenge { nonce, cookie } if nonce == self.nonce => {
                        self.cookie = cookie;
                        self.last_connect_ms = now_ms;
                        return vec![Outgoing {
                            to: self.server,
                            bytes: self.connect_bytes(),
                        }];
                    }
                    Message::Refuse {
                        nonce,
                        reason,
                        build,
                        content,
                    } if nonce == self.nonce => {
                        self.server_runs = Some((build, content));
                        self.state = ClientState::Refused(reason);
                        self.events.push(Event::Refused(reason));
                    }
                    _ => {}
                }
            }
            return Vec::new();
        }
        if self.link.is_none() {
            let welcome = messages.iter().find_map(|f| match &f.message {
                Message::Welcome {
                    nonce,
                    key,
                    slot,
                    name,
                    ..
                } if *nonce == self.nonce && *key == header.key && (*slot as usize) < MAX_PEERS => {
                    Some((*key, *slot, name.clone()))
                }
                _ => None,
            });
            let Some((key, slot, name)) = welcome else {
                return Vec::new();
            };
            self.link = Some(Link::new(key, slot, now_ms));
            self.server_name = name;
            self.state = ClientState::Connected { slot };
            self.events.push(Event::Connected { slot });
        }
        let link = self.link.as_mut().unwrap();
        if link.key != header.key {
            return Vec::new();
        }
        let (heard, unreliable) = Budget::cost(&messages);
        let delivered = link.receive(&header, messages, now_ms);
        self.budget.spend(heard, delivered.len(), unreliable);
        for message in delivered {
            match message {
                Message::Room(members) => self.events.push(Event::Room(members)),
                Message::ClientLeft { slot, reason } => {
                    if let Some(newest) = self.newest_car.get_mut(slot as usize) {
                        *newest = None;
                    }
                    let reason = match reason {
                        2 => Leave::Silent,
                        3 => Leave::Stuck,
                        _ => Leave::Quit,
                    };
                    self.events.push(Event::Left { slot, reason });
                }
                Message::CarSpam(spam) => {
                    let header = spam.header();
                    let newest = &mut self.newest_car[header.driver as usize];
                    if newest.is_some_and(|t| header.sim_time <= t) {
                        continue;
                    }
                    *newest = Some(header.sim_time);
                    self.events.push(Event::Car { from: 0, spam });
                }
                Message::ClockSync { client_ms, host_ms } => self.events.push(Event::ClockSample {
                    sent_ms: f64::from(client_ms),
                    host_ms: f64::from(host_ms),
                    received_ms: now_ms,
                }),
                Message::CarSpamClockSync { echo, host_sim, .. } => {
                    self.events.push(Event::ClockSample {
                        sent_ms: f64::from(echo) * 1000.0,
                        host_ms: f64::from(host_sim) * 1000.0,
                        received_ms: now_ms,
                    })
                }
                Message::ServerQuit { .. } => {
                    self.state = ClientState::Closed;
                    self.events.push(Event::Closed);
                }
                Message::KeepAlive | Message::Welcome { .. } => {}
                message => self.events.push(Event::Message { slot: 0, message }),
            }
        }
        Vec::new()
    }

    pub fn poll(&mut self, now_ms: f64) -> Vec<Outgoing> {
        match self.state {
            ClientState::Connecting => {
                if now_ms - self.started_ms > self.give_up_ms {
                    self.state = ClientState::Lost;
                    self.events.push(Event::Lost);
                    return Vec::new();
                }
                if now_ms - self.last_connect_ms >= CONNECT_EVERY_MS {
                    self.last_connect_ms = now_ms;
                    return vec![Outgoing {
                        to: self.server,
                        bytes: self.connect_bytes(),
                    }];
                }
                Vec::new()
            }
            ClientState::Connected { .. } => {
                let link = self.link.as_mut().unwrap();
                if link.silent_ms(now_ms) > self.silence_ms
                    || link.unacked() >= crate::net_link::MAX_RELIABLE
                {
                    self.state = ClientState::Lost;
                    self.events.push(Event::Lost);
                    return Vec::new();
                }
                if now_ms - self.last_clock_ms >= CLOCK_EVERY_MS {
                    self.last_clock_ms = now_ms;
                    link.send(Message::ClockSync {
                        client_ms: now_ms as u32,
                        host_ms: 0,
                    });
                }
                if let Some(block) = self.own_car.take() {
                    self.own_spam =
                        RawSpam::encode(&block.to_spam((now_ms / 1000.0) as f32), false);
                }
                if let Some(spam) = self.own_spam.take() {
                    link.send(Message::CarSpam(spam));
                }
                link.poll(now_ms)
                    .map(|bytes| Outgoing {
                        to: self.server,
                        bytes,
                    })
                    .into_iter()
                    .collect()
            }
            _ => Vec::new(),
        }
    }

    /// Leaving: CLIENTQUIT, once; the server drops the slot on it, or on
    /// the silence after.
    pub fn quit(&mut self, now_ms: f64) -> Vec<Outgoing> {
        let mut out = Vec::new();
        if let (ClientState::Connected { .. }, Some(link)) = (&self.state, self.link.as_mut()) {
            link.send(Message::ClientQuit {
                reason: Leave::Quit as u8,
            });
            if let Some(bytes) = link.poll(now_ms) {
                out.push(Outgoing {
                    to: self.server,
                    bytes,
                });
            }
        }
        self.state = ClientState::Closed;
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_link::tests::Rng;
    use crate::net_wire::Pose;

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

    fn car(slot: u8, time_ms: u32, x: f32) -> CarBlock {
        CarBlock {
            slot,
            time_ms,
            pose: Some(Pose {
                position: [x, 0.0, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                ..Pose::default()
            }),
            ..CarBlock::default()
        }
    }

    /// A LAN: one server on .10 and joiners, every datagram delayed and
    /// some lost.
    struct Lan {
        server: Server,
        server_addr: SocketAddrV4,
        clients: Vec<(SocketAddrV4, Client)>,
        flight: Vec<(f64, SocketAddrV4, SocketAddrV4, Vec<u8>)>,
        rng: Rng,
        loss: f64,
        now: f64,
    }

    impl Lan {
        fn new(loss: f64) -> Self {
            let server_addr = addr(10, SERVER_PORT);
            Lan {
                server: Server::new(me("Host"), "Garage", SERVER_PORT, [7; 16]),
                server_addr,
                clients: Vec::new(),
                flight: Vec::new(),
                rng: Rng(99),
                loss,
                now: 0.0,
            }
        }
        fn join(&mut self, last: u8, who: Identity) {
            let at = addr(last, 50_000 + u16::from(last));
            let nonce = 1000 + u32::from(last);
            self.clients
                .push((at, Client::new(who, self.server_addr, nonce, self.now)));
        }
        fn send(&mut self, from: SocketAddrV4, out: Vec<Outgoing>) {
            for o in out {
                if !self.rng.chance(self.loss) {
                    let at = self.now + 2.0 + self.rng.uniform(0.0, 6.0);
                    self.flight.push((at, from, o.to, o.bytes));
                }
            }
        }
        fn step(&mut self) {
            let out = self.server.poll(self.now);
            self.send(self.server_addr, out);
            for i in 0..self.clients.len() {
                let (at, out) = (self.clients[i].0, self.clients[i].1.poll(self.now));
                self.send(at, out);
            }
            let (due, later): (Vec<_>, Vec<_>) =
                self.flight.drain(..).partition(|f| f.0 <= self.now);
            self.flight = later;
            for (_, from, to, bytes) in due {
                if to == self.server_addr {
                    let out = self.server.on_datagram(from, &bytes, self.now);
                    self.send(self.server_addr, out);
                } else if let Some(i) = self.clients.iter().position(|c| c.0 == to) {
                    let out = self.clients[i].1.on_datagram(from, &bytes, self.now);
                    self.send(to, out);
                }
            }
            self.now += 10.0;
        }
        fn run(&mut self, ms: f64) {
            let end = self.now + ms;
            while self.now < end {
                self.step();
            }
        }
    }

    #[test]
    fn typed_addresses() {
        let a = |s: &str| parse_address(s);
        assert_eq!(a("192.168.1.5"), Some(Typed::Address(addr(5, SERVER_PORT))));
        assert_eq!(
            a(" 81.2.3.4:9950 "),
            Some(Typed::Address(SocketAddrV4::new(
                Ipv4Addr::new(81, 2, 3, 4),
                9950
            )))
        );
        assert_eq!(
            a("my.ddns.net:9900"),
            Some(Typed::Name("my.ddns.net".into(), 9900))
        );
        // Server names stay server names.
        for name in [
            "Garage",
            "my.ddns.net",
            "Bayview 2",
            "1.2.3",
            "300.1.1.1",
            "1.2.3.4:0",
            "1.2.3.4:x",
            "a b:99",
            ":9900",
            "-x.net:1",
        ] {
            assert_eq!(a(name), None, "{name}");
        }
    }

    /// The finder lists the server that answers, and forgets it when it
    /// stops answering.
    #[test]
    fn the_finder_lists_the_lan_s_server() {
        let mut server = Server::new(me("Host"), "Garage", SERVER_PORT, [1; 16]);
        let mut finder = Finder::new(77);
        let me_at = addr(20, 51_000);
        let queries = finder.poll(0.0, &[Ipv4Addr::BROADCAST, Ipv4Addr::new(192, 168, 1, 255)]);
        assert_eq!(queries.len(), 2);
        assert!(finder.poll(1000.0, &[Ipv4Addr::BROADCAST]).is_empty());
        let advert = server.on_find(me_at, &queries[0].bytes).unwrap();
        assert_eq!(advert.to, me_at);
        assert!(advert.bytes.len() < queries[0].bytes.len());
        finder.on_advert(addr(10, DISCOVERY_PORT), &advert.bytes, 10.0);
        let listed = finder.servers(20.0).to_vec();
        assert_eq!(listed.len(), 1);
        assert_eq!(
            (listed[0].addr, listed[0].name.as_str(), listed[0].players),
            (addr(10, SERVER_PORT), "Garage", 1)
        );
        // Another finder's advert is not ours.
        let other = server
            .on_find(
                me_at,
                &net_wire::encode_find(&Find::Query {
                    proto: PROTO,
                    nonce: 5,
                }),
            )
            .unwrap();
        finder.on_advert(addr(11, DISCOVERY_PORT), &other.bytes, 10.0);
        assert_eq!(finder.servers(20.0).len(), 1);
        assert!(finder.servers(10.0 + SERVER_GONE_MS).is_empty());
    }

    /// Three joiners: each through the cookie, all in the room, and every
    /// car relayed to the others by the hub, the host's too.
    #[test]
    fn joiners_meet_in_the_room_and_see_each_other_s_cars() {
        let mut lan = Lan::new(0.0);
        for last in [21, 22, 23] {
            lan.join(last, me(&format!("Racer{last}")));
        }
        lan.run(500.0);
        for (_, c) in &lan.clients {
            assert!(
                matches!(c.state, ClientState::Connected { .. }),
                "{:?}",
                c.state
            );
        }
        assert_eq!(lan.server.players(), 4);
        assert_eq!(lan.server.stats.challenged, 3);
        let names: Vec<String> = lan.server.room().into_iter().map(|m| m.name).collect();
        assert_eq!(names, ["Host", "Racer21", "Racer22", "Racer23"]);
        for (_, c) in lan.clients.iter_mut() {
            let rooms: Vec<_> = c
                .take_events()
                .into_iter()
                .filter_map(|e| {
                    if let Event::Room(r) = e {
                        Some(r)
                    } else {
                        None
                    }
                })
                .collect();
            assert_eq!(rooms.last().unwrap().len(), 4);
        }
        lan.server.take_events();
        // Each sends its car; the host too.
        for t in 1..=20u32 {
            for (i, (_, c)) in lan.clients.iter_mut().enumerate() {
                c.set_own_car(car(9, t * 50, i as f32 + t as f32));
            }
            lan.server.set_own_car(car(9, t * 50, 100.0 + t as f32));
            lan.run(50.0);
        }
        lan.run(200.0);
        let heard = |events: Vec<Event>| {
            let mut slots: Vec<u8> = events
                .into_iter()
                .filter_map(|e| {
                    if let Event::Car { spam, .. } = e {
                        Some(spam.header().driver)
                    } else {
                        None
                    }
                })
                .collect();
            slots.sort();
            slots.dedup();
            slots
        };
        assert_eq!(heard(lan.server.take_events()), [1, 2, 3]);
        for (i, (_, c)) in lan.clients.iter_mut().enumerate() {
            let mine = i as u8 + 1;
            let expect: Vec<u8> = (0..4).filter(|&s| s != mine).collect();
            assert_eq!(heard(c.take_events()), expect);
        }
    }

    /// The same over a line that loses a fifth of everything.
    #[test]
    fn a_lossy_lan_still_connects_and_relays() {
        let mut lan = Lan::new(0.2);
        lan.join(31, me("A"));
        lan.join(32, me("B"));
        lan.run(3000.0);
        for (_, c) in &lan.clients {
            assert!(
                matches!(c.state, ClientState::Connected { .. }),
                "{:?}",
                c.state
            );
        }
        let ClientState::Connected { slot } = lan.clients[0].1.state else {
            unreachable!()
        };
        for t in 1..=40u32 {
            lan.clients[0].1.set_own_car(car(0, t * 50, t as f32));
            lan.run(50.0);
        }
        let cars = lan.clients[1]
            .1
            .take_events()
            .into_iter()
            .filter(|e| matches!(e, Event::Car { spam, .. } if spam.header().driver == slot))
            .count();
        assert!((20..=40).contains(&cars), "{cars}");
        assert!(lan.clients[0].1.rtt_ms().is_some());
    }

    /// The clock: a joiner's samples carry the host's time.
    #[test]
    fn the_joiner_hears_the_host_s_clock() {
        let mut lan = Lan::new(0.0);
        lan.join(40, me("A"));
        lan.run(3500.0);
        let samples: Vec<(f64, f64, f64)> = lan.clients[0]
            .1
            .take_events()
            .into_iter()
            .filter_map(|e| {
                if let Event::ClockSample {
                    sent_ms,
                    host_ms,
                    received_ms,
                } = e
                {
                    Some((sent_ms, host_ms, received_ms))
                } else {
                    None
                }
            })
            .collect();
        assert!(samples.len() >= 3);
        for (sent, host, received) in samples {
            // One clock here: the host's time lies inside the exchange.
            assert!(sent <= host && host <= received, "{sent} {host} {received}");
        }
    }

    /// Refusals: another build, another cook, a full game, a started one.
    #[test]
    fn the_server_refuses_with_the_original_s_reasons() {
        let mut lan = Lan::new(0.0);
        lan.join(
            50,
            Identity {
                build: 90,
                ..me("Old")
            },
        );
        lan.join(
            51,
            Identity {
                content: 1,
                ..me("Mod")
            },
        );
        lan.run(300.0);
        assert_eq!(
            lan.clients[0].1.state,
            ClientState::Refused(Refusal::Version)
        );
        assert_eq!(
            lan.clients[1].1.state,
            ClientState::Refused(Refusal::Content)
        );
        assert_eq!(lan.clients[0].1.server_runs, Some((91, 0xC0FFEE)));
        // A test server takes anyone.
        let mut lan = Lan::new(0.0);
        lan.server.accept_any = true;
        lan.join(
            55,
            Identity {
                build: 90,
                ..me("Old")
            },
        );
        lan.run(300.0);
        assert!(matches!(
            lan.clients[0].1.state,
            ClientState::Connected { .. }
        ));
        let mut lan = Lan::new(0.0);
        lan.server.max_players = 2;
        lan.join(52, me("First"));
        lan.run(300.0);
        lan.join(53, me("Second"));
        lan.run(300.0);
        assert!(matches!(
            lan.clients[0].1.state,
            ClientState::Connected { slot: 1 }
        ));
        assert_eq!(lan.clients[1].1.state, ClientState::Refused(Refusal::Full));
        lan.server.open = false;
        lan.join(54, me("Late"));
        lan.run(300.0);
        assert_eq!(
            lan.clients[2].1.state,
            ClientState::Refused(Refusal::Started)
        );
    }

    /// A forged source never gets a slot, an unpadded CONNECT no answer,
    /// and a burst of CONNECTs is limited.
    #[test]
    fn forged_and_flooding_connects_take_nothing() {
        let mut server = Server::new(me("Host"), "Garage", SERVER_PORT, [3; 16]);
        let victim = addr(99, 40_000);
        let mut client = Client::new(me("X"), addr(10, SERVER_PORT), 5, 0.0);
        let connect = client.poll(0.0).remove(0).bytes;
        // The answer is a challenge, smaller than the request, and no slot.
        let answer = server.on_datagram(victim, &connect, 0.0);
        assert_eq!(answer.len(), 1);
        assert!(answer[0].bytes.len() < connect.len());
        assert_eq!(server.players(), 1);
        // A made-up cookie is challenged again.
        client.cookie = 0xDEAD;
        let forged = client.connect_bytes();
        server.on_datagram(victim, &forged, 1.0);
        assert_eq!(server.players(), 1);
        // Unpadded: nothing back.
        let (header, messages) = net_wire::decode_packet(&connect).unwrap();
        let short = net_wire::encode_packet(&header, &messages, 0);
        assert!(server.on_datagram(addr(98, 1), &short, 2.0).is_empty());
        // Twenty in a moment from one address: the burst answered, the rest not.
        let answered = (0..20)
            .filter(|i| {
                !server
                    .on_datagram(addr(97, 1), &connect, 3.0 + *i as f64 * 0.001)
                    .is_empty()
            })
            .count();
        assert_eq!(answered, 8);
        assert!(server.stats.limited >= 12);
        // A datagram with a key from an unknown address is dropped.
        let keyed = net_wire::encode_packet(
            &Header {
                key: 5,
                ..Header::default()
            },
            &[],
            0,
        );
        server.on_datagram(addr(96, 1), &keyed, 4.0);
        assert_eq!(server.stats.forged, 1);
    }

    /// A joiner may speak only for its own car, and a stale state is not
    /// relayed.
    #[test]
    fn a_joiner_speaks_only_for_its_own_car() {
        let mut lan = Lan::new(0.0);
        lan.join(60, me("A"));
        lan.join(61, me("B"));
        lan.run(500.0);
        lan.server.take_events();
        lan.clients[1].1.take_events();
        // Client A claims slot 2's car: the server keeps slot 1.
        if let Some(link) = lan.clients[0].1.link.as_mut() {
            for block in [car(2, 100, 5.0), car(1, 100, 6.0), car(1, 90, 7.0)] {
                link.send(Message::CarSpam(
                    RawSpam::encode(&block.to_spam(0.0), false).unwrap(),
                ));
            }
        }
        lan.run(200.0);
        let cars: Vec<(u8, f32)> = lan
            .server
            .take_events()
            .into_iter()
            .filter_map(|e| {
                if let Event::Car { from, spam } = e {
                    assert_eq!(from, 1);
                    Some((spam.header().driver, spam.header().sim_time))
                } else {
                    None
                }
            })
            .collect();
        assert_eq!(cars, vec![(1, 0.1)]);
        // Each one taken was answered with the host's clock.
        assert!(lan.clients[0]
            .1
            .take_events()
            .iter()
            .any(|e| matches!(e, Event::ClockSample { .. })));
    }

    /// Leaving: a quit is heard at once, a silent joiner dropped after the
    /// lobby's silence, and the server's close ends every joiner.
    #[test]
    fn quits_silence_and_the_close() {
        let mut lan = Lan::new(0.0);
        lan.join(70, me("A"));
        lan.join(71, me("B"));
        lan.join(72, me("C"));
        lan.run(500.0);
        lan.server.take_events();
        let out = lan.clients[0].1.quit(lan.now);
        let at = lan.clients[0].0;
        lan.send(at, out);
        lan.run(100.0);
        assert!(lan.server.take_events().contains(&Event::Left {
            slot: 1,
            reason: Leave::Quit
        }));
        assert!(lan.clients[1].1.take_events().contains(&Event::Left {
            slot: 1,
            reason: Leave::Quit
        }));
        // C stops: dropped after the silence.
        lan.server.silence_ms = 2000.0;
        let c = lan.clients.remove(2);
        lan.run(2500.0);
        assert!(lan.server.take_events().contains(&Event::Left {
            slot: 3,
            reason: Leave::Silent
        }));
        assert_eq!(lan.server.players(), 2);
        drop(c);
        let out = lan.server.close(lan.now);
        let from = lan.server_addr;
        lan.send(from, out);
        lan.run(100.0);
        assert_eq!(lan.clients[1].1.state, ClientState::Closed);
    }

    /// Nobody home: the joiner gives up after 5 s.
    #[test]
    fn nobody_home_gives_up() {
        let mut client = Client::new(me("A"), addr(200, SERVER_PORT), 9, 0.0);
        let mut sent = 0;
        let mut now = 0.0;
        while now < 6000.0 {
            sent += client.poll(now).len();
            now += 10.0;
        }
        assert_eq!(client.state, ClientState::Lost);
        assert_eq!(sent, 21);
    }

    /// The run log has no public address whole, typed right or wrong.
    #[test]
    fn a_public_address_is_logged_in_part() {
        assert_eq!(logged(addr(5, 9900)), "192.168.1.5:9900");
        assert_eq!(
            logged_typed("127.0.0.1:39901"),
            "127.0.0.1:39901".to_string()
        );
        assert_eq!(logged_typed("81.2.3.4:9950"), "81.2.x.x:9950");
        assert_eq!(logged_typed("81.2.3.4"), "81.2.x.x:9900");
        assert_eq!(logged_typed("81.2.3.4:99x"), "an address not read");
        assert_eq!(logged_typed("my.ddns.net:9900"), "a host's name");
        assert_eq!(logged_typed("Bayview 2"), "\"Bayview 2\"");
    }

    /// A server with one joiner in it, and that joiner's key.
    fn joined(nonce: u32, secret: [u8; 16], now: f64) -> (Server, Client, SocketAddrV4) {
        let mut server = Server::new(me("Host"), "Garage", SERVER_PORT, secret);
        let (at, host) = (addr(50, 50_000), addr(10, SERVER_PORT));
        let mut client = Client::new(me("A"), host, nonce, now);
        for step in 0..10 {
            let now = now + f64::from(step) * 300.0;
            for o in client.poll(now) {
                for back in server.on_datagram(at, &o.bytes, now) {
                    for o in client.on_datagram(host, &back.bytes, now) {
                        server.on_datagram(at, &o.bytes, now);
                    }
                }
            }
            for o in server.poll(now) {
                client.on_datagram(host, &o.bytes, now);
            }
        }
        assert_eq!(client.state, ClientState::Connected { slot: 1 });
        (server, client, at)
    }

    /// A datagram of a joiner's own making.
    fn made(client: &Client, seq: u16, messages: &[Framed]) -> Vec<u8> {
        let header = Header {
            key: client.link.as_ref().unwrap().key,
            slot: 1,
            seq,
            ..Header::default()
        };
        net_wire::encode_packet(&header, messages, 0)
    }

    /// A CARSPAM stamped far ahead is refused: taken, it would be the
    /// newest for ever, and its driver number's cars all stale after it.
    #[test]
    fn a_stamp_far_ahead_does_not_lock_its_driver_out() {
        let (mut server, client, at) = joined(5, [7; 16], 0.0);
        server.set_route(1, 1, u32::MAX);
        server.take_events();
        let stamped = |sim_time: f32| {
            let mut spam = car(1, 0, 1.0).to_spam(0.0);
            spam.sim_time = sim_time;
            [Framed {
                reliable: None,
                message: Message::CarSpam(RawSpam::encode(&spam, false).unwrap()),
            }]
        };
        server.on_datagram(at, &made(&client, 500, &stamped(f32::MAX)), 5000.0);
        server.on_datagram(at, &made(&client, 501, &stamped(4.9)), 5000.0);
        let cars: Vec<f32> = server
            .take_events()
            .into_iter()
            .filter_map(|e| match e {
                Event::Car { spam, .. } => Some(spam.header().sim_time),
                _ => None,
            })
            .collect();
        assert_eq!(cars, vec![4.9]);
    }

    /// The server list holds so many servers, whatever answers its query,
    /// and none at port 0.
    #[test]
    fn the_server_list_is_bounded() {
        let mut finder = Finder::new(77);
        for port in 0..5000u16 {
            let advert = net_wire::encode_find(&Find::Advert(Advert {
                proto: PROTO,
                nonce: 77,
                build: 91,
                port,
                players: 1,
                games: 0,
                name: "X".into(),
            }));
            finder.on_advert(addr(9, 9999), &advert, 1.0);
        }
        let servers = finder.servers(2.0);
        assert!(servers.len() <= 64, "{}", servers.len());
        assert!(servers.iter().all(|s| s.addr.port() != 0));
    }

    /// The hosting console's secret outlives its start for a race
    /// (`net_session::Carry`): the keys it gives after are still new.
    #[test]
    fn a_server_started_again_gives_new_keys() {
        let key = |c: &Client| c.link.as_ref().unwrap().key;
        let first = joined(5, [7; 16], 0.0);
        let again = joined(6, [7; 16], 0.0);
        assert_ne!(key(&first.1), key(&again.1));
    }

    /// A joiner sending as fast as it can is heard at a player's pace, and
    /// is not answered without end.
    #[test]
    fn a_flooding_joiner_is_heard_at_a_player_s_pace() {
        let (mut server, client, at) = joined(5, [7; 16], 0.0);
        server.take_events();
        let mut id = 0u16;
        for i in 0..1000u16 {
            let messages: Vec<Framed> = (0..32)
                .map(|n| {
                    if n % 2 == 0 {
                        id += 1;
                        Framed {
                            reliable: Some(id - 1),
                            message: Message::Ready { ready: true },
                        }
                    } else {
                        Framed {
                            reliable: None,
                            message: Message::ClockSync {
                                client_ms: 0,
                                host_ms: 0,
                            },
                        }
                    }
                })
                .collect();
            server.on_datagram(at, &made(&client, 500 + i, &messages), 5000.0);
        }
        let heard = server
            .take_events()
            .iter()
            .filter(|e| matches!(e, Event::Message { .. }))
            .count();
        assert!(heard > 0 && heard <= 200, "{heard}");
        assert!(server.players() == 2);
    }

    /// The same of a joiner whose server floods it.
    #[test]
    fn a_flooding_server_is_heard_at_a_server_s_pace() {
        let (_, mut client, _) = joined(5, [7; 16], 0.0);
        client.take_events();
        let host = addr(10, SERVER_PORT);
        let first = client.link.as_ref().unwrap().packets_received as u16;
        for i in 0..1000u16 {
            let messages: Vec<Framed> = (0..32)
                .map(|_| Framed {
                    reliable: None,
                    message: Message::LeaveGame,
                })
                .collect();
            let bytes = made(&client, 500 + first + i, &messages);
            client.on_datagram(host, &bytes, 5000.0);
        }
        let heard = client.take_events().len();
        assert!(heard > 0 && heard <= 2100, "{heard}");
    }

    /// A datagram from nobody known is dropped on its key alone.
    #[test]
    fn a_stranger_s_datagram_is_not_read() {
        let (mut server, client, _) = joined(5, [7; 16], 0.0);
        let mut bytes = made(&client, 9, &[]);
        bytes.extend_from_slice(&[0xFF; 900]);
        let before = server.stats;
        server.on_datagram(addr(66, 6), &bytes, 5000.0);
        assert_eq!(server.stats.forged, before.forged + 1);
        assert_eq!(server.stats.bad, before.bad);
    }

    /// A console at `at`, joined with `nonce`, in the server's silence of a
    /// race's load.
    fn relaunching(server: &mut Server, at: SocketAddrV4, nonce: u32, now: &mut f64) {
        let host = addr(10, SERVER_PORT);
        let mut client = Client::new(me("A"), host, nonce, *now);
        for _ in 0..8 {
            *now += 300.0;
            for o in client.poll(*now) {
                for back in server.on_datagram(at, &o.bytes, *now) {
                    for o in client.on_datagram(host, &back.bytes, *now) {
                        server.on_datagram(at, &o.bytes, *now);
                    }
                }
            }
        }
        for event in server.take_events() {
            if let Event::Joined { slot, .. } = event {
                server.set_silence(slot, RELAUNCH_SILENCE_MS);
            }
        }
    }

    /// One address cannot take every place in the server: not from many
    /// ports, nor from one, where each console that starts itself again
    /// leaves a held seat behind.
    #[test]
    fn one_address_takes_a_part_of_the_server() {
        for ports in [15u16, 1] {
            let mut server = Server::new(me("Host"), "Garage", SERVER_PORT, [1; 16]);
            server.max_players = MAX_PEERS;
            let mut now = 0.0;
            for i in 0..15u16 {
                let at = addr(50, 50_000 + i % ports);
                relaunching(&mut server, at, 100 + u32::from(i), &mut now);
            }
            assert_eq!(server.players(), 1 + MAX_PER_ADDRESS, "{ports} ports");
        }
    }

    /// Five consoles behind one router, a game's joiners, start themselves
    /// again together: each has two seats until its REJOIN.
    #[test]
    fn a_router_s_five_consoles_start_again_together() {
        let mut server = Server::new(me("Host"), "Garage", SERVER_PORT, [1; 16]);
        server.max_players = MAX_PEERS;
        let mut now = 0.0;
        for i in 0..10u16 {
            relaunching(
                &mut server,
                addr(50, 50_000 + i),
                100 + u32::from(i),
                &mut now,
            );
        }
        assert_eq!(server.players(), 1 + 10);
        assert_eq!(server.stats.refused, 0);
    }
}
