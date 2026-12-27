//! LAN races as the original's (item 203): the games on a LAN server, the
//! room, the race session and its results, without sockets, as `net_node`;
//! [`LanPlay`] at the end owns the sockets on a console.
//!
//! The original's LAN is EA's lobby (`server.dll`) on the PC that hosts,
//! each game's race a star around the game's creator (`0x5895C0`). The port
//! keeps one UDP port for all of it (the Author, 2026-12-19,
//! `tools/research-lan/REPORT.md`): the LAN server holds the games and
//! relays every game's cars; a game's creator owns its room, its start and
//! its results, as the original's host does, the server carrying out its
//! word. Anyone on the server, its own player included, creates or joins a
//! game the same way ([`Lobby`] answers each the same).
//!
//! The canon read in `tools/research-lan/REPORT.md` ("2026-12-19: stages 1
//! and 2"), each value with its address beside it below:
//!
//! - **The room** (`0x4E4A30`, `0x4D1EA0`): six slots, a client's Ready and
//!   Cancel Ready, the host's kick (`0x58AC50`) and Start Race; Start is a
//!   countdown from 10 (`0x49F240`), stepped once each 1200 ms (the label's
//!   FLASH script, `PC_OL_GameRoom.fng`, `A6F52EE0`), shown down to 2, two
//!   blank steps, then at -1 "Starting Game Session..." (`0x4BB6E0`), about
//!   13.2 s; the host's alone (`0x850084`). A session not under way 15 s
//!   later (`0x787AF4`) cannot start.
//! - **The host's session states**: 1 the session begun; 1 to 2 once every
//!   peer is past 2; 4 to 5 once every peer is at 6; in 5 a wait of 2.0 s
//!   (`0x7844C0`), then the start, now + 5 x the largest one-way time +
//!   0.5 s (`0x79BFC0`), sent as SSTATECHANGE(6, start). After the race
//!   SSTATECHANGE(2) and "Starting next race in %d seconds", 15 s
//!   (`0x89D05C`). A client stores the start and sends CSTATECHANGE(7).
//! - **Cars**: CARSPAM's bits (`net_wire`) at 20/10/5/5 Hz (`0x583710`),
//!   sent from client state 5 on (`0x8669F4 > 4`) once the host is past 2
//!   (`0x866A08 > 2`), forwarded to every other peer above 4; each answered
//!   with CARSPAMCLOCKSYNC (`0x588220`), the client's clock kept by
//!   `net_clock::SyncClock` (`0x5891B0`); a snapshot later than the local
//!   sim + 0.4 s refused (`0x7A56B8`).
//! - **Leaving** (`0x6099C0`): a racer gone in a race has result 0xC
//!   (`0x6090F0`) and "%s disconnected" (`0x4EC4A0`); the host gone ends the
//!   game for all ("The connection has been lost"); 20 s of silence drops a
//!   peer from a race either way (`net_node::PEER_SILENCE_MS`); ours are the
//!   10 s in the lobby and a room (`ROOM_SILENCE_MS`) and the 30 s of a
//!   console starting itself again (`RELAUNCH_SILENCE_MS`).
//!
//! Ours, each said where it is: the states 2 to 4 the hub passes at once
//! (it loads no car), host state 0 for the room, the countdown seen by the
//! clients too, Cancel Ready stopping a countdown, the room resent each
//! second for its pings, the results' order, and the next race's expiry
//! returning everyone to the room.
//!
//! Times: the caller's clock in ms in and out; inside, ms since the
//! session began ("local"), and on the wire the server's ("host"), which
//! the server's own player shares and a joiner reads through its clock.

use crate::lan_outrun;
use crate::native_math;
use crate::net_clock::SyncClock;
use crate::net_node::{
    Client, ClientState, Event, Identity, Outgoing, Server, PEER_SILENCE_MS, RELAUNCH_SILENCE_MS,
    ROOM_SILENCE_MS,
};
use crate::net_remote_car::{self, RemoteCar};
use crate::net_wire::{
    CarSpam, GameSettings, Listing, Message, Notice, RawSpam, Refusal, ResultRow, RoomMember,
    RoomState, SpamControls, SpamMotion, SpamPose, CHANNEL_HZ, CHAT_LEN, CHAT_ROOM, CH_CONTROLS,
    CH_HYDRAULICS, CH_MOTION, DESCRIPTION_FRAGMENT, DESCRIPTION_FRAGMENTS, DESCRIPTION_MAX,
    MAX_GAMES, MAX_PEERS, MAX_SLOTS, NO_LEADER, PLAYER_NAME_LEN,
};
use std::io::ErrorKind;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4, UdpSocket};

/// The room's countdown starts at 10 (`0x49F240`, room `+0x117C`)...
pub const COUNTDOWN_FROM: i32 = 10;
/// ...and is shown down to 2; two blank steps follow, and the session
/// begins at the step to -1 (`0x4E4A30`, `0x4BB6E0`).
pub const COUNTDOWN_LAST_SHOWN: i32 = 2;
/// The start: the largest one-way time (ms) x 0.005 s (`0x79BFC0`), so 5
/// ms a ms...
pub const START_LATENCY_FACTOR: f64 = 5.0;
/// ...and 0.5 s more.
pub const START_MARGIN_MS: f64 = 500.0;
/// The largest one-way time the start waits for: half the longest round
/// trip a clock sample takes (`net_clock`'s 2 s). A racer's own acks make
/// its round trip, so held back they would put every racer's start off for
/// as long (ours).
pub const START_LATENCY_MAX_MS: f64 = 1000.0;
/// A start is taken as this near to now at most, either way: past it the
/// host's clock did not mean it (ours; its own is 5.5 s off at most).
const START_NEAR_MS: f64 = 30_000.0;
/// A car's snapshot later than the local sim + 0.4 s is refused
/// (`0x7A56B8`).
pub const SNAPSHOT_AHEAD_MS: f64 = 400.0;
/// ...and one older than this, by when its racer is gone for its silence
/// (`net_node::PEER_SILENCE_MS`; ours).
pub const SNAPSHOT_BEHIND_MS: f64 = 20_000.0;
/// Channel 1's velocity is carried to channel 0's time over this long at
/// most: at 10 Hz it is a tenth of a second old (ours; the times are the
/// racer's own to send).
const CARRIED_MAX_S: f64 = 1.0;
/// "Bad Game Connection Warning": a ping over 175 ms asks "join anyway?"
/// (`0x4F1620`, behind its option).
pub const BAD_CONNECTION_MS: f64 = 175.0;
/// The room resent this often for its pings while nothing else changes
/// (ours).
pub const ROOM_REFRESH_MS: f64 = 1000.0;
/// A join the server has not answered in this long is given up as "Unable
/// to join" (ours: the original's "Joining game..." waits on its own
/// service's answer; run 2026-12-21's wait never ended).
pub const JOIN_TIMEOUT_MS: f64 = 10_000.0;
/// The room's least time between a player's chat lines (`0x7F942C`, 0.75 s).
pub const CHAT_GAP_MS: f64 = 750.0;
/// A racer's SCORE at most this often (ours: the drift's 5 Hz of
/// `tools/research-net`).
pub const SCORE_EVERY_MS: f64 = 200.0;
/// A player's car goes to the others of its game at once this many times,
/// then once in [`CAR_RELAY_MS`], the newest: four datagrams each to every
/// one of them, reliable (ours).
const CAR_RELAYS: f64 = 4.0;
const CAR_RELAY_MS: f64 = 5000.0;
/// Datagrams read from a port at one pump; the rest wait in the socket, or
/// are lost there. Five players send about 300 a second (ours).
pub const DRAIN_MAX: usize = 128;
/// A channel is due this much early, so a frame a hair short of its period
/// does not wait a whole frame (ours).
const CHANNEL_SLACK_MS: f64 = 2.0;
/// The most laps a game takes (ours: the create-game rows' ranges are not
/// read).
pub const MAX_LAPS: u8 = 10;

/// The results' codes (`0x6090F0`).
pub const RESULT_NONE: u8 = 0;
pub const RESULT_FINISHED: u8 = 1;
pub const RESULT_UNFINISHED: u8 = 0xB;
/// A drag's engine blown and its car totaled (`0x607B10`, `0x607A74`).
pub const RESULT_BLOWN: u8 = 8;
pub const RESULT_TOTALED: u8 = 9;
/// An outrun's (`lan_outrun`): won and lost, the server's to say.
pub const RESULT_WON: u8 = 6;
pub const RESULT_LOST: u8 = 7;
pub const RESULT_DISCONNECTED: u8 = 0xC;

/// The game modes (`0x584860`'s GAMEMODE).
pub const MODE_CIRCUIT: u8 = 0;
pub const MODE_SPRINT: u8 = 1;
pub const MODE_DRAG: u8 = 2;
pub const MODE_DRIFT: u8 = 3;
pub const MODE_URL: u8 = 4;
pub const MODE_OUTRUN: u8 = 8;
pub const MODE_STREET_X: u8 = 10;
pub const MODES: [u8; 7] = [
    MODE_CIRCUIT,
    MODE_SPRINT,
    MODE_DRAG,
    MODE_DRIFT,
    MODE_URL,
    MODE_OUTRUN,
    MODE_STREET_X,
];
/// The drag strip that takes three (`0x4B3110`).
pub const DRAG_TRACK_OF_THREE: u32 = 4402;

/// The host's session states, the original's numbers; 0 the room (ours).
pub mod host_state {
    pub const ROOM: u8 = 0;
    pub const STARTING: u8 = 1;
    /// Every peer past 2; after the race, the results (SSTATECHANGE(2)).
    pub const LOADING: u8 = 2;
    pub const LOADED: u8 = 3;
    pub const WAITING: u8 = 4;
    pub const READY: u8 = 5;
    pub const RACING: u8 = 6;
}

/// A player's own states as CSTATECHANGE carries them.
pub mod client_state {
    pub const ROOM: u8 = 0;
    /// Past 2: the race loading.
    pub const LOADING: u8 = 3;
    /// Loaded, on the pre-race screen, ready (the host waits for 6).
    pub const READY: u8 = 6;
    /// The start known (SSTATECHANGE(6) stored).
    pub const STARTED: u8 = 7;
}

/// The timings, the original's by default; a test shortens them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Timing {
    /// The countdown's step, 1200 ms (`A6F52EE0`'s FLASH).
    pub countdown_step_ms: f64,
    /// "Starting Game Session..."'s deadline, 15 s (`0x787AF4`).
    pub start_deadline_ms: f64,
    /// State 5's wait, 2.0 s (`0x7844C0`).
    pub ready_wait_ms: f64,
    /// "Starting next race in %d seconds", 15 s (`0x89D05C`).
    pub next_race_ms: f64,
}

impl Timing {
    pub const CANON: Timing = Timing {
        countdown_step_ms: 1200.0,
        start_deadline_ms: 15_000.0,
        ready_wait_ms: 2000.0,
        next_race_ms: 15_000.0,
    };
}

/// Where a game stands, for the screens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    /// `PC_OL_GameRoom`: slots, Ready, kick, Start.
    Room = 0,
    /// "Race Countdown: %d".
    Countdown = 1,
    /// "Starting Game Session...": the race told to load.
    Starting = 2,
    /// `UI_OLPreRaceStart`: each racer Loading or Ready.
    Loading = 3,
    /// Every racer ready: the 2 s before the start is sent.
    Ready = 4,
    /// The start known; the race.
    Racing = 5,
    /// `UIOnlinePostRaceResults`: the results and the next race's count.
    Results = 6,
}

impl Phase {
    pub fn from_u8(v: u8) -> Phase {
        use Phase::*;
        [Room, Countdown, Starting, Loading, Ready, Racing, Results]
            .into_iter()
            .find(|p| *p as u8 == v)
            .unwrap_or(Room)
    }
}

/// The room's label `elapsed_ms` into the countdown: 10 down to 2, `None`
/// in the two blank steps after.
pub fn countdown_shown(elapsed_ms: f64, step_ms: f64) -> Option<i32> {
    let n = COUNTDOWN_FROM - (elapsed_ms.max(0.0) / step_ms).floor() as i32;
    (n >= COUNTDOWN_LAST_SHOWN).then_some(n)
}

/// The countdown has reached -1: the session begins (11 steps, 13.2 s).
pub fn countdown_done(elapsed_ms: f64, step_ms: f64) -> bool {
    elapsed_ms >= f64::from(COUNTDOWN_FROM + 1) * step_ms
}

/// Players a game takes at most: 4; 6 in URL; 3 on drag track 4402
/// (`0x4B3110`).
pub fn players_allowed(mode: u8, track: u32) -> u8 {
    match (mode, track) {
        (MODE_URL, _) => 6,
        (MODE_DRAG, DRAG_TRACK_OF_THREE) => 3,
        _ => 4,
    }
}

/// The class setting's most: a car of class 3 (`0x5B5330`), and one.
const CLASS_MOST: u8 = 4;

/// A game's settings as the server takes them, or `None`: a mode of the
/// seven, 2 to [`players_allowed`] players, a class of None (0) or Evenly
/// Matched (1 to [`CLASS_MOST`], one past its host's car's), the outrun's
/// indices in their tables, a name. A sprint, a drag
/// and an outrun race one lap (`0x53FD30` sets a sprint's 1; ours for the
/// other two); the others 1 to [`MAX_LAPS`].
pub fn check_settings(settings: &GameSettings) -> Option<GameSettings> {
    let s = settings;
    let fine = MODES.contains(&s.mode)
        && (2..=players_allowed(s.mode, s.track)).contains(&s.max_players)
        && s.class <= CLASS_MOST
        && s.outrun_points <= 6
        && s.outrun_time <= 4
        && !s.name.trim().is_empty();
    if !fine {
        return None;
    }
    let mut s = s.clone();
    if matches!(s.mode, MODE_SPRINT | MODE_DRAG | MODE_OUTRUN) {
        s.laps = 1;
    }
    (1..=MAX_LAPS).contains(&s.laps).then_some(s)
}

/// The results in the order shown: finished first, by time (a drift's by
/// points, most first), then not finished, then disconnected, then those
/// still racing; ties by the order the results came. (I: the original's
/// network ranking, `0x5EEEC0`, sorts a signed key ascending, ties by order
/// descending; the key is not read.)
pub fn ranked(rows: &[ResultRow], mode: u8) -> Vec<ResultRow> {
    let mut rows = rows.to_vec();
    if mode == MODE_OUTRUN {
        // Its order is the place (`Game::outrun_place`).
        rows.sort_by_key(|r| (r.result != RESULT_NONE, r.order));
        return rows;
    }
    let class = |r: &ResultRow| match r.result {
        RESULT_FINISHED => 0,
        RESULT_DISCONNECTED => 2,
        RESULT_NONE => 3,
        _ => 1,
    };
    rows.sort_by(|a, b| {
        class(a).cmp(&class(b)).then_with(|| {
            if class(a) != 0 {
                return a.order.cmp(&b.order);
            }
            if mode == MODE_DRIFT {
                b.points.cmp(&a.points)
            } else {
                a.race_ms.cmp(&b.race_ms)
            }
            .then(a.order.cmp(&b.order))
        })
    });
    rows
}

/// How long a client has to answer the host's restart (`0x5FE4A6`: 60000
/// ticks); unanswered it leaves the game, as it does by its No (`0x609750`).
pub const RESTART_ANSWER_MS: f64 = 15_000.0;
/// What the server waits past it before it drops one still silent: the
/// client's own clock runs from when it heard.
const RESTART_MARGIN_MS: f64 = 2_000.0;

/// The result a player may give itself: finished, a drag's two ends, else
/// not finished; never disconnected, which is the server's to say.
fn own_result(result: u8) -> u8 {
    match result {
        RESULT_FINISHED | RESULT_BLOWN | RESULT_TOTALED => result,
        _ => RESULT_UNFINISHED,
    }
}

fn wire_ms(ms: f64) -> u32 {
    ms.clamp(0.0, (u32::MAX - 1) as f64) as u32
}

// ---------------------------------------------------------------------------
// The LAN server's games.

struct Seat {
    slot: u8,
    peer: u8,
    ready: bool,
    state: u8,
}

struct Game {
    id: u16,
    settings: GameSettings,
    seed: u32,
    seats: Vec<Seat>,
    host_state: u8,
    countdown_at: Option<f64>,
    deadline: Option<f64>,
    start_at: Option<f64>,
    /// When state 5 began.
    since: f64,
    /// Host state 2 is the results (after a race), not the loading.
    results_shown: bool,
    /// The host's Restart asked of the others, `deadline` their time to
    /// answer. Ours in its order: the original's host loads at once and hears
    /// a client's No while it does (`0x5FE450`, `0x4E97E0`), where this
    /// console starts itself again to load and would hear nothing.
    restart_asked: bool,
    /// The slots in the race.
    racers: Vec<u8>,
    results: Vec<ResultRow>,
    /// An outrun's leader and since when, ms into the race (`lan_outrun`).
    leader: u8,
    led_since: u32,
    /// Back in the room from a race: until then its members' consoles may
    /// be starting themselves again ([`RELAUNCH_SILENCE_MS`]).
    away_until: f64,
    dirty: bool,
    sent_at: f64,
}

impl Game {
    fn phase(&self) -> Phase {
        match self.host_state {
            host_state::ROOM if self.countdown_at.is_some() => Phase::Countdown,
            host_state::ROOM => Phase::Room,
            host_state::STARTING => Phase::Starting,
            host_state::LOADING if self.results_shown => Phase::Results,
            host_state::READY => Phase::Ready,
            host_state::RACING => Phase::Racing,
            _ => Phase::Loading,
        }
    }

    /// Joins refused from the countdown on ("This game has already
    /// started.").
    fn started(&self) -> bool {
        self.countdown_at.is_some() || self.host_state != host_state::ROOM
    }

    /// The host's Start Race allowed: the room, two or more, every client
    /// ready (I: `0x4D1EA0`'s rule is not read).
    fn can_start(&self) -> bool {
        self.phase() == Phase::Room
            && self.seats.len() >= 2
            && self.seats.iter().all(|s| s.slot == 0 || s.ready)
    }

    /// How long a member may be silent now.
    fn silence_ms(&self, now: f64) -> f64 {
        match self.phase() {
            Phase::Room | Phase::Countdown if now >= self.away_until => ROOM_SILENCE_MS,
            Phase::Racing | Phase::Results => PEER_SILENCE_MS,
            _ => RELAUNCH_SILENCE_MS,
        }
    }

    fn seat(&self, peer: u8) -> Option<usize> {
        self.seats.iter().position(|s| s.peer == peer)
    }

    fn outrun(&self) -> bool {
        self.settings.mode == MODE_OUTRUN
    }

    /// An outrun's racer out of it, or its winner: the place left to it from
    /// the last up, and in a race the place's points onto its series'.
    fn outrun_place(&mut self, slot: u8, result: u8, at_ms: u32) {
        let racing = self.host_state == host_state::RACING;
        if self.leader == slot {
            self.outrun_led(slot, at_ms);
        }
        let place = self
            .results
            .iter()
            .filter(|r| r.result == RESULT_NONE)
            .count() as u8;
        let open = |r: &&mut ResultRow| r.slot == slot && r.result == RESULT_NONE;
        let Some(row) = self.results.iter_mut().find(open) else {
            return;
        };
        row.result = result;
        row.race_ms = at_ms;
        row.order = place;
        if racing {
            let points = i32::from(lan_outrun::points(place));
            row.points = row.points.saturating_add(points);
        }
        self.dirty = true;
    }

    /// The leader until now, `next` from now: its time in the lead counted
    /// (a row's best lap, which an outrun has none of).
    fn outrun_led(&mut self, next: u8, at_ms: u32) {
        let leader = self.leader;
        if let Some(row) = self.results.iter_mut().find(|r| r.slot == leader) {
            let led = at_ms.saturating_sub(self.led_since);
            row.best_lap_ms = row.best_lap_ms.saturating_add(led);
        }
        self.led_since = at_ms.max(self.led_since);
        self.leader = next;
        self.dirty = true;
    }

    /// After a racer is out: the first still in leads if the leader is not,
    /// and the last one left wins.
    fn outrun_left(&mut self, at_ms: u32) {
        let still_in: Vec<u8> = self
            .results
            .iter()
            .filter(|r| r.result == RESULT_NONE)
            .map(|r| r.slot)
            .collect();
        match still_in.first() {
            Some(&first) if !still_in.contains(&self.leader) => self.outrun_led(first, at_ms),
            _ => {}
        }
        if let ([last], host_state::RACING) = (&still_in[..], self.host_state) {
            self.outrun_place(*last, RESULT_WON, at_ms);
        }
    }

    /// Whether the outruns go on (`lan_outrun::series_over`).
    fn outrun_goes_on(&self) -> bool {
        let held = self
            .results
            .iter()
            .filter(|r| self.seats.iter().any(|seat| seat.slot == r.slot))
            .map(|r| r.points.clamp(0, i32::from(u8::MAX)) as u8);
        self.outrun()
            && self.seats.len() >= 2
            && !lan_outrun::series_over(held, self.settings.outrun_points)
    }

    fn racer_seats(&self) -> impl Iterator<Item = &Seat> {
        self.seats.iter().filter(|s| self.racers.contains(&s.slot))
    }

    fn listing(&self) -> Listing {
        let mut settings = self.settings.clone();
        settings.password.clear();
        Listing {
            id: self.id,
            settings,
            locked: !self.settings.password.is_empty(),
            started: self.started(),
            players: self.seats.len() as u8,
        }
    }
}

struct LobbyPeer {
    /// A member of a game resumed after the hosting console started itself
    /// again (`Lobby::resume`), held past the server's peers until it
    /// rejoins or this time passes (ours).
    ghost_until: Option<f64>,
    name: String,
    /// Its connection's key (`Server::key`), what its REJOIN must name; 0
    /// for the server's own player, whose seat is no one's to take.
    key: u32,
    game: Option<u16>,
    /// Its car's description, whole.
    car: Vec<u8>,
    car_in: Vec<u8>,
    car_next: u8,
    /// Its last chat line's time (ms), for the room's 0.75 s between
    /// lines (`0x7F942C`).
    chat_at: Option<f64>,
    /// The relays its car has left, and when they were counted
    /// ([`CAR_RELAYS`]); a car changed past them, still to go.
    relays: (f64, f64),
    car_due: bool,
}

/// The LAN server's side: its games, each game's room and race session,
/// answering every player's messages the same, its own player's included.
pub struct Lobby {
    pub timing: Timing,
    games: Vec<Game>,
    peers: Vec<Option<LobbyPeer>>,
    next_id: u16,
    key: [u8; 16],
    out: Vec<(u8, Message, bool)>,
    games_dirty: bool,
}

impl Lobby {
    /// `key`: for the games' intro seeds.
    pub fn new(timing: Timing, key: [u8; 16]) -> Self {
        Lobby {
            timing,
            games: Vec::new(),
            peers: (0..MAX_PEERS + MAX_SLOTS).map(|_| None).collect(),
            next_id: 1,
            key,
            out: Vec::new(),
            games_dirty: false,
        }
    }

    /// What to send: to a peer, the message, reliable or not.
    pub fn take_out(&mut self) -> Vec<(u8, Message, bool)> {
        std::mem::take(&mut self.out)
    }

    pub fn games(&self) -> usize {
        self.games.len()
    }

    fn listings(&self) -> Vec<Listing> {
        self.games.iter().map(Game::listing).collect()
    }

    fn name(&self, peer: u8) -> String {
        self.peers[peer as usize]
            .as_ref()
            .map_or_else(String::new, |p| p.name.clone())
    }

    /// The game a hosting console carried across its start for the race's
    /// load (`Carry`, ours): made again as it was, this console's own
    /// player (peer 0) in its slot, every other member a ghost in the peer
    /// table past the server's peers until its REJOIN, or gone as a silent
    /// racer after `RELAUNCH_SILENCE_MS`.
    pub fn resume(&mut self, carry: &Carry, now: f64) {
        let room = &carry.room;
        // Carried back to the room after a race (`BackToRoom`), or into one.
        let to_room = room.phase == Phase::Room as u8;
        let mut settings = room.settings.clone();
        settings.password = carry.password.clone();
        let car_of = |slot: u8| {
            carry
                .cars
                .iter()
                .find(|(s, _)| *s == slot)
                .map(|(_, car)| car.clone())
                .unwrap_or_default()
        };
        let mut seats = Vec::new();
        for (i, member) in room.members.iter().enumerate().take(MAX_SLOTS) {
            let peer = if member.slot == room.you {
                0
            } else {
                let ghost = MAX_PEERS + i;
                self.peers[ghost] = Some(LobbyPeer {
                    ghost_until: Some(now + RELAUNCH_SILENCE_MS),
                    name: member.name.clone(),
                    key: carry.token(member.slot),
                    game: Some(room.id),
                    car: car_of(member.slot),
                    car_in: Vec::new(),
                    car_next: 0,
                    chat_at: None,
                    relays: (CAR_RELAYS, now),
                    car_due: false,
                });
                ghost as u8
            };
            seats.push(Seat {
                slot: member.slot,
                peer,
                ready: member.ready,
                state: member.state,
            });
        }
        if let Some(own) = self.peers[0].as_mut() {
            own.game = Some(room.id);
            own.car = carry.car.clone();
        }
        self.games.retain(|g| g.id != room.id);
        self.games.push(Game {
            id: room.id,
            settings,
            seed: room.seed,
            racers: if to_room {
                Vec::new()
            } else {
                seats.iter().map(|s| s.slot).collect()
            },
            seats,
            host_state: if to_room {
                host_state::ROOM
            } else {
                room.host_state.max(host_state::STARTING)
            },
            countdown_at: None,
            deadline: None,
            start_at: None,
            since: now,
            results_shown: false,
            restart_asked: false,
            results: room.results.clone(),
            leader: room.leader,
            led_since: 0,
            away_until: now + RELAUNCH_SILENCE_MS,
            dirty: true,
            sent_at: f64::NEG_INFINITY,
        });
        self.next_id = self.next_id.max(room.id.wrapping_add(1));
        self.games_dirty = true;
    }

    /// Ghosts whose time passed leave their game as a silent racer does.
    fn ghosts_gone(&mut self, now: f64) {
        for ghost in MAX_PEERS..self.peers.len() {
            let gone = self.peers[ghost]
                .as_ref()
                .and_then(|p| p.ghost_until)
                .is_some_and(|until| now >= until);
            if gone {
                self.leave(ghost as u8, now);
                self.peers[ghost] = None;
            }
        }
    }

    pub fn peer_joined(&mut self, peer: u8, name: &str) {
        if peer as usize >= MAX_PEERS {
            return;
        }
        self.peers[peer as usize] = Some(LobbyPeer {
            ghost_until: None,
            name: crate::net_wire::wire_name(name, PLAYER_NAME_LEN),
            key: 0,
            game: None,
            car: Vec::new(),
            car_in: Vec::new(),
            car_next: 0,
            chat_at: None,
            relays: (CAR_RELAYS, 0.0),
            car_due: false,
        });
        let games = self.listings();
        self.out.push((peer, Message::Games(games), true));
    }

    /// The key of a joined peer's connection.
    pub fn set_key(&mut self, peer: u8, key: u32) {
        if let Some(Some(p)) = self.peers.get_mut(peer as usize) {
            p.key = key;
        }
    }

    pub fn peer_left(&mut self, peer: u8, now: f64) {
        if peer as usize >= MAX_PEERS {
            return;
        }
        self.leave(peer, now);
        self.peers[peer as usize] = None;
    }

    fn notice(&mut self, peer: u8, notice: Notice, slot: u8, name: &str) {
        self.out.push((
            peer,
            Message::GameNotice {
                notice,
                slot,
                name: name.to_string(),
            },
            true,
        ));
    }

    fn game_of(&self, peer: u8) -> Option<(usize, usize)> {
        let id = self.peers.get(peer as usize)?.as_ref()?.game?;
        let gi = self.games.iter().position(|g| g.id == id)?;
        let si = self.games[gi].seat(peer)?;
        Some((gi, si))
    }

    /// A peer's car description to another, in fragments.
    fn send_car(&mut self, from: u8, slot: u8, to: u8) {
        let Some(car) = self.peers[from as usize]
            .as_ref()
            .map(|p| p.car.clone())
            .filter(|c| !c.is_empty())
        else {
            return;
        };
        let fragments = car.len().div_ceil(DESCRIPTION_FRAGMENT) as u8;
        for (i, chunk) in car.chunks(DESCRIPTION_FRAGMENT).enumerate() {
            self.out.push((
                to,
                Message::CarDescription {
                    slot,
                    fragment: i as u8,
                    fragments,
                    bytes: chunk.to_vec(),
                },
                true,
            ));
        }
    }

    /// A peer's car to the others of its game, now or when it may go again
    /// ([`CAR_RELAY_MS`], `poll`).
    fn relay_car(&mut self, peer: u8, now: f64) {
        let seated = self.game_of(peer);
        let Some(p) = self.peers[peer as usize].as_mut() else {
            return;
        };
        let Some((gi, si)) = seated else {
            p.car_due = false;
            return;
        };
        let (left, at) = p.relays;
        let left = (left + (now - at).max(0.0) / CAR_RELAY_MS).min(CAR_RELAYS);
        p.car_due = left < 1.0;
        p.relays = (if p.car_due { left } else { left - 1.0 }, now);
        if p.car_due {
            return;
        }
        let slot = self.games[gi].seats[si].slot;
        let others: Vec<u8> = self.games[gi]
            .seats
            .iter()
            .filter(|s| s.peer != peer)
            .map(|s| s.peer)
            .collect();
        for other in others {
            self.send_car(peer, slot, other);
        }
    }

    /// Out of its game: a racer's result 0xC and "%s disconnected" in a
    /// race; the host gone ends the game for all (`0x6099C0`).
    fn leave(&mut self, peer: u8, now: f64) {
        let Some((gi, si)) = self.game_of(peer) else {
            if let Some(Some(p)) = self.peers.get_mut(peer as usize) {
                p.game = None;
            }
            return;
        };
        let name = self.name(peer);
        self.peers[peer as usize].as_mut().unwrap().game = None;
        self.games_dirty = true;
        let seat = self.games[gi].seats.remove(si);
        if seat.slot == 0 {
            let game = self.games.remove(gi);
            for s in &game.seats {
                if let Some(p) = self.peers[s.peer as usize].as_mut() {
                    p.game = None;
                }
                self.notice(s.peer, Notice::HostQuit, 0, &name);
            }
            return;
        }
        let game = &mut self.games[gi];
        game.dirty = true;
        if game.host_state != host_state::ROOM && game.racers.contains(&seat.slot) {
            if game.outrun() {
                let at_ms = game.start_at.map_or(0, |start| wire_ms(now - start));
                game.outrun_place(seat.slot, RESULT_DISCONNECTED, at_ms);
                game.outrun_left(at_ms);
            }
            let order = game.results.iter().filter(|r| r.result != 0).count() as u8 + 1;
            if let Some(row) = game
                .results
                .iter_mut()
                .find(|r| r.slot == seat.slot && r.result == RESULT_NONE)
            {
                row.result = RESULT_DISCONNECTED;
                row.order = order;
            }
            let peers: Vec<u8> = game.seats.iter().map(|s| s.peer).collect();
            for p in peers {
                self.notice(p, Notice::Disconnected, seat.slot, &name);
            }
        }
        let game = &mut self.games[gi];
        if game.countdown_at.is_some() && game.seats.len() < 2 {
            game.countdown_at = None;
            let peers: Vec<u8> = game.seats.iter().map(|s| s.peer).collect();
            for p in peers {
                self.notice(p, Notice::InsufficientPlayers, 0, "");
            }
        }
        let game = &mut self.games[gi];
        let before_race = (host_state::STARTING..=host_state::READY).contains(&game.host_state)
            && !game.results_shown;
        if before_race && game.racer_seats().count() < 2 {
            let peers: Vec<u8> = game.seats.iter().map(|s| s.peer).collect();
            for p in peers {
                self.notice(p, Notice::NotEnoughPlayers, 0, "");
            }
            Self::back_to_room(&mut self.games[gi], now, &mut self.out);
        }
    }

    /// Back in the room: ready flags and states cleared, the results kept
    /// for the screen until the next start (ours: the next race's expiry
    /// leaves the race, `0x609750`).
    fn back_to_room(game: &mut Game, now: f64, out: &mut Vec<(u8, Message, bool)>) {
        game.host_state = host_state::ROOM;
        game.away_until = now + RELAUNCH_SILENCE_MS;
        game.countdown_at = None;
        game.deadline = None;
        game.start_at = None;
        game.results_shown = false;
        game.restart_asked = false;
        for s in &mut game.seats {
            s.ready = false;
            s.state = client_state::ROOM;
            out.push((
                s.peer,
                Message::SStateChange {
                    state: host_state::ROOM,
                    at_ms: 0,
                },
                true,
            ));
        }
        game.dirty = true;
    }

    /// The session begun (`0x4BB6E0`): host state 1, every member a racer,
    /// its 15 s deadline; a Restart says so first (RESTARTLOAD).
    fn start_session(
        game: &mut Game,
        now: f64,
        restart: bool,
        timing: &Timing,
        out: &mut Vec<(u8, Message, bool)>,
        names: &[String],
    ) {
        game.host_state = host_state::STARTING;
        game.countdown_at = None;
        game.start_at = None;
        game.results_shown = false;
        game.restart_asked = false;
        let deadline = now + timing.start_deadline_ms;
        game.deadline = Some(deadline);
        game.racers = game.seats.iter().map(|s| s.slot).collect();
        // An outrun's series: each on another track, the points kept and
        // the last one's winner first; a new one from none, the host's car
        // on the pole.
        let mut held = [0; MAX_SLOTS];
        // The intro's draw, another at each start from the room as the
        // original's start message has its `SEED` (`0x744B8F`, `0x4D27EC`);
        // a restart sends none, so its scene is the same one. Outruns draw
        // their track and grid by it at each race.
        if !restart || game.outrun() {
            game.seed = native_math::advance(game.seed);
        }
        if game.outrun() {
            if restart {
                for row in &game.results {
                    held[usize::from(row.slot)] = row.points;
                }
            } else {
                game.settings.track = 0;
            }
            game.settings.track = lan_outrun::next_track(game.seed, game.settings.track);
            if !restart || !game.racers.contains(&game.leader) {
                game.leader = 0;
            }
            game.led_since = 0;
        } else {
            game.leader = NO_LEADER;
        }
        game.results = game
            .seats
            .iter()
            .map(|s| ResultRow {
                slot: s.slot,
                name: names[s.peer as usize].clone(),
                result: RESULT_NONE,
                race_ms: 0,
                best_lap_ms: 0,
                points: held[usize::from(s.slot)],
                order: 0,
            })
            .collect();
        for s in &mut game.seats {
            s.state = client_state::ROOM;
            if restart {
                out.push((
                    s.peer,
                    Message::RestartLoad {
                        at_ms: wire_ms(deadline),
                    },
                    true,
                ));
            }
            out.push((
                s.peer,
                Message::SStateChange {
                    state: host_state::STARTING,
                    at_ms: wire_ms(deadline),
                },
                true,
            ));
        }
        game.dirty = true;
    }

    /// The keys of a game's members by slot, for the host's carry.
    fn keys(&self, id: u16) -> Vec<(u8, u32)> {
        let seats = self
            .games
            .iter()
            .filter(|g| g.id == id)
            .flat_map(|g| &g.seats);
        seats
            .filter_map(|s| {
                let p = self.peers[s.peer as usize].as_ref()?;
                (p.key != 0).then_some((s.slot, p.key))
            })
            .collect()
    }

    fn names(&self) -> Vec<String> {
        (0..self.peers.len()).map(|p| self.name(p as u8)).collect()
    }

    /// A message from a peer (0 the server's own player).
    pub fn on_message(&mut self, peer: u8, message: Message, now: f64) {
        if self.peers.get(peer as usize).map_or(true, |p| p.is_none()) {
            return;
        }
        match message {
            Message::CreateGame(settings) => {
                self.leave(peer, now);
                let Some(settings) =
                    check_settings(&settings).filter(|_| self.games.len() < MAX_GAMES)
                else {
                    self.notice(peer, Notice::Invalid, 0, "");
                    return;
                };
                let id = loop {
                    let id = self.next_id;
                    self.next_id = self.next_id.wrapping_add(1).max(1);
                    if self.games.iter().all(|g| g.id != id) {
                        break id;
                    }
                };
                let seed = crate::net_wire::siphash24(&self.key, &id.to_le_bytes()) as u32;
                self.games.push(Game {
                    id,
                    settings,
                    seed,
                    seats: vec![Seat {
                        slot: 0,
                        peer,
                        ready: false,
                        state: client_state::ROOM,
                    }],
                    host_state: host_state::ROOM,
                    countdown_at: None,
                    deadline: None,
                    start_at: None,
                    since: now,
                    results_shown: false,
                    restart_asked: false,
                    racers: Vec::new(),
                    results: Vec::new(),
                    leader: NO_LEADER,
                    led_since: 0,
                    away_until: f64::NEG_INFINITY,
                    dirty: true,
                    sent_at: now,
                });
                self.peers[peer as usize].as_mut().unwrap().game = Some(id);
                self.games_dirty = true;
            }
            Message::JoinGame { id, password } => {
                if self.peers[peer as usize].as_ref().unwrap().game == Some(id) {
                    // Already seated, its screen lost (a console back from
                    // a race that left the room's screen): the room and
                    // the others' cars again, so its join ends (ours).
                    let Some((gi, _)) = self.game_of(peer) else {
                        return;
                    };
                    let others: Vec<(u8, u8)> = self.games[gi]
                        .seats
                        .iter()
                        .filter(|s| s.peer != peer)
                        .map(|s| (s.peer, s.slot))
                        .collect();
                    self.games[gi].dirty = true;
                    for (other, other_slot) in others {
                        self.send_car(other, other_slot, peer);
                    }
                    self.relay_car(peer, now);
                    return;
                }
                let refusal = match self.games.iter().find(|g| g.id == id) {
                    None => Some(Notice::NoGame),
                    Some(g) if g.started() => Some(Notice::Started),
                    Some(g)
                        if !g.settings.password.is_empty() && g.settings.password != password =>
                    {
                        Some(Notice::Password)
                    }
                    Some(g) if g.seats.len() >= g.settings.max_players as usize => {
                        Some(Notice::Full)
                    }
                    Some(_) => None,
                };
                if let Some(notice) = refusal {
                    self.notice(peer, notice, 0, "");
                    return;
                }
                self.leave(peer, now);
                let gi = self.games.iter().position(|g| g.id == id).unwrap();
                let game = &mut self.games[gi];
                let slot = (0..MAX_SLOTS as u8)
                    .find(|s| !game.seats.iter().any(|seat| seat.slot == *s))
                    .unwrap();
                let others: Vec<(u8, u8)> = game.seats.iter().map(|s| (s.peer, s.slot)).collect();
                game.seats.push(Seat {
                    slot,
                    peer,
                    ready: false,
                    state: client_state::ROOM,
                });
                game.dirty = true;
                self.peers[peer as usize].as_mut().unwrap().game = Some(id);
                self.games_dirty = true;
                for (other, other_slot) in others {
                    self.send_car(other, other_slot, peer);
                }
                self.relay_car(peer, now);
            }
            Message::Rejoin { id, slot, token } => {
                let seat = |games: &[Game]| {
                    let gi = games.iter().position(|g| g.id == id)?;
                    let si = games[gi].seats.iter().position(|s| s.slot == slot)?;
                    Some((gi, si))
                };
                // The slot's seat: a ghost (the hosting console started
                // again), or the player's own old connection, silent since
                // its console started again (a server that did not). Either
                // way the key of the connection it had is its proof: the
                // room tells its members everything else.
                let old = seat(&self.games).map(|(gi, si)| self.games[gi].seats[si].peer);
                if old == Some(peer) {
                    return;
                }
                let proven = old
                    .and_then(|old| self.peers.get(old as usize)?.as_ref())
                    .is_some_and(|p| p.key != 0 && p.key == token);
                if proven {
                    self.leave(peer, now);
                }
                // Looked up again: leaving moves the seats and the games.
                let (Some(old), true, Some((gi, si))) = (old, proven, seat(&self.games)) else {
                    self.notice(peer, Notice::NoGame, 0, "");
                    return;
                };
                let old = old as usize;
                let car = if old >= MAX_PEERS {
                    self.peers[old].take().map(|g| g.car)
                } else {
                    self.peers[old].as_mut().map(|p| {
                        p.game = None;
                        p.car.clone()
                    })
                }
                .unwrap_or_default();
                let game = &mut self.games[gi];
                game.seats[si].peer = peer;
                game.dirty = true;
                let others: Vec<(u8, u8)> = game
                    .seats
                    .iter()
                    .filter(|s| s.peer != peer)
                    .map(|s| (s.peer, s.slot))
                    .collect();
                if let Some(p) = self.peers[peer as usize].as_mut() {
                    p.game = Some(id);
                    if p.car.is_empty() {
                        p.car = car;
                    }
                }
                self.games_dirty = true;
                for (other, other_slot) in others {
                    self.send_car(other, other_slot, peer);
                    self.send_car(peer, slot, other);
                }
            }
            Message::LeaveGame => self.leave(peer, now),
            Message::Ready { ready } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &mut self.games[gi];
                // On the results, a client's OK to the host's restart.
                let answers = game.restart_asked && ready;
                if game.seats[si].slot == 0 || !(answers || game.host_state == host_state::ROOM) {
                    return;
                }
                game.seats[si].ready = ready;
                // Cancel Ready stops a countdown under way (ours).
                if !ready {
                    game.countdown_at = None;
                    self.games_dirty = true;
                }
                game.dirty = true;
            }
            Message::Kick { slot } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &self.games[gi];
                if game.seats[si].slot != 0 || slot == 0 || game.host_state != host_state::ROOM {
                    return;
                }
                if let Some(target) = game.seats.iter().find(|s| s.slot == slot).map(|s| s.peer) {
                    self.notice(target, Notice::Kicked, slot, "");
                    self.leave(target, now);
                }
            }
            Message::Chat { to, text } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let text = text.trim().to_string();
                let Some(sender) = self.peers[peer as usize].as_mut() else {
                    return;
                };
                if text.is_empty() || sender.chat_at.is_some_and(|at| now - at < CHAT_GAP_MS) {
                    return;
                }
                sender.chat_at = Some(now);
                let name = sender.name.clone();
                let game = &self.games[gi];
                let from = game.seats[si].slot;
                // The room's, or the one player's and the sender's own copy;
                // never to oneself (the player menu offers it on no own row).
                let to_peers: Vec<u8> = if to == CHAT_ROOM {
                    game.seats.iter().map(|seat| seat.peer).collect()
                } else {
                    match game.seats.iter().find(|seat| seat.slot == to) {
                        Some(target) if to != from => vec![target.peer, peer],
                        _ => return,
                    }
                };
                for other in to_peers {
                    let live = self
                        .peers
                        .get(other as usize)
                        .and_then(Option::as_ref)
                        .is_some_and(|p| p.ghost_until.is_none());
                    if live {
                        self.out.push((
                            other,
                            Message::ChatLine {
                                from,
                                to,
                                name: name.clone(),
                                text: text.clone(),
                            },
                            true,
                        ));
                    }
                }
            }
            Message::StartRace => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &mut self.games[gi];
                if game.seats[si].slot == 0 && game.can_start() {
                    game.countdown_at = Some(now);
                    game.dirty = true;
                    self.games_dirty = true;
                }
            }
            Message::RestartLoad { .. } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &mut self.games[gi];
                // An outrun has no Restart: its series goes on by itself.
                let allowed = game.seats[si].slot == 0
                    && !game.outrun()
                    && game.results_shown
                    && game.seats.len() >= 2;
                if allowed && !game.restart_asked {
                    let deadline = now + RESTART_ANSWER_MS;
                    game.restart_asked = true;
                    game.deadline = Some(deadline);
                    for s in &mut game.seats {
                        s.ready = false;
                        // The page's seconds to the next race with it.
                        self.out.push((
                            s.peer,
                            Message::SStateChange {
                                state: host_state::LOADING,
                                at_ms: wire_ms(deadline),
                            },
                            true,
                        ));
                    }
                    game.dirty = true;
                    let others: Vec<u8> = game
                        .seats
                        .iter()
                        .filter(|s| s.slot != 0)
                        .map(|s| s.peer)
                        .collect();
                    for p in others {
                        self.notice(p, Notice::RestartRequested, 0, "");
                    }
                }
            }
            Message::CStateChange { state } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &mut self.games[gi];
                let slot = game.seats[si].slot;
                let allowed = game.racers.contains(&slot)
                    && match state {
                        client_state::LOADING => game.host_state == host_state::STARTING,
                        client_state::READY => {
                            (host_state::STARTING..=host_state::READY).contains(&game.host_state)
                                && !game.results_shown
                        }
                        client_state::STARTED => game.host_state == host_state::RACING,
                        _ => false,
                    };
                if allowed && state > game.seats[si].state {
                    game.seats[si].state = state;
                    game.dirty = true;
                }
            }
            Message::CarDescription {
                fragment,
                fragments,
                bytes,
                ..
            } => {
                let p = self.peers[peer as usize].as_mut().unwrap();
                if fragment == 0 {
                    p.car_in.clear();
                    p.car_next = 0;
                }
                if fragment != p.car_next
                    || fragments as usize > DESCRIPTION_FRAGMENTS
                    || p.car_in.len() + bytes.len() > DESCRIPTION_MAX
                {
                    p.car_in.clear();
                    p.car_next = 0;
                    return;
                }
                p.car_in.extend_from_slice(&bytes);
                p.car_next += 1;
                if p.car_next < fragments {
                    return;
                }
                p.car = std::mem::take(&mut p.car_in);
                p.car_next = 0;
                if let Some((gi, _)) = self.game_of(peer) {
                    self.relay_car(peer, now);
                    self.games[gi].dirty = true;
                }
            }
            Message::Score {
                lap,
                distance,
                points,
                ..
            } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &self.games[gi];
                if game.host_state != host_state::RACING {
                    return;
                }
                let slot = game.seats[si].slot;
                for s in game.seats.iter().filter(|s| s.peer != peer) {
                    let score = Message::Score {
                        slot,
                        lap,
                        distance,
                        points,
                    };
                    // One still to go is this one's place: the newest says
                    // it all.
                    let waiting = self.out.iter_mut().find(|(to, message, _)| {
                        *to == s.peer
                            && matches!(message, Message::Score { slot: of, .. } if *of == slot)
                    });
                    match waiting {
                        Some((_, message, _)) => *message = score,
                        None => self.out.push((s.peer, score, false)),
                    }
                }
            }
            Message::DriverFinish {
                result,
                race_ms,
                best_lap_ms,
                points,
                ..
            } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &mut self.games[gi];
                // An outrun's results are its judge's.
                if game.host_state != host_state::RACING || game.outrun() {
                    return;
                }
                let slot = game.seats[si].slot;
                let order = game.results.iter().filter(|r| r.result != 0).count() as u8 + 1;
                let Some(row) = game
                    .results
                    .iter_mut()
                    .find(|r| r.slot == slot && r.result == RESULT_NONE)
                else {
                    return;
                };
                // A player speaks for itself: finished or not, never
                // disconnected (the server's).
                let result = own_result(result);
                row.result = result;
                row.race_ms = race_ms;
                row.best_lap_ms = best_lap_ms;
                row.points = points;
                row.order = order;
                game.dirty = true;
                for s in game.seats.iter().filter(|s| s.peer != peer) {
                    self.out.push((
                        s.peer,
                        Message::DriverFinish {
                            slot,
                            result,
                            race_ms,
                            best_lap_ms,
                            points,
                        },
                        true,
                    ));
                }
            }
            // The judge is the host's console (`lan_outrun::Judge`).
            Message::OutrunLeads { slot, at_ms } | Message::OutrunLost { slot, at_ms } => {
                let Some((gi, si)) = self.game_of(peer) else {
                    return;
                };
                let game = &mut self.games[gi];
                let racing = game.host_state == host_state::RACING
                    && game.outrun()
                    && game.seats[si].slot == 0
                    && game
                        .results
                        .iter()
                        .any(|r| r.slot == slot && r.result == RESULT_NONE);
                if !racing {
                    return;
                }
                // The host's word for the race's time, near the server's own.
                let race_ms = game.start_at.map_or(0.0, |start| now - start);
                let at_ms = at_ms.min(wire_ms(race_ms + START_NEAR_MS));
                if matches!(message, Message::OutrunLeads { .. }) {
                    game.outrun_led(slot, at_ms);
                } else {
                    game.outrun_place(slot, RESULT_LOST, at_ms);
                    game.outrun_left(at_ms);
                }
            }
            _ => {}
        }
    }

    /// The games' clocks, and each changed room to its members. `pings`:
    /// each peer's round trip (ms), `None` unknown.
    pub fn poll(&mut self, now: f64, pings: &[Option<f64>]) {
        self.ghosts_gone(now);
        for peer in 0..self.peers.len() {
            if self.peers[peer].as_ref().is_some_and(|p| p.car_due) {
                self.relay_car(peer as u8, now);
            }
        }
        let names = self.names();
        let timing = self.timing;
        for gi in 0..self.games.len() {
            let game = &mut self.games[gi];
            match game.host_state {
                host_state::ROOM => {
                    if let Some(at) = game.countdown_at {
                        if countdown_done(now - at, timing.countdown_step_ms) {
                            Self::start_session(game, now, false, &timing, &mut self.out, &names);
                            self.games_dirty = true;
                        }
                    }
                }
                host_state::STARTING => {
                    if game.racer_seats().all(|s| s.state >= client_state::LOADING) {
                        // 1 to 2 once every peer is past 2; 3 and 4 at once,
                        // the hub having no car of its own to load (ours).
                        game.host_state = host_state::WAITING;
                        game.deadline = None;
                        game.dirty = true;
                    } else if game.deadline.is_some_and(|d| now >= d) {
                        let peers: Vec<u8> = game.seats.iter().map(|s| s.peer).collect();
                        for p in peers {
                            self.out.push((
                                p,
                                Message::GameNotice {
                                    notice: Notice::CannotStart,
                                    slot: 0,
                                    name: String::new(),
                                },
                                true,
                            ));
                        }
                        Self::back_to_room(game, now, &mut self.out);
                        self.games_dirty = true;
                    }
                }
                host_state::WAITING => {
                    if game.racer_seats().all(|s| s.state >= client_state::READY) {
                        game.host_state = host_state::READY;
                        game.since = now;
                        game.dirty = true;
                    }
                }
                host_state::READY => {
                    if now - game.since >= timing.ready_wait_ms {
                        let one_way = game
                            .racer_seats()
                            .filter(|s| s.peer != 0)
                            .filter_map(|s| pings.get(s.peer as usize).copied().flatten())
                            .map(|rtt| rtt * 0.5)
                            .fold(0.0, f64::max)
                            .min(START_LATENCY_MAX_MS);
                        let start = now + one_way * START_LATENCY_FACTOR + START_MARGIN_MS;
                        game.host_state = host_state::RACING;
                        game.start_at = Some(start);
                        for s in &game.seats {
                            self.out.push((
                                s.peer,
                                Message::SStateChange {
                                    state: host_state::RACING,
                                    at_ms: wire_ms(start),
                                },
                                true,
                            ));
                        }
                        game.dirty = true;
                    }
                }
                host_state::RACING => {
                    if game.results.iter().all(|r| r.result != RESULT_NONE) {
                        let next = now + timing.next_race_ms;
                        game.host_state = host_state::LOADING;
                        game.results_shown = true;
                        game.deadline = Some(next);
                        for s in &game.seats {
                            self.out.push((
                                s.peer,
                                Message::SStateChange {
                                    state: host_state::LOADING,
                                    at_ms: wire_ms(next),
                                },
                                true,
                            ));
                        }
                        game.dirty = true;
                        self.games_dirty = true;
                    }
                }
                host_state::LOADING if game.restart_asked && game.seats.len() >= 2 => {
                    let unanswered = |s: &Seat| s.slot != 0 && !s.ready;
                    if !game.seats.iter().any(unanswered) {
                        Self::start_session(game, now, true, &timing, &mut self.out, &names);
                        self.games_dirty = true;
                    } else if game.deadline.is_some_and(|d| now >= d + RESTART_MARGIN_MS) {
                        let silent = game.seats.iter().filter(|s| unanswered(s));
                        for p in silent.map(|s| s.peer).collect::<Vec<_>>() {
                            self.notice(p, Notice::Kicked, 0, "");
                            self.leave(p, now);
                        }
                    }
                }
                host_state::LOADING if game.results_shown => {
                    if game.deadline.is_some_and(|d| now >= d) {
                        if game.outrun_goes_on() {
                            Self::start_session(game, now, true, &timing, &mut self.out, &names);
                        } else {
                            Self::back_to_room(game, now, &mut self.out);
                        }
                        self.games_dirty = true;
                    }
                }
                _ => {}
            }
            let game = &mut self.games[gi];
            let refresh = matches!(game.phase(), Phase::Room | Phase::Countdown)
                && now - game.sent_at >= ROOM_REFRESH_MS;
            if game.dirty || refresh {
                game.dirty = false;
                game.sent_at = now;
                let room = |you: u8| RoomState {
                    id: game.id,
                    settings: GameSettings {
                        password: String::new(),
                        ..game.settings.clone()
                    },
                    locked: !game.settings.password.is_empty(),
                    seed: game.seed,
                    you,
                    host_state: game.host_state,
                    phase: game.phase() as u8,
                    countdown_ms: game.countdown_at.map(wire_ms),
                    start_ms: game.start_at.map(wire_ms),
                    deadline_ms: game.deadline.map(wire_ms),
                    members: game
                        .seats
                        .iter()
                        .map(|s| RoomMember {
                            slot: s.slot,
                            name: names[s.peer as usize].clone(),
                            ready: s.ready,
                            state: s.state,
                            ping_ms: if s.peer == 0 {
                                0
                            } else {
                                pings
                                    .get(s.peer as usize)
                                    .copied()
                                    .flatten()
                                    .map_or(0, |p| p.round().clamp(0.0, 65535.0) as u16)
                            },
                            car: self.peers[s.peer as usize]
                                .as_ref()
                                .is_some_and(|p| !p.car.is_empty()),
                        })
                        .collect(),
                    results: game.results.clone(),
                    leader: game.leader,
                };
                for s in &game.seats {
                    self.out
                        .push((s.peer, Message::GameRoom(Box::new(room(s.slot))), true));
                }
            }
        }
        if self.games_dirty {
            self.games_dirty = false;
            let games = self.listings();
            for (peer, p) in self.peers.iter().enumerate() {
                if p.is_some() {
                    self.out
                        .push((peer as u8, Message::Games(games.clone()), true));
                }
            }
        }
    }

    /// Each peer's route for the hub: its driver number (its slot in its
    /// game) and the peers its cars go to, every other member of its game
    /// above state 4 (`0x5895C0`); none out of a game.
    pub fn routes(&self) -> Vec<(u8, u8, u32)> {
        let mut routes = Vec::new();
        for (peer, p) in self.peers.iter().enumerate() {
            let Some(p) = p else {
                continue;
            };
            let peer = peer as u8;
            let route = p
                .game
                .and_then(|id| self.games.iter().find(|g| g.id == id))
                .and_then(|g| {
                    let seat = g.seats.iter().find(|s| s.peer == peer)?;
                    let relay = g
                        .seats
                        .iter()
                        .filter(|s| s.peer != peer && s.state > 4)
                        .fold(0u32, |bits, s| bits | 1 << s.peer);
                    Some((seat.slot, relay))
                });
            let (driver, relay) = route.unwrap_or((0, 0));
            routes.push((peer, driver, relay));
        }
        routes
    }

    /// How long a peer may be silent now: its game's allowance, the room's
    /// out of one.
    fn silence_ms(&self, peer: u8, now: f64) -> f64 {
        self.game_of(peer)
            .map_or(ROOM_SILENCE_MS, |(gi, _)| self.games[gi].silence_ms(now))
    }
}

// ---------------------------------------------------------------------------
// A player's side.

/// What a player's own car is now, for its CARSPAM: the session sends what
/// each channel's rate makes due.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct OwnCar {
    pub position: [f32; 3],
    /// x, y, z, w.
    pub rotation: [f32; 4],
    /// m/s/s.
    pub acceleration: [f32; 3],
    /// The bottle's nitrous, seconds.
    pub nitrous: f32,
    /// `net_wire::flags`.
    pub flags: u8,
    /// A drag's Control, 0..1.
    pub drag_control: f32,
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    /// 0 reverse, 1 neutral, 2 first.
    pub gear: u8,
    pub hydraulics: [f32; 4],
    /// -1..1.
    pub steering: f32,
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
    pub rpm: f32,
}

/// A racer's latest SCORE.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Score {
    pub lap: u8,
    pub distance: f32,
    pub points: i32,
}

/// A remote car: each channel's newest values and the blend that draws it.
#[derive(Clone, Debug, Default)]
pub struct Remote {
    /// Channel 0's newest, and its host time (ms).
    pub pose: Option<SpamPose>,
    pub pose_ms: f64,
    /// Channel 1's newest, and its host time.
    pub motion: Option<SpamMotion>,
    pub motion_ms: f64,
    pub hydraulics: Option<[f32; 4]>,
    pub controls: Option<SpamControls>,
    /// When the newest arrived, local ms.
    pub received_ms: f64,
    /// CARSPAMs taken, and of each channel.
    pub packets: u32,
    pub channels: [u32; 4],
    car: RemoteCar,
}

impl Remote {
    fn take(&mut self, spam: CarSpam, now: f64) {
        let t = f64::from(spam.sim_time) * 1000.0;
        if self.pose.is_some() && t <= self.pose_ms {
            return;
        }
        self.pose = spam.pose;
        self.pose_ms = t;
        self.channels[0] += 1;
        if let Some(m) = spam.motion {
            self.motion = Some(m);
            self.motion_ms = t;
            self.channels[1] += 1;
        }
        if spam.hydraulics.is_some() {
            self.hydraulics = spam.hydraulics;
            self.channels[2] += 1;
        }
        if spam.controls.is_some() {
            self.controls = spam.controls;
            self.channels[3] += 1;
        }
        self.received_ms = now;
        self.packets += 1;
        if let Some(state) = self.state() {
            self.car.push(state);
        }
    }

    /// The newest snapshot as `net_remote_car` takes it: channel 0's place
    /// and turn, channel 1's velocities carried to channel 0's time by its
    /// acceleration as the original carries a node (`0x5EF470`: v += (ax,
    /// ay, 0) dt).
    pub fn state(&self) -> Option<net_remote_car::State> {
        let pose = self.pose?;
        let (velocity, angular_velocity) = match self.motion {
            Some(m) => {
                let dt =
                    ((self.pose_ms - self.motion_ms) / 1000.0).clamp(0.0, CARRIED_MAX_S) as f32;
                (
                    [
                        m.velocity[0] + pose.acceleration[0] * dt,
                        m.velocity[1] + pose.acceleration[1] * dt,
                        m.velocity[2],
                    ],
                    m.angular_velocity,
                )
            }
            None => ([0.0; 3], [0.0; 3]),
        };
        Some(net_remote_car::State {
            time_ms: self.pose_ms,
            position: pose.position,
            rotation: pose.rotation,
            velocity,
            angular_velocity,
        })
    }
}

/// What a session tells its screens and its race.
#[derive(Clone, Debug, PartialEq)]
pub enum SessionEvent {
    /// The LAN server took this player.
    Connected,
    /// The LAN server said no (another build or data, full, busy).
    Refused(Refusal),
    /// The LAN server lost: no answer, its silence (`View::silence_ms`), or
    /// it closed; in a race "The connection has been lost".
    ConnectionLost,
    /// In a game, created or joined.
    JoinedGame { id: u16 },
    /// Out of the game, back in the lobby.
    LeftGame,
    /// The server's word about the game (a refusal, a kick, the host gone,
    /// a start that failed, "%s disconnected", a restart).
    Notice {
        notice: Notice,
        slot: u8,
        name: String,
    },
    /// SSTATECHANGE(1): load the race the room's settings name, then call
    /// [`Session::race_loaded`].
    LoadRace { restart: bool },
    /// SSTATECHANGE(6): the start, local ms (the caller's clock).
    RaceStart { start_ms: f64 },
    /// Every result in: the results page; back to the room at `next_ms`
    /// when others remain.
    Results { next_ms: Option<f64> },
    /// Back in the room after a race or a start that failed.
    BackToRoom,
    /// A member's car description arrived (`Session::car_description`).
    CarDescription { slot: u8 },
    /// A racer's DRIVERFINISH.
    DriverFinished { slot: u8, result: u8 },
    /// A chat line in the room: the sender's name, a private line's
    /// (`private`), this player's own (`sent`).
    Chat {
        name: String,
        text: String,
        private: bool,
        sent: bool,
    },
}

impl SessionEvent {
    /// The run log's line: what a player typed is told by its length.
    pub fn line(&self) -> String {
        match self {
            SessionEvent::Chat {
                name,
                text,
                private,
                sent,
            } => format!(
                "Chat {{ name: {name:?}, {} characters, private: {private}, sent: {sent} }}",
                text.chars().count()
            ),
            other => format!("{other:?}"),
        }
    }
}

/// The game a player is in, as its screens show it.
#[derive(Clone, Debug, PartialEq)]
pub struct GameView {
    pub id: u16,
    /// The password left out.
    pub settings: GameSettings,
    pub locked: bool,
    /// The intro's seed (`0x89D00C`).
    pub seed: u32,
    /// This player's slot, its driver number.
    pub you: u8,
    pub is_host: bool,
    pub phase: Phase,
    pub host_state: u8,
    /// This player's own state (CSTATECHANGE's).
    pub own_state: u8,
    /// "Race Countdown: %d": 10 to 2 while shown.
    pub countdown: Option<i32>,
    /// The race's start, the caller's ms.
    pub start_ms: Option<f64>,
    /// The start's deadline or the next race's, the caller's ms.
    pub deadline_ms: Option<f64>,
    /// The host's Start Race allowed.
    pub can_start: bool,
    pub members: Vec<RoomMember>,
    /// In the order shown ([`ranked`]).
    pub results: Vec<ResultRow>,
}

/// The session as its screens read it.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    /// This console holds the LAN server.
    pub hosting: bool,
    /// On the server (a host always).
    pub connected: bool,
    pub server_name: String,
    /// The round trip to the server (a joiner's), ms.
    pub rtt_ms: Option<f64>,
    /// The host's clock now, ms, once known.
    pub host_ms: Option<f64>,
    /// `PC_OL_Lobby`'s rows.
    pub games: Vec<Listing>,
    pub game: Option<GameView>,
}

#[derive(Default)]
struct Sender {
    next: [f64; 4],
}

impl Sender {
    /// The channels due now: none unless channel 0 is (1 to 3 ride only
    /// with it, `0x583710`).
    fn due(&mut self, now: f64) -> u8 {
        if now + CHANNEL_SLACK_MS < self.next[0] {
            return 0;
        }
        let mut mask = 0;
        for ch in 0..4 {
            if ch == 0 || now + CHANNEL_SLACK_MS >= self.next[ch] {
                mask |= 1 << ch;
                let period = 1000.0 / CHANNEL_HZ[ch];
                self.next[ch] = if self.next[ch] + period <= now {
                    now + period
                } else {
                    self.next[ch] + period
                };
            }
        }
        mask
    }
}

/// A player's side of the session, the same for a joiner and the server's
/// own player: what the server said, and what to say to it.
struct View {
    games: Vec<Listing>,
    room: Option<RoomState>,
    /// A game just left, whose rooms still in flight are not taken.
    left: Option<u16>,
    own_state: u8,
    /// RESTARTLOAD heard: the next load is a restart.
    restart: bool,
    /// The race's start heard, its load told once the room says what it is
    /// (an outrun's track, leader and points are the start's own).
    load_race: Option<bool>,
    finished: bool,
    /// `host = local + offset`.
    host_offset: Option<f64>,
    events: Vec<SessionEvent>,
    log: Vec<String>,
    requests: Vec<(Message, bool)>,
    car: Vec<u8>,
    /// A resumed joiner's REJOIN, sent first once connected; nothing else
    /// goes before it (ours, `Carry`).
    rejoin: Option<Message>,
    /// A join asked and not yet answered: the game, and when it went out
    /// ([`JOIN_TIMEOUT_MS`]).
    joining: Option<(u16, Option<f64>)>,
    cars: Vec<Option<Vec<u8>>>,
    cars_in: Vec<(Vec<u8>, u8)>,
    remotes: Vec<Option<Remote>>,
    scores: Vec<Option<Score>>,
    sender: Sender,
    own_spam: Option<RawSpam>,
    score_at: f64,
    /// CARSPAMs made.
    sent: u64,
    /// Back in the room: until then the host's console may be starting
    /// itself again.
    away_until: f64,
}

impl View {
    fn new() -> Self {
        View {
            games: Vec::new(),
            room: None,
            left: None,
            own_state: client_state::ROOM,
            restart: false,
            load_race: None,
            finished: false,
            host_offset: None,
            events: Vec::new(),
            log: Vec::new(),
            requests: Vec::new(),
            car: Vec::new(),
            rejoin: None,
            joining: None,
            cars: vec![None; MAX_SLOTS],
            cars_in: vec![(Vec::new(), 0); MAX_SLOTS],
            remotes: vec![None; MAX_SLOTS],
            scores: vec![None; MAX_SLOTS],
            sender: Sender::default(),
            own_spam: None,
            score_at: f64::NEG_INFINITY,
            sent: 0,
            away_until: f64::NEG_INFINITY,
        }
    }

    /// How long the server may be silent now, as [`Game::silence_ms`].
    fn silence_ms(&self, now: f64) -> f64 {
        match self.room.as_ref().map(|r| Phase::from_u8(r.phase)) {
            None => ROOM_SILENCE_MS,
            Some(Phase::Room | Phase::Countdown) if now >= self.away_until => ROOM_SILENCE_MS,
            Some(Phase::Racing | Phase::Results) => PEER_SILENCE_MS,
            Some(_) => RELAUNCH_SILENCE_MS,
        }
    }

    fn emit(&mut self, event: SessionEvent) {
        self.log.push(event.line());
        self.events.push(event);
    }

    fn request(&mut self, message: Message) {
        self.requests.push((message, true));
    }

    fn host_ms(&self, now: f64) -> Option<f64> {
        self.host_offset.map(|o| now + o)
    }

    fn local_ms(&self, host: u32) -> Option<f64> {
        self.host_offset.map(|o| f64::from(host) - o)
    }

    fn you(&self) -> Option<u8> {
        self.room.as_ref().map(|r| r.you)
    }

    fn reset_race(&mut self) {
        self.remotes = vec![None; MAX_SLOTS];
        self.scores = vec![None; MAX_SLOTS];
        self.sender = Sender::default();
        self.own_spam = None;
        self.finished = false;
    }

    fn forget_cars(&mut self) {
        self.cars = vec![None; MAX_SLOTS];
        self.cars_in = vec![(Vec::new(), 0); MAX_SLOTS];
    }

    /// A join unanswered past [`JOIN_TIMEOUT_MS`]: given up as the server's
    /// "no such game", which the front end shows as "Unable to join".
    fn join_timeout(&mut self, t: f64) {
        if let Some((_, Some(at))) = self.joining {
            if t - at >= JOIN_TIMEOUT_MS {
                self.joining = None;
                self.emit(SessionEvent::Notice {
                    notice: Notice::NoGame,
                    slot: 0,
                    name: String::new(),
                });
            }
        }
    }

    fn out_of_game(&mut self) {
        self.left = self.room.take().map(|r| r.id);
        self.load_race = None;
        self.own_state = client_state::ROOM;
        self.forget_cars();
        self.reset_race();
    }

    fn on_message(&mut self, message: Message, now: f64) {
        match message {
            // Settings no server of this build could hold are none.
            Message::Games(games) => {
                self.games = games;
                self.games
                    .retain(|game| check_settings(&game.settings).is_some());
            }
            Message::GameRoom(room) => {
                if self.left == Some(room.id) || check_settings(&room.settings).is_none() {
                    return;
                }
                // The game asked for answers the join, even the one the view
                // still holds (ours: a console whose screen left a room the
                // server still seats it in, back from a race).
                let asked = self.joining.is_some_and(|(id, _)| id == room.id);
                if asked {
                    self.joining = None;
                }
                if asked || self.room.as_ref().map(|r| r.id) != Some(room.id) {
                    // The members' cars came ahead of the room: kept.
                    self.reset_race();
                    self.own_state = client_state::ROOM;
                    let id = room.id;
                    self.room = Some(*room);
                    self.emit(SessionEvent::JoinedGame { id });
                } else {
                    self.room = Some(*room);
                }
                let phase = self.room.as_ref().map(|r| Phase::from_u8(r.phase));
                if let Some(restart) = self.load_race.take() {
                    if phase != Some(Phase::Room) {
                        self.emit(SessionEvent::LoadRace { restart });
                    }
                }
            }
            Message::ChatLine {
                from,
                to,
                name,
                text,
            } => {
                let Some(you) = self.room.as_ref().map(|room| room.you) else {
                    return;
                };
                self.emit(SessionEvent::Chat {
                    name,
                    text,
                    private: to != CHAT_ROOM,
                    sent: from == you,
                });
            }
            Message::GameNotice { notice, slot, name } => {
                if matches!(
                    notice,
                    Notice::Full | Notice::Started | Notice::Password | Notice::NoGame
                ) {
                    self.joining = None;
                }
                if matches!(notice, Notice::Kicked | Notice::HostQuit) && self.room.is_some() {
                    self.out_of_game();
                    self.emit(SessionEvent::Notice { notice, slot, name });
                    self.emit(SessionEvent::LeftGame);
                } else {
                    self.emit(SessionEvent::Notice { notice, slot, name });
                }
            }
            Message::RestartLoad { .. } => self.restart = true,
            Message::SStateChange { state, at_ms } => {
                if self.room.is_none() {
                    return;
                }
                if let Some(room) = self.room.as_mut() {
                    room.host_state = state;
                }
                match state {
                    host_state::STARTING => {
                        let restart = std::mem::take(&mut self.restart);
                        self.reset_race();
                        self.own_state = client_state::LOADING;
                        self.request(Message::CStateChange {
                            state: client_state::LOADING,
                        });
                        if let Some(room) = self.room.as_mut() {
                            room.phase = Phase::Starting as u8;
                            room.results.clear();
                        }
                        self.load_race = Some(restart);
                    }
                    host_state::RACING => {
                        self.own_state = client_state::STARTED;
                        self.request(Message::CStateChange {
                            state: client_state::STARTED,
                        });
                        if let Some(room) = self.room.as_mut() {
                            room.phase = Phase::Racing as u8;
                            room.start_ms = Some(at_ms);
                        }
                        let start_ms = self
                            .local_ms(at_ms)
                            .unwrap_or(now)
                            .clamp(now - START_NEAR_MS, now + START_NEAR_MS);
                        self.emit(SessionEvent::RaceStart { start_ms });
                    }
                    host_state::LOADING => {
                        if let Some(room) = self.room.as_mut() {
                            room.phase = Phase::Results as u8;
                            room.deadline_ms = Some(at_ms);
                        }
                        let next_ms = self.local_ms(at_ms);
                        self.emit(SessionEvent::Results { next_ms });
                    }
                    host_state::ROOM => {
                        self.own_state = client_state::ROOM;
                        self.away_until = now + RELAUNCH_SILENCE_MS;
                        if let Some(room) = self.room.as_mut() {
                            room.phase = Phase::Room as u8;
                        }
                        self.emit(SessionEvent::BackToRoom);
                    }
                    _ => {}
                }
            }
            Message::CarDescription {
                slot,
                fragment,
                fragments,
                bytes,
            } => {
                let Some(entry) = self.cars_in.get_mut(slot as usize) else {
                    return;
                };
                if fragment == 0 {
                    *entry = (Vec::new(), 0);
                }
                if fragment != entry.1 || entry.0.len() + bytes.len() > DESCRIPTION_MAX {
                    *entry = (Vec::new(), 0);
                    return;
                }
                entry.0.extend_from_slice(&bytes);
                entry.1 += 1;
                if entry.1 == fragments {
                    let car = std::mem::take(&mut entry.0);
                    entry.1 = 0;
                    self.cars[slot as usize] = Some(car);
                    self.emit(SessionEvent::CarDescription { slot });
                }
            }
            Message::Score {
                slot,
                lap,
                distance,
                points,
            } => {
                if let Some(score) = self.scores.get_mut(slot as usize) {
                    *score = Some(Score {
                        lap,
                        distance,
                        points,
                    });
                }
            }
            Message::DriverFinish { slot, result, .. } => {
                self.emit(SessionEvent::DriverFinished { slot, result })
            }
            _ => {}
        }
    }

    /// A car from the hub: one of this game's other racers, newest first,
    /// not later than the local sim + 0.4 s (`0x7A56B8`).
    fn on_car(&mut self, spam: RawSpam, now: f64) {
        let Some(room) = self.room.as_ref() else {
            return;
        };
        let header = spam.header();
        if header.driver == room.you
            || !room.members.iter().any(|m| m.slot == header.driver)
            || room.host_state < host_state::LOADED
        {
            return;
        }
        let Some(host_now) = self.host_ms(now) else {
            return;
        };
        let ahead = f64::from(header.sim_time) * 1000.0 - host_now;
        if !(-SNAPSHOT_BEHIND_MS..=SNAPSHOT_AHEAD_MS).contains(&ahead) {
            return;
        }
        let Some(car) = spam.decode(room.settings.mode == MODE_DRAG) else {
            return;
        };
        self.remotes[header.driver as usize]
            .get_or_insert_with(Remote::default)
            .take(car, now);
    }

    /// This player's car, its CARSPAM made when a channel is due and the
    /// session lets it send (client state over 4, host's over 2).
    fn set_own_car(&mut self, car: &OwnCar, now: f64) {
        let Some(room) = self.room.as_ref() else {
            return;
        };
        if self.own_state <= 4 || room.host_state <= 2 {
            return;
        }
        let Some(host) = self.host_ms(now) else {
            return;
        };
        let mask = self.sender.due(now);
        if mask == 0 {
            return;
        }
        let spam = CarSpam {
            sim_time: (host / 1000.0) as f32,
            driver: room.you,
            real_time: (now / 1000.0) as f32,
            pose: Some(SpamPose {
                position: car.position,
                rotation: car.rotation,
                acceleration: car.acceleration,
                nitrous: car.nitrous,
                flags: car.flags,
                drag_control: Some(car.drag_control),
            }),
            motion: (mask & CH_MOTION != 0).then_some(SpamMotion {
                velocity: car.velocity,
                angular_velocity: car.angular_velocity,
                gear: car.gear,
            }),
            hydraulics: (mask & CH_HYDRAULICS != 0).then_some(car.hydraulics),
            controls: (mask & CH_CONTROLS != 0).then_some(SpamControls {
                steering: car.steering,
                gas: car.gas,
                brake: car.brake,
                handbrake: car.handbrake,
                rpm: car.rpm,
            }),
        };
        if let Some(raw) = RawSpam::encode(&spam, room.settings.mode == MODE_DRAG) {
            self.own_spam = Some(raw);
            self.sent += 1;
        }
    }

    fn snapshot(&self, now: f64, step_ms: f64) -> Option<GameView> {
        let room = self.room.as_ref()?;
        let host_now = self.host_ms(now);
        let phase = Phase::from_u8(room.phase);
        let is_host = room.you == 0;
        let countdown = match (phase, room.countdown_ms, host_now) {
            (Phase::Countdown, Some(at), Some(host)) => {
                countdown_shown(host - f64::from(at), step_ms)
            }
            _ => None,
        };
        Some(GameView {
            id: room.id,
            settings: room.settings.clone(),
            locked: room.locked,
            seed: room.seed,
            you: room.you,
            is_host,
            phase,
            host_state: room.host_state,
            own_state: self.own_state,
            countdown,
            start_ms: room.start_ms.and_then(|h| self.local_ms(h)),
            deadline_ms: room.deadline_ms.and_then(|h| self.local_ms(h)),
            can_start: is_host
                && phase == Phase::Room
                && room.members.len() >= 2
                && room.members.iter().all(|m| m.slot == 0 || m.ready),
            members: room.members.clone(),
            results: ranked(&room.results, room.settings.mode),
        })
    }
}

// ---------------------------------------------------------------------------
// The session: the server's own player beside its lobby, or a joiner.

enum Role {
    Host { server: Server, lobby: Lobby },
    Join { client: Client, clock: SyncClock },
}

/// One player's LAN session, hosting the LAN server or joined to one.
/// Once a frame: the actions asked, [`Session::set_own_car`] in a race,
/// datagrams in ([`Session::on_datagram`], [`Session::on_find`]), then
/// [`Session::poll`] for what to send; then read [`Session::snapshot`],
/// [`Session::take_events`] and [`Session::remote_pose`].
/// What a console keeps across the runtime's start for a race's load
/// (ours: the original keeps one process through the load; the runtime
/// starts itself again for each race, `boot_request`). Written at
/// `LoadRace`, read before the load by `Session::resume`.
#[derive(Clone, Debug, PartialEq)]
pub struct Carry {
    pub hosting: bool,
    /// A joiner's server; a host's port.
    pub server: SocketAddrV4,
    pub server_name: String,
    pub secret: [u8; 16],
    pub restart: bool,
    /// The game's password, the host's (its game made again).
    pub password: String,
    /// This player's car description.
    pub car: Vec<u8>,
    /// The members' car descriptions by slot.
    pub cars: Vec<(u8, Vec<u8>)>,
    /// The connections' keys by slot, a REJOIN's proof: a joiner's own, a
    /// host's of every member.
    pub tokens: Vec<(u8, u32)>,
    /// The room as last seen: the game, this player's slot, the members.
    pub room: RoomState,
}

impl Carry {
    /// A slot's key; 0, no key, without one.
    fn token(&self, slot: u8) -> u32 {
        self.tokens
            .iter()
            .find(|(s, _)| *s == slot)
            .map_or(0, |(_, key)| *key)
    }

    /// One line of hex, the boot request's.
    pub fn to_text(&self) -> String {
        let mut w = crate::net_wire::Writer::new();
        w.u8(u8::from(self.hosting));
        w.bytes.extend_from_slice(&self.server.ip().octets());
        w.u16(self.server.port());
        w.name(&self.server_name, crate::net_wire::SERVER_NAME_LEN + 1);
        w.bytes.extend_from_slice(&self.secret);
        w.u8(u8::from(self.restart));
        w.name(&self.password, crate::net_wire::PASSWORD_LEN);
        let blob = |w: &mut crate::net_wire::Writer, bytes: &[u8]| {
            let bytes = &bytes[..bytes.len().min(DESCRIPTION_MAX)];
            w.u16(bytes.len() as u16);
            w.bytes.extend_from_slice(bytes);
        };
        blob(&mut w, &self.car);
        w.u8(self.cars.len().min(MAX_SLOTS) as u8);
        for (slot, car) in self.cars.iter().take(MAX_SLOTS) {
            w.u8(*slot);
            blob(&mut w, car);
        }
        w.u8(self.tokens.len().min(MAX_SLOTS) as u8);
        for (slot, key) in self.tokens.iter().take(MAX_SLOTS) {
            w.u8(*slot);
            w.u32(*key);
        }
        let room = crate::net_wire::message_bytes(&Message::GameRoom(Box::new(self.room.clone())));
        w.bytes.extend_from_slice(&room);
        w.bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    pub fn from_text(text: &str) -> Option<Carry> {
        let text = text.trim();
        if text.len() % 2 != 0 {
            return None;
        }
        let bytes: Vec<u8> = (0..text.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
            .collect::<Option<_>>()?;
        let mut r = crate::net_wire::Reader::new(&bytes);
        let hosting = r.u8()? != 0;
        let ip: [u8; 4] = r.take(4)?.try_into().ok()?;
        let server = SocketAddrV4::new(ip.into(), r.u16()?);
        let server_name = r.name(crate::net_wire::SERVER_NAME_LEN + 1)?;
        let secret: [u8; 16] = r.take(16)?.try_into().ok()?;
        let restart = r.u8()? != 0;
        let password = r.name(crate::net_wire::PASSWORD_LEN)?;
        let blob = |r: &mut crate::net_wire::Reader| -> Option<Vec<u8>> {
            let len = r.u16()? as usize;
            Some(r.take(len).filter(|_| len <= DESCRIPTION_MAX)?.to_vec())
        };
        let car = blob(&mut r)?;
        let mut cars = Vec::new();
        for _ in 0..r.u8()? {
            let slot = r.u8()?;
            cars.push((slot, blob(&mut r)?));
        }
        let mut tokens = Vec::new();
        for _ in 0..r.u8()? {
            tokens.push((r.u8()?, r.u32()?));
        }
        let rest = r.take(bytes.len() - r.at())?;
        let Message::GameRoom(room) = crate::net_wire::message_of(rest)? else {
            return None;
        };
        // Written whole or not, by this build or by an older one.
        let slots = cars.iter().map(|c| c.0).chain(tokens.iter().map(|t| t.0));
        let fine = server.port() != 0
            && check_settings(&room.settings).is_some()
            && slots.clone().count() <= 2 * MAX_SLOTS
            && slots.clone().all(|slot| usize::from(slot) < MAX_SLOTS);
        if !fine {
            return None;
        }
        Some(Carry {
            hosting,
            server,
            server_name,
            secret,
            restart,
            password,
            car,
            cars,
            tokens,
            room: *room,
        })
    }
}

pub struct Session {
    role: Role,
    view: View,
    timing: Timing,
    epoch: f64,
    name: String,
    /// The hosting console's cookie secret, kept for its carry.
    secret: [u8; 16],
    /// The server: a joiner's address, a host's port on any address.
    server: SocketAddrV4,
}

impl Session {
    /// Hosting a LAN server (Host LAN Server) on `port`, its own player
    /// `me`. `secret`: 16 unpredictable bytes.
    pub fn host(
        me: Identity,
        server_name: &str,
        port: u16,
        secret: [u8; 16],
        timing: Timing,
        now_ms: f64,
    ) -> Session {
        let mut server = Server::new(me.clone(), server_name, port, secret);
        server.max_players = MAX_PEERS;
        server.games = 0;
        let mut key = secret;
        key.iter_mut().for_each(|b| *b ^= 0x5A);
        let mut lobby = Lobby::new(timing, key);
        lobby.peer_joined(0, &me.name);
        let mut view = View::new();
        view.host_offset = Some(0.0);
        let mut session = Session {
            role: Role::Host { server, lobby },
            view,
            timing,
            epoch: now_ms,
            name: server_name.to_string(),
            secret,
            server: SocketAddrV4::new(std::net::Ipv4Addr::UNSPECIFIED, port),
        };
        session.route(0.0);
        session
    }

    /// Joined to the LAN server at `server`. `nonce`: unpredictable, not 0.
    pub fn join(
        me: Identity,
        server: SocketAddrV4,
        nonce: u32,
        timing: Timing,
        now_ms: f64,
    ) -> Session {
        Session {
            role: Role::Join {
                client: Client::new(me, server, nonce, 0.0),
                clock: SyncClock::new(),
            },
            view: View::new(),
            timing,
            epoch: now_ms,
            name: String::new(),
            secret: [0; 16],
            server,
        }
    }

    /// What this console carries across its start for the race's load
    /// (ours): taken at `LoadRace`, none outside a game.
    pub fn carry(&self) -> Option<Carry> {
        let room = self.view.room.clone()?;
        let password = match &self.role {
            Role::Host { lobby, .. } => lobby
                .games
                .iter()
                .find(|g| g.id == room.id)
                .map(|g| g.settings.password.clone())
                .unwrap_or_default(),
            Role::Join { .. } => String::new(),
        };
        let tokens = match &self.role {
            Role::Host { lobby, .. } => lobby.keys(room.id),
            // One that has not said its REJOIN yet still has the old key's.
            Role::Join { client, .. } => match &self.view.rejoin {
                Some(Message::Rejoin { token, .. }) => Some(*token),
                _ => client.key(),
            }
            .map(|key| (room.you, key))
            .into_iter()
            .collect(),
        };
        let cars = room
            .members
            .iter()
            .filter_map(|m| {
                let car = if m.slot == room.you {
                    Some(self.view.car.clone())
                } else {
                    self.view.cars.get(m.slot as usize).cloned().flatten()
                };
                car.filter(|c| !c.is_empty()).map(|c| (m.slot, c))
            })
            .collect();
        Some(Carry {
            hosting: self.hosting(),
            server: self.server,
            server_name: self.name.clone(),
            secret: self.secret,
            restart: self.view.restart,
            password,
            car: self.view.car.clone(),
            cars,
            tokens,
            room,
        })
    }

    /// The session again after the start, from its carry: a host's server
    /// and game made again, a joiner's REJOIN sent once connected; either
    /// loading the race (`race_loaded` once it is on the grid).
    pub fn resume(me: Identity, carry: &Carry, nonce: u32, timing: Timing, now_ms: f64) -> Session {
        let mut session = if carry.hosting {
            let mut session = Session::host(
                me,
                &carry.server_name,
                carry.server.port(),
                carry.secret,
                timing,
                now_ms,
            );
            if let Role::Host { lobby, .. } = &mut session.role {
                lobby.resume(carry, 0.0);
            }
            session
        } else {
            let mut session = Session::join(me, carry.server, nonce, timing, now_ms);
            session.view.rejoin = Some(Message::Rejoin {
                id: carry.room.id,
                slot: carry.room.you,
                token: carry.token(carry.room.you),
            });
            // Back before the hosting console: asking until it is.
            if let Role::Join { client, .. } = &mut session.role {
                client.give_up_ms = RELAUNCH_SILENCE_MS;
            }
            session
        };
        let view = &mut session.view;
        view.room = Some(carry.room.clone());
        view.own_state = if carry.room.phase == Phase::Room as u8 {
            client_state::ROOM
        } else {
            client_state::LOADING
        };
        view.away_until = RELAUNCH_SILENCE_MS;
        view.restart = carry.restart;
        view.car = carry.car.clone();
        for (slot, car) in &carry.cars {
            if let Some(held) = view.cars.get_mut(*slot as usize) {
                *held = Some(car.clone());
            }
        }
        session.route(0.0);
        session
    }

    pub fn hosting(&self) -> bool {
        matches!(self.role, Role::Host { .. })
    }

    /// A host's server taking any build and data, adopting each joiner's
    /// (the PC peer's test mode, `net_node::Server::accept_any`).
    pub fn accept_any(&mut self) {
        if let Role::Host { server, .. } = &mut self.role {
            server.accept_any = true;
        }
    }

    /// A refused joiner: the build and data the server said it runs.
    pub fn server_runs(&self) -> Option<(u32, u32)> {
        match &self.role {
            Role::Join { client, .. } => client.server_runs,
            Role::Host { .. } => None,
        }
    }

    /// The local time inside, ms since the session began.
    fn t(&self, now_ms: f64) -> f64 {
        now_ms - self.epoch
    }

    // -- the player's actions, sent at the next poll -----------------------

    /// Create Game: this player becomes its host, slot 0.
    pub fn create_game(&mut self, settings: GameSettings) {
        self.view.left = None;
        self.view.forget_cars();
        self.view.request(Message::CreateGame(settings));
    }

    /// Join Game, with its password (empty for none).
    pub fn join_game(&mut self, id: u16, password: &str) {
        self.view.left = None;
        self.view.forget_cars();
        self.view.joining = Some((id, None));
        self.view.request(Message::JoinGame {
            id,
            password: password.to_string(),
        });
    }

    /// Leave the game for the lobby (the room's leave, Quit Race).
    pub fn leave_game(&mut self) {
        if self.view.room.is_some() {
            self.view.request(Message::LeaveGame);
            self.view.out_of_game();
            self.view.emit(SessionEvent::LeftGame);
        }
    }

    /// A client's Ready or Cancel Ready.
    pub fn set_ready(&mut self, ready: bool) {
        self.view.request(Message::Ready { ready });
    }

    /// The host's Start Race (the countdown).
    pub fn start_race(&mut self) {
        self.view.request(Message::StartRace);
    }

    /// The host's kick.
    pub fn kick(&mut self, slot: u8) {
        self.view.request(Message::Kick { slot });
    }

    /// A chat line to the room, or to one slot's player.
    pub fn chat(&mut self, to: Option<u8>, text: &str) {
        let text = crate::net_wire::wire_name(text.trim(), CHAT_LEN);
        if self.view.room.is_some() && !text.is_empty() {
            self.view.request(Message::Chat {
                to: to.unwrap_or(CHAT_ROOM),
                text,
            });
        }
    }

    /// The host's Restart on the results page: the others are asked first
    /// (`Notice::RestartRequested`), [`Session::set_ready`] their OK and
    /// leaving the game their No, and the race loads again once each has
    /// answered.
    pub fn restart_race(&mut self) {
        self.view.request(Message::RestartLoad { at_ms: 0 });
    }

    /// This player's car as text (the save's car lines), at most
    /// [`DESCRIPTION_MAX`] bytes; sent to the server, which gives it to
    /// every game this player is in.
    pub fn set_car(&mut self, description: &[u8]) {
        let car = &description[..description.len().min(DESCRIPTION_MAX)];
        self.view.car = car.to_vec();
        let fragments = car.len().div_ceil(DESCRIPTION_FRAGMENT).max(1) as u8;
        if car.is_empty() {
            return;
        }
        for (i, chunk) in car.chunks(DESCRIPTION_FRAGMENT).enumerate() {
            self.view.request(Message::CarDescription {
                slot: 0xFF,
                fragment: i as u8,
                fragments,
                bytes: chunk.to_vec(),
            });
        }
    }

    /// The race loaded and the car on the grid: Ready on the pre-race
    /// screen (CSTATECHANGE(6)).
    pub fn race_loaded(&mut self) {
        if self.view.own_state == client_state::LOADING {
            self.view.own_state = client_state::READY;
            self.view.request(Message::CStateChange {
                state: client_state::READY,
            });
        }
    }

    /// This player's car now, in a race; its CARSPAM goes when due.
    pub fn set_own_car(&mut self, car: &OwnCar, now_ms: f64) {
        let t = self.t(now_ms);
        self.view.set_own_car(car, t);
    }

    /// This racer's progress and points, sent at most every
    /// [`SCORE_EVERY_MS`].
    pub fn score(&mut self, lap: u8, distance: f32, points: i32, now_ms: f64) {
        let t = self.t(now_ms);
        let racing = self
            .view
            .room
            .as_ref()
            .is_some_and(|r| r.host_state == host_state::RACING);
        if racing && t - self.view.score_at >= SCORE_EVERY_MS {
            self.view.score_at = t;
            let slot = self.view.you().unwrap_or(0);
            self.view.requests.push((
                Message::Score {
                    slot,
                    lap,
                    distance,
                    points,
                },
                false,
            ));
        }
    }

    /// This racer's result (DRIVERFINISH): finished (1) or not (0xB), its
    /// time and best lap (ms) and points; once a race.
    pub fn finish(&mut self, finished: bool, race_ms: u32, best_lap_ms: u32, points: i32) {
        let result = if finished {
            RESULT_FINISHED
        } else {
            RESULT_UNFINISHED
        };
        self.finish_as(result, race_ms, best_lap_ms, points);
    }

    /// [`Session::finish`] with the race's own result code: a drag's blown
    /// engine and totaled car as they are, anything else not finished.
    pub fn finish_as(&mut self, result: u8, race_ms: u32, best_lap_ms: u32, points: i32) {
        let racing = self
            .view
            .room
            .as_ref()
            .is_some_and(|r| r.host_state == host_state::RACING);
        if racing && !self.view.finished {
            self.view.finished = true;
            let slot = self.view.you().unwrap_or(0);
            self.view.request(Message::DriverFinish {
                slot,
                result: own_result(result),
                race_ms,
                best_lap_ms,
                points,
            });
        }
    }

    /// The host's judge says so of the outrun (`lan_outrun::Judge`), `at_ms`
    /// into the race.
    pub fn outrun_says(&mut self, verdict: lan_outrun::Verdict, at_ms: u32) {
        self.view.request(match verdict {
            lan_outrun::Verdict::Leads(slot) => Message::OutrunLeads { slot, at_ms },
            lan_outrun::Verdict::Lost(slot) => Message::OutrunLost { slot, at_ms },
        });
    }

    // -- the network --------------------------------------------------------

    /// A query on the finder's port (a host's): the advert to send.
    pub fn on_find(&mut self, from: SocketAddrV4, bytes: &[u8]) -> Option<Outgoing> {
        match &mut self.role {
            Role::Host { server, .. } => server.on_find(from, bytes),
            Role::Join { .. } => None,
        }
    }

    /// A datagram on the game's port.
    pub fn on_datagram(&mut self, from: SocketAddrV4, bytes: &[u8], now_ms: f64) -> Vec<Outgoing> {
        let t = self.t(now_ms);
        let out = match &mut self.role {
            Role::Host { server, .. } => server.on_datagram(from, bytes, t),
            Role::Join { client, .. } => client.on_datagram(from, bytes, t),
        };
        self.take_node_events(t);
        out
    }

    fn take_node_events(&mut self, t: f64) {
        match &mut self.role {
            Role::Host { server, lobby } => {
                let routes = lobby.routes();
                for event in server.take_events() {
                    match event {
                        Event::Joined { slot, name } => {
                            lobby.peer_joined(slot, &name);
                            lobby.set_key(slot, server.key(slot).unwrap_or(0));
                        }
                        Event::Left { slot, .. } => lobby.peer_left(slot, t),
                        Event::Message { slot, message } => lobby.on_message(slot, message, t),
                        Event::Car { from, spam } => {
                            let to_us = routes
                                .iter()
                                .any(|&(peer, _, relay)| peer == from && relay & 1 != 0);
                            if to_us {
                                self.view.on_car(spam, t);
                            }
                        }
                        _ => {}
                    }
                }
            }
            Role::Join { client, clock } => {
                for event in client.take_events() {
                    match event {
                        Event::Connected { .. } => {
                            if let Some(rejoin) = self.view.rejoin.take() {
                                self.view.requests.insert(0, (rejoin, true));
                            }
                            self.view.emit(SessionEvent::Connected);
                        }
                        Event::Refused(refusal) => self.view.emit(SessionEvent::Refused(refusal)),
                        Event::Lost | Event::Closed => {
                            self.view.out_of_game();
                            self.view.games.clear();
                            self.view.emit(SessionEvent::ConnectionLost);
                        }
                        Event::ClockSample {
                            sent_ms,
                            host_ms,
                            received_ms,
                        } => {
                            clock.sample(sent_ms, host_ms, received_ms);
                            self.view.host_offset = clock.offset_ms();
                        }
                        Event::Car { spam, .. } => self.view.on_car(spam, t),
                        Event::Message { message, .. } => self.view.on_message(message, t),
                        _ => {}
                    }
                }
                self.view.host_offset = clock.offset_ms();
            }
        }
    }

    /// The host's lobby and its own player's view answering each other until
    /// both are quiet; the hub's routes set.
    fn route(&mut self, t: f64) {
        let Role::Host { server, lobby } = &mut self.role else {
            return;
        };
        let pings: Vec<Option<f64>> = (0..MAX_PEERS)
            .map(|p| {
                if p == 0 {
                    Some(0.0)
                } else {
                    server.rtt_ms(p as u8)
                }
            })
            .collect();
        for _ in 0..8 {
            let requests = std::mem::take(&mut self.view.requests);
            for (message, _) in &requests {
                lobby.on_message(0, message.clone(), t);
            }
            lobby.poll(t, &pings);
            let out = lobby.take_out();
            if out.is_empty() && requests.is_empty() {
                break;
            }
            for (peer, message, reliable) in out {
                if peer == 0 {
                    self.view.on_message(message, t);
                } else if !server.send_to(peer, message, reliable) && reliable {
                    // Its queue full: the next poll drops it as stuck.
                }
            }
        }
        for (peer, driver, relay) in lobby.routes() {
            server.set_route(peer, driver, relay);
            server.set_silence(peer, lobby.silence_ms(peer, t));
        }
        server.games = lobby.games() as u8;
        if let Some(spam) = self.view.own_spam.take() {
            server.set_own_spam(spam);
        }
    }

    /// What to send now; call once a frame after the datagrams.
    pub fn poll(&mut self, now_ms: f64) -> Vec<Outgoing> {
        let t = self.t(now_ms);
        self.take_node_events(t);
        match &mut self.role {
            Role::Host { .. } => {
                self.route(t);
                let Role::Host { server, .. } = &mut self.role else {
                    unreachable!()
                };
                let out = server.poll(t);
                self.take_node_events(t);
                self.route(t);
                out
            }
            Role::Join { client, .. } => {
                if self.view.rejoin.is_none() {
                    for (message, reliable) in std::mem::take(&mut self.view.requests) {
                        if matches!(message, Message::JoinGame { .. }) {
                            if let Some((_, at @ None)) = &mut self.view.joining {
                                *at = Some(t);
                            }
                        }
                        client.send(message, reliable);
                    }
                }
                self.view.join_timeout(t);
                if let Some(spam) = self.view.own_spam.take() {
                    client.set_own_spam(spam);
                }
                client.silence_ms = self.view.silence_ms(t);
                let out = client.poll(t);
                self.take_node_events(t);
                out
            }
        }
    }

    /// Whether every console on the other end has all that was sent to it: a
    /// console about to start itself again waits for it
    /// (`lan_race::departs`).
    pub fn settled(&self) -> bool {
        match &self.role {
            Role::Host { server, .. } => server.settled(),
            Role::Join { client, .. } => client.settled(),
        }
    }

    /// Leaving the server: SERVERQUIT from a host, CLIENTQUIT from a
    /// joiner, at once.
    pub fn close(&mut self, now_ms: f64) -> Vec<Outgoing> {
        let t = self.t(now_ms);
        match &mut self.role {
            Role::Host { server, .. } => server.close(t),
            Role::Join { client, .. } => client.quit(t),
        }
    }

    // -- what it reads ------------------------------------------------------

    /// The events since the last call, their times the caller's.
    pub fn take_events(&mut self) -> Vec<SessionEvent> {
        let epoch = self.epoch;
        std::mem::take(&mut self.view.events)
            .into_iter()
            .map(|event| match event {
                SessionEvent::RaceStart { start_ms } => SessionEvent::RaceStart {
                    start_ms: start_ms + epoch,
                },
                SessionEvent::Results { next_ms } => SessionEvent::Results {
                    next_ms: next_ms.map(|t| t + epoch),
                },
                other => other,
            })
            .collect()
    }

    /// The run log's lines since the last call: each event as it came.
    pub fn take_log(&mut self) -> Vec<String> {
        std::mem::take(&mut self.view.log)
    }

    pub fn snapshot(&self, now_ms: f64) -> Snapshot {
        let t = self.t(now_ms);
        let mut game = self.view.snapshot(t, self.timing.countdown_step_ms);
        if let Some(g) = game.as_mut() {
            g.start_ms = g.start_ms.map(|v| v + self.epoch);
            g.deadline_ms = g.deadline_ms.map(|v| v + self.epoch);
        }
        let (connected, server_name, rtt_ms) = match &self.role {
            Role::Host { .. } => (true, self.name.clone(), None),
            Role::Join { client, .. } => (
                matches!(client.state, ClientState::Connected { .. }),
                client.server_name.clone(),
                client.rtt_ms(),
            ),
        };
        Snapshot {
            hosting: self.hosting(),
            connected,
            server_name,
            rtt_ms,
            host_ms: self.view.host_ms(t),
            games: self.view.games.clone(),
            game,
        }
    }

    /// The host's clock at the caller's `now_ms`, once known.
    pub fn host_ms(&self, now_ms: f64) -> Option<f64> {
        self.view.host_ms(self.t(now_ms))
    }

    /// A joiner's round trip to the server, ms, once measured.
    pub fn rtt_ms(&self) -> Option<f64> {
        match &self.role {
            Role::Host { .. } => None,
            Role::Join { client, .. } => client.rtt_ms(),
        }
    }

    /// A member's car description, once in.
    pub fn car_description(&self, slot: u8) -> Option<&[u8]> {
        self.view.cars.get(slot as usize).and_then(|c| c.as_deref())
    }

    /// A remote racer's channels as they last came.
    pub fn remote(&self, slot: u8) -> Option<&Remote> {
        self.view
            .remotes
            .get(slot as usize)
            .and_then(|r| r.as_ref())
    }

    /// A remote racer's latest SCORE.
    pub fn remote_score(&self, slot: u8) -> Option<Score> {
        self.view.scores.get(slot as usize).copied().flatten()
    }

    /// The game this player is in as the server last said it, its times on
    /// the host's clock; [`Session::snapshot`] for the caller's.
    pub fn room(&self) -> Option<&RoomState> {
        self.view.room.as_ref()
    }

    /// Whether a remote racer's snapshots still carry its car
    /// (`net_remote_car::RemoteCar::live`).
    pub fn remote_live(&self, slot: u8, now_ms: f64) -> bool {
        self.view
            .host_ms(self.t(now_ms))
            .zip(self.remote(slot))
            .is_some_and(|(host, remote)| remote.car.live(host))
    }

    /// A remote racer's car ended the frame at `pose`, its own mover or a
    /// hit having carried it there (`net_remote_car::RemoteCar::moved`).
    pub fn remote_moved(&mut self, slot: u8, now_ms: f64, pose: &net_remote_car::Pose) {
        let Some(host) = self.view.host_ms(self.t(now_ms)) else {
            return;
        };
        if let Some(Some(remote)) = self.view.remotes.get_mut(slot as usize) {
            remote.car.moved(host, pose);
        }
    }

    /// Where to draw a remote racer now (`net_remote_car`'s blend).
    pub fn remote_pose(&mut self, slot: u8, now_ms: f64) -> Option<net_remote_car::Pose> {
        let host = self.view.host_ms(self.t(now_ms))?;
        self.view
            .remotes
            .get_mut(slot as usize)?
            .as_mut()?
            .car
            .pose(host)
    }

    /// How fresh a remote racer's snapshots are.
    pub fn remote_link(&self, slot: u8, now_ms: f64) -> Option<net_remote_car::Link> {
        let host = self.view.host_ms(self.t(now_ms))?;
        Some(self.remote(slot)?.car.link(host))
    }

    /// CARSPAMs this player has made.
    pub fn cars_sent(&self) -> u64 {
        self.view.sent
    }
}

// ---------------------------------------------------------------------------
// The sockets, for a console or a test.

/// Where a session listens.
#[derive(Clone, Copy, Debug)]
pub struct Bind {
    pub ip: Ipv4Addr,
    /// The game's port (a host's 9900; 0 for a joiner's any).
    pub game: u16,
    /// The finder's port a host answers on (9999).
    pub find: u16,
}

impl Bind {
    pub const CONSOLE: Bind = Bind {
        ip: Ipv4Addr::UNSPECIFIED,
        game: crate::net_wire::SERVER_PORT,
        find: crate::net_wire::DISCOVERY_PORT,
    };
}

/// The LAN file on the card (ours, item 203): `lan.txt` at the data root,
/// read as Host LAN Server opens and written with this text when absent.
/// `port=N` is the UDP port the server listens on, 9900 by default: two or
/// more consoles behind one router, each hosting for players outside it,
/// take a port each, each forwarded there. The finder stays on 9999 and a
/// server's advert carries its port, so the server list joins it as it is.
pub const LAN_FILE: &str = "\
# Host LAN Server's UDP port, 9900 by default.
# Players outside your network join address:port, with this port
# forwarded on your router to this console. Two consoles hosting behind
# one router need a port each, each forwarded. 1024 to 65535; not 9999,
# the server list's.
port=9900
";

/// The port a `lan.txt` names (its last `port=` line), or `None` for none
/// or one out of range: 1024 to 65535, the finder's 9999 refused.
pub fn host_port(text: &str) -> Option<u16> {
    text.lines()
        .map(|line| line.split('#').next().unwrap_or("").trim())
        .filter_map(|line| line.split_once('='))
        .filter(|(key, _)| key.trim().eq_ignore_ascii_case("port"))
        .map(|(_, value)| value.trim().parse::<u16>().ok())
        .last()
        .flatten()
        .filter(|port| *port >= 1024 && *port != crate::net_wire::DISCOVERY_PORT)
}

fn bound(ip: Ipv4Addr, port: u16) -> std::io::Result<UdpSocket> {
    let socket = UdpSocket::bind((ip, port))?;
    socket.set_nonblocking(true)?;
    socket.set_broadcast(true)?;
    Ok(socket)
}

/// The datagrams waiting on a non-blocking socket, [`DRAIN_MAX`] at most:
/// a flood never ends a loop that waits for the socket to run dry.
pub fn drain(socket: &UdpSocket, errors: &mut u64) -> Vec<(SocketAddrV4, Vec<u8>)> {
    let mut out = Vec::new();
    let mut buf = [0u8; 2048];
    for _ in 0..DRAIN_MAX {
        match socket.recv_from(&mut buf) {
            Ok((n, SocketAddr::V4(from))) => out.push((from, buf[..n].to_vec())),
            Ok(_) => {}
            Err(e) if e.kind() == ErrorKind::WouldBlock => break,
            // Windows reports an earlier send's ICMP refusal here.
            Err(e) if e.kind() == ErrorKind::ConnectionReset => {}
            Err(_) => {
                *errors += 1;
                break;
            }
        }
    }
    out
}

fn send_all(socket: &UdpSocket, out: Vec<Outgoing>, errors: &mut u64) {
    for o in out {
        if socket.send_to(&o.bytes, o.to).is_err() {
            *errors += 1;
        }
    }
}

/// A session over real sockets: a host's game and finder ports, or a
/// joiner's one.
pub struct LanPlay {
    pub session: Session,
    game: UdpSocket,
    finds: Option<UdpSocket>,
    pub errors: u64,
}

impl LanPlay {
    pub fn host(
        me: Identity,
        server_name: &str,
        bind: Bind,
        secret: [u8; 16],
        timing: Timing,
        now_ms: f64,
    ) -> std::io::Result<LanPlay> {
        let game = bound(bind.ip, bind.game)?;
        let finds = Some(bound(bind.ip, bind.find)?);
        Ok(LanPlay {
            session: Session::host(me, server_name, bind.game, secret, timing, now_ms),
            game,
            finds,
            errors: 0,
        })
    }

    pub fn join(
        me: Identity,
        server: SocketAddrV4,
        bind: Bind,
        nonce: u32,
        timing: Timing,
        now_ms: f64,
    ) -> std::io::Result<LanPlay> {
        Ok(LanPlay {
            session: Session::join(me, server, nonce, timing, now_ms),
            game: bound(bind.ip, bind.game)?,
            finds: None,
            errors: 0,
        })
    }

    /// The session again after the runtime's start for a race (`Carry`):
    /// a host's game and finder ports bound again, a joiner's any port.
    pub fn resume(
        me: Identity,
        carry: &Carry,
        nonce: u32,
        timing: Timing,
        now_ms: f64,
    ) -> std::io::Result<LanPlay> {
        let ip = Ipv4Addr::UNSPECIFIED;
        let (game, finds) = if carry.hosting {
            (
                bound(ip, carry.server.port())?,
                Some(bound(ip, crate::net_wire::DISCOVERY_PORT)?),
            )
        } else {
            (bound(ip, 0)?, None)
        };
        Ok(LanPlay {
            session: Session::resume(me, carry, nonce, timing, now_ms),
            game,
            finds,
            errors: 0,
        })
    }

    /// Once a frame, after the actions and `set_own_car`: every datagram in,
    /// every answer out. Returns the run log's lines.
    pub fn pump(&mut self, now_ms: f64) -> Vec<String> {
        if let Some(finds) = &self.finds {
            for (from, bytes) in drain(finds, &mut self.errors) {
                if let Some(advert) = self.session.on_find(from, &bytes) {
                    send_all(finds, vec![advert], &mut self.errors);
                }
            }
        }
        for (from, bytes) in drain(&self.game, &mut self.errors) {
            if crate::net_node::is_find(&bytes) {
                continue;
            }
            let out = self.session.on_datagram(from, &bytes, now_ms);
            send_all(&self.game, out, &mut self.errors);
        }
        let out = self.session.poll(now_ms);
        send_all(&self.game, out, &mut self.errors);
        self.session.take_log()
    }

    /// Out of the server. The quit is one datagram nobody acks, so it goes
    /// three times (ours): lost, the others wait 20 s for this console.
    pub fn close(&mut self, now_ms: f64) {
        let out = self.session.close(now_ms);
        for _ in 0..3 {
            send_all(&self.game, out.clone(), &mut self.errors);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::net_wire::SERVER_PORT;
    use std::time::{Duration, Instant};

    const FAST: Timing = Timing {
        countdown_step_ms: 100.0,
        start_deadline_ms: 3000.0,
        ready_wait_ms: 200.0,
        next_race_ms: 1000.0,
    };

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

    fn circuit(name: &str, max: u8) -> GameSettings {
        GameSettings {
            name: name.into(),
            mode: MODE_CIRCUIT,
            max_players: max,
            collisions: true,
            laps: 2,
            track: 4001,
            ..GameSettings::default()
        }
    }

    /// A car on a circle about the origin, its turn the way it drives.
    fn circling(t_ms: f64, radius: f32) -> OwnCar {
        let a = (t_ms / 1000.0 * 0.5) as f32;
        let (s, c) = a.sin_cos();
        OwnCar {
            position: [radius * c, radius * s, 1.0],
            rotation: [0.0, 0.0, (a * 0.5).sin(), (a * 0.5).cos()],
            velocity: [-radius * 0.5 * s, radius * 0.5 * c, 0.0],
            angular_velocity: [0.0, 0.0, 0.5],
            gear: 3,
            gas: 0.6,
            rpm: 4000.0,
            ..OwnCar::default()
        }
    }

    /// A LAN: the server's console on .10 (player 0) and joiners, every
    /// datagram `delay` ms in flight; a player marked dead neither hears
    /// nor speaks.
    struct Net {
        players: Vec<(SocketAddrV4, Session)>,
        dead: Vec<bool>,
        flight: Vec<(f64, SocketAddrV4, SocketAddrV4, Vec<u8>)>,
        events: Vec<Vec<SessionEvent>>,
        delay: f64,
        now: f64,
        driving: Vec<bool>,
    }

    impl Net {
        fn new(timing: Timing, joiners: usize, delay: f64) -> Net {
            let mut players = vec![(
                addr(10, SERVER_PORT),
                Session::host(me("Host"), "Garage", SERVER_PORT, [7; 16], timing, 0.0),
            )];
            for i in 0..joiners {
                let last = 20 + i as u8;
                players.push((
                    addr(last, 50_000 + u16::from(last)),
                    Session::join(
                        me(&format!("P{}", i + 1)),
                        addr(10, SERVER_PORT),
                        1000 + u32::from(last),
                        timing,
                        0.0,
                    ),
                ));
            }
            let n = players.len();
            Net {
                players,
                dead: vec![false; n],
                flight: Vec::new(),
                events: vec![Vec::new(); n],
                delay,
                now: 0.0,
                driving: vec![false; n],
            }
        }

        fn s(&mut self, i: usize) -> &mut Session {
            &mut self.players[i].1
        }

        fn snap(&self, i: usize) -> Snapshot {
            self.players[i].1.snapshot(self.now)
        }

        fn view(&self, i: usize) -> GameView {
            self.players[i]
                .1
                .snapshot(self.now)
                .game
                .expect("in a game")
        }

        fn step(&mut self, dt: f64) {
            self.now += dt;
            let now = self.now;
            let (due, rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.flight)
                .into_iter()
                .partition(|f| f.0 <= now);
            self.flight = rest;
            for (_, from, to, bytes) in due {
                let Some(i) = self.players.iter().position(|p| p.0 == to) else {
                    continue;
                };
                if self.dead[i] {
                    continue;
                }
                let out = self.players[i].1.on_datagram(from, &bytes, now);
                for o in out {
                    self.flight.push((now + self.delay, to, o.to, o.bytes));
                }
            }
            for i in 0..self.players.len() {
                if self.dead[i] {
                    continue;
                }
                if self.driving[i] {
                    let car = circling(now, 50.0 + 10.0 * i as f32);
                    self.players[i].1.set_own_car(&car, now);
                }
                let at = self.players[i].0;
                for o in self.players[i].1.poll(now) {
                    self.flight.push((now + self.delay, at, o.to, o.bytes));
                }
                let events = self.players[i].1.take_events();
                self.events[i].extend(events);
            }
        }

        fn run(&mut self, ms: f64) {
            let end = self.now + ms;
            while self.now < end {
                self.step(10.0);
            }
        }

        /// Steps until `done` holds, at most `limit` ms; false if never.
        fn until(&mut self, limit: f64, done: impl Fn(&Net) -> bool) -> bool {
            let end = self.now + limit;
            while self.now < end {
                if done(self) {
                    return true;
                }
                self.step(10.0);
            }
            done(self)
        }

        fn heard(&self, i: usize, what: impl Fn(&SessionEvent) -> bool) -> bool {
            self.events[i].iter().any(what)
        }

        fn in_game(&self, i: usize) -> bool {
            self.players[i].1.snapshot(self.now).game.is_some()
        }

        /// Everyone connected, a game made by `host_of` and joined by the
        /// rest, each with its car described.
        fn gather(&mut self, host_of: usize, settings: GameSettings) -> u16 {
            assert!(self.until(3000.0, |n| {
                n.players.iter().all(|p| p.1.snapshot(n.now).connected)
            }));
            for i in 0..self.players.len() {
                let car = format!("net0.model=CAR{i}\n");
                self.s(i).set_car(car.as_bytes());
            }
            self.s(host_of).create_game(settings);
            assert!(self.until(1000.0, |n| n.in_game(host_of)));
            let id = self.view(host_of).id;
            for i in 0..self.players.len() {
                if i != host_of {
                    assert!(self.until(1000.0, |n| n.players[i]
                        .1
                        .snapshot(n.now)
                        .games
                        .iter()
                        .any(|g| g.id == id)));
                    self.s(i).join_game(id, "");
                    assert!(self.until(1000.0, |n| n.in_game(i)), "{i} joined");
                }
            }
            let count = self.players.len();
            assert!(self.until(1000.0, |n| (0..count)
                .all(|i| n.view(i).members.len() == count)));
            id
        }

        /// Ready, Start and the countdown, every racer's race loaded as its
        /// LoadRace comes: the race begun everywhere.
        fn start(&mut self, host_of: usize) {
            for i in 0..self.players.len() {
                if i != host_of {
                    self.s(i).set_ready(true);
                }
            }
            assert!(self.until(1000.0, |n| n.view(host_of).can_start));
            self.s(host_of).start_race();
            let count = self.players.len();
            let loaded =
                |n: &Net, i: usize| n.heard(i, |e| matches!(e, SessionEvent::LoadRace { .. }));
            let end = self.now + 20_000.0;
            while self.now < end && !(0..count).all(|i| loaded(self, i)) {
                self.step(10.0);
            }
            for i in 0..count {
                assert!(loaded(self, i), "{i} told to load");
                self.s(i).race_loaded();
                self.driving[i] = true;
            }
            assert!(self.until(5000.0, |n| (0..count)
                .all(|i| n.heard(i, |e| matches!(e, SessionEvent::RaceStart { .. })))));
        }
    }

    /// Every console starts itself again between the room and the race
    /// (`boot_request`): each carries its session, comes back two seconds
    /// later, and the race starts for all with the cars flowing.
    /// `lan.txt`: its own text the default, a port typed, comments and the
    /// ports refused.
    #[test]
    fn the_lan_file_names_the_host_s_port() {
        assert_eq!(host_port(LAN_FILE), Some(crate::net_wire::SERVER_PORT));
        assert_eq!(host_port("port = 9901  # the second Vita\n"), Some(9901));
        assert_eq!(host_port("PORT=9902"), Some(9902));
        assert_eq!(host_port("port=9901\nport=9905\n"), Some(9905));
        assert_eq!(host_port("# port=9903\n"), None);
        assert_eq!(host_port("port=9999"), None);
        assert_eq!(host_port("port=80"), None);
        assert_eq!(host_port("port=70000"), None);
        assert_eq!(host_port("port=abc"), None);
        assert_eq!(host_port(""), None);
    }

    #[test]
    fn a_race_survives_every_console_starting_again() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Race", 4));
        for i in 1..3 {
            net.s(i).set_ready(true);
        }
        assert!(net.until(1000.0, |n| n.view(0).can_start));
        net.s(0).start_race();
        let loaded = |n: &Net, i: usize| n.heard(i, |e| matches!(e, SessionEvent::LoadRace { .. }));
        assert!(net.until(20_000.0, |n| (0..3).all(|i| loaded(n, i))));
        let carries: Vec<Carry> = (0..3)
            .map(|i| net.s(i).carry().expect("in a game"))
            .collect();
        for carry in &carries {
            assert_eq!(Carry::from_text(&carry.to_text()).as_ref(), Some(carry));
        }
        assert!(carries[0].hosting && !carries[1].hosting);
        assert_eq!(carries[1].cars.len(), 3, "every member's car carried");
        // Gone for two seconds, then started again from the carries.
        for i in 0..3 {
            net.dead[i] = true;
        }
        net.run(2000.0);
        net.flight.clear();
        for i in 0..3 {
            let name = if i == 0 {
                "Host".to_string()
            } else {
                format!("P{i}")
            };
            let now = net.now;
            net.players[i].1 = Session::resume(me(&name), &carries[i], 7000 + i as u32, FAST, now);
            net.dead[i] = false;
            net.events[i].clear();
            net.s(i).race_loaded();
            net.driving[i] = true;
        }
        assert!(
            net.until(5000.0, |n| (0..3).all(
                |i| n.heard(i, |e| matches!(e, SessionEvent::RaceStart { .. }))
            )),
            "{:?}",
            net.events
        );
        net.run(1000.0);
        for i in 0..3 {
            // Told to load once: a second would start the console again.
            assert!(!loaded(&net, i), "{i}");
            let you = net.view(i).you;
            for slot in (0..3u8).filter(|s| *s != you) {
                assert!(net.s(i).remote(slot).is_some(), "{i} hears {slot}");
                assert!(
                    net.s(i).car_description(slot).is_some(),
                    "{i} has {slot}'s car"
                );
            }
        }
    }

    /// Back to the room after a race, every console starting again (the
    /// race's relaunch into the front end): the room as it was, a second
    /// race started from it.
    #[test]
    fn every_console_comes_back_to_the_room_after_a_race() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Race", 4));
        net.start(0);
        net.run(500.0);
        net.s(0).finish(true, 60_000, 29_000, 0);
        net.s(1).finish(true, 61_000, 30_000, 0);
        net.s(2).finish(true, 62_000, 31_000, 0);
        assert!(net.until(3000.0, |n| (0..3).all(|i| n.view(i).phase == Phase::Room)));
        let carries: Vec<Carry> = (0..3).map(|i| net.s(i).carry().unwrap()).collect();
        for carry in &carries {
            assert_eq!(carry.room.phase, Phase::Room as u8);
        }
        for i in 0..3 {
            net.dead[i] = true;
        }
        net.run(2000.0);
        net.flight.clear();
        for i in 0..3 {
            let name = if i == 0 {
                "Host".to_string()
            } else {
                format!("P{i}")
            };
            let now = net.now;
            net.players[i].1 = Session::resume(me(&name), &carries[i], 7100 + i as u32, FAST, now);
            net.dead[i] = false;
            net.events[i].clear();
            net.driving[i] = false;
        }
        net.run(1000.0);
        for i in 0..3 {
            assert_eq!(net.view(i).phase, Phase::Room, "{i}");
            assert_eq!(net.view(i).members.len(), 3, "{i}");
        }
        // Nobody dropped by the ghosts' time; a second race starts.
        net.run(RELAUNCH_SILENCE_MS + 1000.0);
        assert_eq!(net.view(0).members.len(), 3);
        for i in 1..3 {
            net.s(i).set_ready(true);
        }
        assert!(net.until(1000.0, |n| n.view(0).can_start));
        net.s(0).start_race();
        assert!(net.until(20_000.0, |n| (0..3)
            .all(|i| n.heard(i, |e| matches!(e, SessionEvent::LoadRace { .. })))));
    }

    /// A joiner that never comes back is a silent racer: 0xC once its
    /// relaunch's 30 s are out.
    #[test]
    fn a_member_who_never_rejoins_leaves_the_race() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Race", 4));
        for i in 1..3 {
            net.s(i).set_ready(true);
        }
        assert!(net.until(1000.0, |n| n.view(0).can_start));
        net.s(0).start_race();
        let loaded = |n: &Net, i: usize| n.heard(i, |e| matches!(e, SessionEvent::LoadRace { .. }));
        assert!(net.until(20_000.0, |n| (0..3).all(|i| loaded(n, i))));
        let carries: Vec<Carry> = (0..2).map(|i| net.s(i).carry().unwrap()).collect();
        for i in 0..3 {
            net.dead[i] = true;
        }
        net.run(1000.0);
        net.flight.clear();
        for i in 0..2 {
            let name = if i == 0 {
                "Host".to_string()
            } else {
                format!("P{i}")
            };
            let now = net.now;
            net.players[i].1 = Session::resume(me(&name), &carries[i], 7000 + i as u32, FAST, now);
            net.dead[i] = false;
            net.events[i].clear();
            net.s(i).race_loaded();
        }
        net.run(RELAUNCH_SILENCE_MS - 2000.0);
        let gone = |n: &Net| {
            n.heard(1, |e| {
                matches!(
                    e,
                    SessionEvent::Notice {
                        notice: Notice::Disconnected,
                        ..
                    }
                )
            })
        };
        assert!(!gone(&net), "its relaunch still allowed");
        assert!(net.until(4000.0, gone));
        assert!(net.until(5000.0, |n| (0..2)
            .all(|i| n.heard(i, |e| matches!(e, SessionEvent::RaceStart { .. })))));
    }

    /// A console gone in the lobby or the room is dropped after 10 s, its
    /// seat free (ours).
    #[test]
    fn a_silent_member_leaves_the_room_after_10_seconds() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Race", 4));
        net.dead[2] = true;
        net.run(9500.0);
        assert_eq!(net.view(0).members.len(), 3);
        assert!(net.until(1500.0, |n| n.view(0).members.len() == 2));
        assert!(!net.heard(0, |e| matches!(e, SessionEvent::Notice { .. })));
        // The server gone, a member of the room knows as soon.
        net.dead[0] = true;
        net.run(9500.0);
        assert!(!net.heard(1, |e| matches!(e, SessionEvent::ConnectionLost)));
        net.run(1500.0);
        assert!(net.heard(1, |e| matches!(e, SessionEvent::ConnectionLost)));
    }

    /// A console 25 s silent, starting itself again for the race and for
    /// the room after it, keeps its seat on a server that did not start
    /// again; the hosting console last back, the first asks until it is.
    #[test]
    fn a_relaunch_of_25_seconds_keeps_its_seat() {
        let mut net = Net::new(Timing::CANON, 1, 5.0);
        net.gather(0, circuit("Race", 2));
        let resume = |net: &mut Net, i: usize, nonce: u32, silent: f64| {
            let carry = net.s(i).carry().expect("in a game");
            net.dead[i] = true;
            net.run(silent);
            let now = net.now;
            let name = if i == 0 { "Host" } else { "P1" };
            net.players[i].1 = Session::resume(me(name), &carry, nonce, Timing::CANON, now);
            net.dead[i] = false;
            net.events[i].clear();
        };
        net.s(1).set_ready(true);
        assert!(net.until(1000.0, |n| n.view(0).can_start));
        net.s(0).start_race();
        let loaded = |n: &Net| n.heard(1, |e| matches!(e, SessionEvent::LoadRace { .. }));
        assert!(net.until(20_000.0, loaded));
        net.run(100.0);
        net.s(0).race_loaded();
        resume(&mut net, 1, 7001, 25_000.0);
        net.s(1).race_loaded();
        assert!(net.until(5000.0, |n| (0..2)
            .all(|i| n.heard(i, |e| matches!(e, SessionEvent::RaceStart { .. })))));
        assert_eq!(net.view(0).members.len(), 2);
        net.s(0).finish(true, 60_000, 29_000, 0);
        net.s(1).finish(true, 61_000, 30_000, 0);
        assert!(net.until(20_000.0, |n| (0..2).all(|i| n.view(i).phase == Phase::Room)));
        // Both back to the room: the joiner in 8 s, the host in 25.
        let carries: Vec<Carry> = (0..2).map(|i| net.s(i).carry().unwrap()).collect();
        net.dead = vec![true; 2];
        net.run(8000.0);
        net.flight.clear();
        let now = net.now;
        net.players[1].1 = Session::resume(me("P1"), &carries[1], 7100, Timing::CANON, now);
        net.dead[1] = false;
        net.events[1].clear();
        net.run(17_000.0);
        let now = net.now;
        net.players[0].1 = Session::resume(me("Host"), &carries[0], 7101, Timing::CANON, now);
        net.dead[0] = false;
        assert!(net.until(2000.0, |n| n.players[1].1.snapshot(n.now).connected));
        net.run(RELAUNCH_SILENCE_MS + 1000.0);
        for i in 0..2 {
            assert_eq!(net.view(i).phase, Phase::Room, "{i}");
            assert_eq!(net.view(i).members.len(), 2, "{i}");
        }
        assert!(!net.heard(1, |e| matches!(e, SessionEvent::ConnectionLost)));
    }

    /// A console whose screen left a room the server still seats it in
    /// (back from a race, run 2026-12-21) joins it again: the room comes
    /// back as a join, with the others' cars.
    #[test]
    fn a_seated_player_s_join_again_gets_its_room() {
        let mut net = Net::new(FAST, 1, 5.0);
        let id = net.gather(0, circuit("Race", 4));
        assert!(net.until(1000.0, |n| n.players[1].1.car_description(0).is_some()));
        net.events[1].clear();
        net.s(1).join_game(id, "");
        assert!(net.until(3000.0, |n| n.heard(1, |e| matches!(
            e,
            SessionEvent::JoinedGame { id: joined } if *joined == id
        ))));
        assert!(net.until(1000.0, |n| n.players[1].1.car_description(0).is_some()));
        assert_eq!(net.view(0).members.len(), 2);
        net.run(JOIN_TIMEOUT_MS + 1000.0);
        assert!(!net.heard(1, |e| matches!(e, SessionEvent::Notice { .. })));
    }

    /// A chat line reaches the whole room, the sender's own copy marked
    /// sent; one sooner than 0.75 s after the last is dropped; a private
    /// line reaches its one player and the sender, never a third.
    #[test]
    fn chat_reaches_the_room_and_a_private_line_its_player() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Race", 4));
        for events in net.events.iter_mut() {
            events.clear();
        }
        net.s(1).chat(None, "  hello  ");
        net.run(300.0);
        for p in 0..3 {
            assert!(net.heard(p, |e| matches!(
                e,
                SessionEvent::Chat { text, private: false, sent, .. }
                    if text == "hello" && *sent == (p == 1)
            )));
        }
        net.s(1).chat(None, "again");
        net.run(300.0);
        assert!(!net.heard(
            0,
            |e| matches!(e, SessionEvent::Chat { text, .. } if text == "again")
        ));
        net.run(1000.0);
        net.s(1).chat(Some(0), "psst");
        let own = net.players[2]
            .1
            .snapshot(0.0)
            .game
            .as_ref()
            .map_or(9, |g| g.you);
        net.s(2).chat(Some(own), "me");
        net.run(300.0);
        assert!(net.heard(0, |e| matches!(
            e,
            SessionEvent::Chat { text, private: true, sent: false, name } if text == "psst" && !name.is_empty()
        )));
        assert!(net.heard(1, |e| matches!(
            e,
            SessionEvent::Chat { text, private: true, sent: true, .. } if text == "psst"
        )));
        assert!(!net.heard(
            2,
            |e| matches!(e, SessionEvent::Chat { text, .. } if text == "psst")
        ));
        assert!(!net.heard(
            2,
            |e| matches!(e, SessionEvent::Chat { text, .. } if text == "me")
        ));
    }

    /// A join the server never answers ends as "no such game" after
    /// [`JOIN_TIMEOUT_MS`], so "Joining game..." does not wait for ever.
    #[test]
    fn a_join_never_answered_gives_up() {
        let mut net = Net::new(FAST, 1, 5.0);
        let id = net.gather(0, circuit("Race", 4));
        net.s(1).leave_game();
        net.run(500.0);
        net.dead[0] = true;
        net.events[1].clear();
        net.s(1).join_game(id, "");
        net.run(JOIN_TIMEOUT_MS - 500.0);
        assert!(!net.heard(1, |e| matches!(e, SessionEvent::Notice { .. })));
        net.run(1000.0);
        assert!(net.heard(1, |e| matches!(
            e,
            SessionEvent::Notice {
                notice: Notice::NoGame,
                ..
            }
        )));
    }

    #[test]
    fn the_countdown_is_the_original_s() {
        let step = Timing::CANON.countdown_step_ms;
        assert_eq!(countdown_shown(0.0, step), Some(10));
        assert_eq!(countdown_shown(1199.0, step), Some(10));
        assert_eq!(countdown_shown(1200.0, step), Some(9));
        assert_eq!(countdown_shown(9599.0, step), Some(3));
        assert_eq!(countdown_shown(9600.0, step), Some(2));
        assert_eq!(countdown_shown(10_800.0, step), None);
        assert_eq!(countdown_shown(13_000.0, step), None);
        assert!(!countdown_done(13_199.0, step));
        assert!(countdown_done(13_200.0, step));
    }

    #[test]
    fn a_game_s_settings_are_the_original_s() {
        assert_eq!(players_allowed(MODE_URL, 4001), 6);
        assert_eq!(players_allowed(MODE_DRAG, DRAG_TRACK_OF_THREE), 3);
        assert_eq!(players_allowed(MODE_DRAG, 4401), 4);
        assert_eq!(players_allowed(MODE_CIRCUIT, 4001), 4);
        assert!(check_settings(&circuit("A", 4)).is_some());
        assert!(check_settings(&circuit("A", 5)).is_none());
        assert!(check_settings(&circuit("A", 1)).is_none());
        assert!(check_settings(&circuit("", 2)).is_none());
        let url = GameSettings {
            mode: MODE_URL,
            max_players: 6,
            ..circuit("U", 2)
        };
        assert!(check_settings(&url).is_some());
        let sprint = GameSettings {
            mode: MODE_SPRINT,
            laps: 5,
            ..circuit("S", 2)
        };
        assert_eq!(check_settings(&sprint).unwrap().laps, 1);
        let odd = GameSettings {
            mode: 5,
            ..circuit("M", 2)
        };
        assert!(check_settings(&odd).is_none());
        let no_laps = GameSettings {
            laps: 0,
            ..circuit("L", 2)
        };
        assert!(check_settings(&no_laps).is_none());
        // None, or Evenly Matched with one of the four classes.
        for (class, taken) in [(0, true), (CLASS_MOST, true), (CLASS_MOST + 1, false)] {
            let matched = GameSettings {
                class,
                ..circuit("E", 2)
            };
            assert_eq!(check_settings(&matched).is_some(), taken, "{class}");
        }
    }

    #[test]
    fn results_rank_finishers_then_the_rest() {
        let row = |slot: u8, result: u8, race_ms: u32, points: i32, order: u8| ResultRow {
            slot,
            name: format!("P{slot}"),
            result,
            race_ms,
            best_lap_ms: 0,
            points,
            order,
        };
        let rows = vec![
            row(0, RESULT_DISCONNECTED, 0, 0, 1),
            row(1, RESULT_FINISHED, 90_000, 10, 3),
            row(2, RESULT_UNFINISHED, 0, 0, 4),
            row(3, RESULT_FINISHED, 80_000, 50, 2),
        ];
        let slots = |mode| {
            ranked(&rows, mode)
                .iter()
                .map(|r| r.slot)
                .collect::<Vec<_>>()
        };
        assert_eq!(slots(MODE_CIRCUIT), vec![3, 1, 2, 0]);
        assert_eq!(slots(MODE_DRIFT), vec![3, 1, 2, 0]);
        let mut drift = rows.clone();
        drift[1].points = 90;
        assert_eq!(
            ranked(&drift, MODE_DRIFT)
                .iter()
                .map(|r| r.slot)
                .collect::<Vec<_>>(),
            vec![1, 3, 2, 0]
        );
    }

    #[test]
    fn the_channels_go_at_the_original_s_rates() {
        let mut sender = Sender::default();
        let mut counts = [0u32; 4];
        let mut packets = 0;
        // 60 fps for 10 s.
        for frame in 0..600 {
            let mask = sender.due(frame as f64 * 1000.0 / 60.0);
            if mask != 0 {
                packets += 1;
                assert!(mask & 1 != 0);
            }
            for (ch, count) in counts.iter_mut().enumerate() {
                *count += u32::from(mask & 1 << ch != 0);
            }
        }
        assert_eq!(packets, counts[0]);
        // 20, 10, 5 and 5 a second, give or take a frame's rounding.
        for (count, hz) in counts.iter().zip(CHANNEL_HZ) {
            let want = hz * 10.0;
            assert!(
                (f64::from(*count) - want).abs() <= want * 0.05 + 1.0,
                "{counts:?}"
            );
        }
    }

    #[test]
    fn games_are_made_listed_joined_and_cars_described() {
        let mut net = Net::new(FAST, 2, 5.0);
        let id = net.gather(1, circuit("Bayview", 4));
        let host = net.view(1);
        assert!(host.is_host);
        assert_eq!(host.you, 0);
        let names: Vec<_> = host
            .members
            .iter()
            .map(|m| (m.slot, m.name.clone()))
            .collect();
        assert_eq!(
            names,
            vec![
                (0, "P1".to_string()),
                (1, "Host".to_string()),
                (2, "P2".to_string())
            ]
        );
        // The server's own player joined like anyone.
        assert_eq!(net.view(0).you, 1);
        assert!(!net.view(0).is_host);
        let listing = &net.snap(2).games[0];
        assert_eq!(
            (listing.id, listing.players, listing.locked),
            (id, 3, false)
        );
        assert!(listing.settings.password.is_empty());
        // Every member has every other's car, by slot.
        net.run(300.0);
        for i in 0..3 {
            let you = net.view(i).you;
            for m in net.view(i).members {
                if m.slot == you {
                    continue;
                }
                let want = match m.name.as_str() {
                    "Host" => "net0.model=CAR0\n",
                    "P1" => "net0.model=CAR1\n",
                    _ => "net0.model=CAR2\n",
                };
                assert_eq!(
                    net.s(i).car_description(m.slot),
                    Some(want.as_bytes()),
                    "{i} sees {}",
                    m.name
                );
                assert!(m.car);
            }
        }
        // A pings shown for the joiners.
        assert!(net.view(1).members.iter().any(|m| m.ping_ms >= 9));
        // Leaving: back in the lobby, the game a member short.
        net.s(2).leave_game();
        net.run(200.0);
        assert!(!net.in_game(2));
        assert_eq!(net.view(1).members.len(), 2);
        assert_eq!(net.snap(2).games[0].players, 2);
    }

    #[test]
    fn joins_are_refused_with_the_original_s_reasons() {
        let mut net = Net::new(FAST, 3, 5.0);
        assert!(net.until(3000.0, |n| n
            .players
            .iter()
            .all(|p| p.1.snapshot(n.now).connected)));
        let locked = GameSettings {
            password: "secret".into(),
            ..circuit("Locked", 2)
        };
        net.s(0).create_game(locked);
        assert!(net.until(1000.0, |n| !n.players[1].1.snapshot(n.now).games.is_empty()));
        let id = net.snap(1).games[0].id;
        assert!(net.snap(1).games[0].locked);
        let refused = |n: &Net, i: usize, what: Notice| {
            n.heard(
                i,
                |e| matches!(e, SessionEvent::Notice { notice, .. } if *notice == what),
            )
        };
        net.s(1).join_game(id, "wrong");
        assert!(net.until(1000.0, |n| refused(n, 1, Notice::Password)));
        assert!(!net.in_game(1));
        net.s(1).join_game(id, "secret");
        assert!(net.until(1000.0, |n| n.in_game(1)));
        net.s(2).join_game(id, "secret");
        assert!(net.until(1000.0, |n| refused(n, 2, Notice::Full)));
        net.s(2).join_game(999, "");
        assert!(net.until(1000.0, |n| refused(n, 2, Notice::NoGame)));
        // A started game: the countdown under way refuses.
        net.s(2).create_game(circuit("Open", 4));
        assert!(net.until(1000.0, |n| n.in_game(2)));
        let open = net.view(2).id;
        net.s(3).join_game(open, "");
        assert!(net.until(1000.0, |n| n.in_game(3)));
        net.s(3).set_ready(true);
        assert!(net.until(1000.0, |n| n.view(2).can_start));
        net.s(2).start_race();
        assert!(net.until(1000.0, |n| n.view(2).phase == Phase::Countdown));
        // The other game's members leave theirs to try.
        net.s(1).join_game(open, "");
        assert!(net.until(1000.0, |n| refused(n, 1, Notice::Started)));
        assert_eq!(net.view(1).id, id, "still in its own game");
    }

    #[test]
    fn ready_start_and_the_countdown_at_the_original_s_pace() {
        let mut net = Net::new(Timing::CANON, 1, 5.0);
        net.gather(0, circuit("Pace", 2));
        assert!(!net.view(0).can_start, "the client not ready");
        net.s(0).start_race();
        net.run(200.0);
        assert_eq!(net.view(0).phase, Phase::Room);
        net.s(1).set_ready(true);
        assert!(net.until(1000.0, |n| n.view(0).can_start));
        // Cancel Ready stops a countdown.
        net.s(0).start_race();
        assert!(net.until(1000.0, |n| n.view(1).countdown == Some(10)));
        net.run(1500.0);
        assert_eq!(net.view(1).countdown, Some(9));
        net.s(1).set_ready(false);
        assert!(net.until(1000.0, |n| n.view(0).phase == Phase::Room));
        assert!(!net.view(0).can_start);
        // Again, to the start: 10 to 2, two blank, the load at 13.2 s.
        net.s(1).set_ready(true);
        assert!(net.until(1000.0, |n| n.view(0).can_start));
        net.s(0).start_race();
        let began = net.now;
        assert!(net.until(1000.0, |n| n.view(0).countdown == Some(10)));
        let mut seen = Vec::new();
        while !net.heard(1, |e| matches!(e, SessionEvent::LoadRace { .. })) {
            net.step(10.0);
            let shown = net.view(1).countdown;
            if seen.last() != Some(&shown) {
                seen.push(shown);
            }
            assert!(net.now - began < 14_000.0);
        }
        let mut want: Vec<_> = (2..=10).rev().map(Some).collect();
        want.push(None);
        assert_eq!(seen, want);
        let took = net.now - began;
        assert!((13_200.0..13_300.0).contains(&took), "{took}");
    }

    #[test]
    fn a_race_from_the_start_to_the_results_and_back() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Race", 4));
        net.start(0);
        // One start for all, on the caller's clock.
        let starts: Vec<f64> = (0..3)
            .map(|i| {
                net.events[i]
                    .iter()
                    .find_map(|e| match e {
                        SessionEvent::RaceStart { start_ms } => Some(*start_ms),
                        _ => None,
                    })
                    .unwrap()
            })
            .collect();
        for s in &starts {
            assert!((s - starts[0]).abs() < 3.0, "{starts:?}");
        }
        // Not sent before every racer is ready and 2 s (here 0.2 s) on;
        // at least the margin ahead of its sending.
        assert!(starts[0] > net.now - 200.0, "{starts:?} {}", net.now);
        // Each racer sees the others' cars at the original's rates.
        let before: Vec<Vec<[u32; 4]>> = (0..3)
            .map(|i| {
                (0..3u8)
                    .map(|slot| net.s(i).remote(slot).map_or([0; 4], |r| r.channels))
                    .collect()
            })
            .collect();
        net.run(2000.0);
        for i in 0..3 {
            let you = net.view(i).you;
            for slot in 0..3u8 {
                let remote = net.s(i).remote(slot);
                if slot == you {
                    assert!(remote.is_none());
                    continue;
                }
                let r = remote.expect("a remote racer").clone();
                let got: Vec<u32> = (0..4)
                    .map(|ch| r.channels[ch] - before[i][slot as usize][ch])
                    .collect();
                assert!((38..=41).contains(&got[0]), "{got:?}");
                assert!((19..=21).contains(&got[1]), "{got:?}");
                assert!((9..=11).contains(&got[2]), "{got:?}");
                assert!((9..=11).contains(&got[3]), "{got:?}");
                let now = net.now;
                let pose = net.s(i).remote_pose(slot, now).unwrap();
                let radius = (pose.position[0].powi(2) + pose.position[1].powi(2)).sqrt();
                assert!(radius > 45.0 && radius < 85.0, "{radius}");
                assert_eq!(
                    net.s(i).remote_link(slot, now),
                    Some(net_remote_car::Link::Live)
                );
            }
        }
        // The racers' scores reach the others.
        let now = net.now;
        net.s(1).score(1, 250.0, 0, now);
        net.run(100.0);
        let p1 = net.view(1).you;
        assert_eq!(net.s(0).remote_score(p1).map(|s| s.lap), Some(1));
        // The finish: two finish, one does not.
        net.s(1).finish(true, 61_000, 30_000, 0);
        net.s(0).finish(true, 60_000, 29_000, 0);
        net.run(100.0);
        assert_eq!(net.view(2).phase, Phase::Racing);
        net.s(2).finish(false, 0, 0, 0);
        assert!(net.until(1000.0, |n| (0..3)
            .all(|i| n.view(i).phase == Phase::Results)));
        for i in 0..3 {
            assert!(net.heard(i, |e| matches!(
                e,
                SessionEvent::Results { next_ms: Some(_) }
            )));
            let results = net.view(i).results;
            let order: Vec<_> = results.iter().map(|r| (r.name.clone(), r.result)).collect();
            assert_eq!(
                order,
                vec![
                    ("Host".to_string(), RESULT_FINISHED),
                    ("P1".to_string(), RESULT_FINISHED),
                    ("P2".to_string(), RESULT_UNFINISHED),
                ]
            );
        }
        // The next race's time out: back in the room, not ready.
        assert!(net.until(1500.0, |n| (0..3).all(|i| n.view(i).phase == Phase::Room)));
        assert!(net.heard(1, |e| *e == SessionEvent::BackToRoom));
        assert!(net.view(0).members.iter().all(|m| !m.ready));
    }

    /// A three-player outrun's game, its points to win the setting's.
    fn an_outrun(points: u8) -> GameSettings {
        GameSettings {
            mode: MODE_OUTRUN,
            max_players: 3,
            outrun_points: points,
            ..circuit("Outrun", 3)
        }
    }

    /// An outrun's rows by place: slot, result, points held.
    fn placed(net: &Net, i: usize) -> Vec<(u8, u8, i32)> {
        let results = net.view(i).results;
        results
            .iter()
            .map(|r| (r.slot, r.result, r.points))
            .collect()
    }

    /// An outrun's leader and losers are the host's judge's; places and
    /// points from the last up; the next race by itself on another track,
    /// the winner its leader, until one player has the points.
    #[test]
    fn an_outrun_series_goes_on_until_the_points_are_won() {
        use lan_outrun::Verdict::{Leads, Lost};
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, an_outrun(1));
        net.start(0);
        let track = net.view(2).settings.track;
        assert!(lan_outrun::TRACKS.contains(&track), "{track}");
        let leader = |n: &Net, i: usize| n.players[i].1.room().map(|r| r.leader);
        assert_eq!(leader(&net, 1), Some(0));
        // A player judges nothing and gives itself no result.
        net.s(1).outrun_says(Lost(0), 1000);
        net.s(1).finish(true, 1, 1, 0);
        net.run(100.0);
        assert!(net.view(0).results.iter().all(|r| r.result == RESULT_NONE));
        net.s(0).outrun_says(Leads(1), 3000);
        assert!(net.until(1000.0, |n| leader(n, 2) == Some(1)));
        net.s(0).outrun_says(Lost(2), 9000);
        net.run(50.0);
        net.s(0).outrun_says(Lost(0), 9500);
        net.events.iter_mut().for_each(Vec::clear);
        assert!(net.until(1000.0, |n| (0..3)
            .all(|i| n.view(i).phase == Phase::Results)));
        let want = [
            (1, RESULT_WON, 10),
            (0, RESULT_LOST, 6),
            (2, RESULT_LOST, 3),
        ];
        assert_eq!(placed(&net, 2), want);
        let rows = net.view(0).results;
        assert_eq!([rows[0].best_lap_ms, rows[1].best_lap_ms], [6500, 3000]);
        assert_eq!([rows[0].race_ms, rows[2].race_ms], [9500, 9000]);
        // Ten points of twenty: another, with no one's asking.
        assert!(net.until(2000.0, |n| n
            .heard(2, |e| *e == SessionEvent::LoadRace { restart: true })));
        let next = net.view(2).settings.track;
        assert!(lan_outrun::TRACKS.contains(&next) && next != track);
        assert_eq!(leader(&net, 2), Some(1));
        let carried = Carry::from_text(&net.s(2).carry().unwrap().to_text()).unwrap();
        assert_eq!(carried.room.settings.track, next);
        assert_eq!(carried.room.leader, 1);
        assert_eq!(placed(&net, 0), [(0, 0, 6), (1, 0, 10), (2, 0, 3)]);
        for i in 0..3 {
            net.s(i).race_loaded();
        }
        assert!(net.until(1000.0, |n| (0..3).all(|i| n.view(i).phase == Phase::Racing)));
        net.s(0).outrun_says(Lost(2), 5000);
        net.s(0).outrun_says(Lost(0), 6000);
        assert!(net.until(1000.0, |n| n.view(2).phase == Phase::Results));
        let want = [
            (1, RESULT_WON, 20),
            (0, RESULT_LOST, 12),
            (2, RESULT_LOST, 6),
        ];
        assert_eq!(placed(&net, 2), want);
        assert!(net.until(2000.0, |n| (0..3).all(|i| n.view(i).phase == Phase::Room)));
        // A new series starts from none.
        net.driving = vec![false; 3];
        net.events.iter_mut().for_each(Vec::clear);
        net.start(0);
        assert!(net.view(1).results.iter().all(|r| r.points == 0));
        assert_eq!(leader(&net, 1), Some(0));
    }

    /// The judge's times are the race's: a hostile host's of 49 days are no
    /// further on than a start may be, and what a spoiled carry holds is
    /// added to without wrapping round.
    #[test]
    fn a_judge_s_times_and_points_stay_in_bounds() {
        use lan_outrun::Verdict::{Leads, Lost};
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, an_outrun(5));
        net.start(0);
        let Role::Host { lobby, .. } = &mut net.s(0).role else {
            panic!("the host");
        };
        lobby.games[0].results[1].points = i32::MAX - 1;
        lobby.games[0].results[0].best_lap_ms = u32::MAX - 1;
        net.s(0).outrun_says(Leads(1), u32::MAX);
        net.s(0).outrun_says(Lost(0), u32::MAX);
        assert!(net.until(1000.0, |n| n.view(1).phase == Phase::Results));
        let rows = net.view(1).results;
        assert_eq!((rows[0].slot, rows[1].slot), (1, 0));
        assert_eq!(rows[0].points, i32::MAX);
        assert_eq!(rows[1].best_lap_ms, u32::MAX);
        assert!(rows.iter().all(|r| r.race_ms < 60_000), "{rows:?}");
        assert!(rows[0].best_lap_ms < 60_000, "{rows:?}");
    }

    /// The leader's console gone, the first racer left leads; the others
    /// gone, the last one wins at once.
    #[test]
    fn an_outrun_s_leader_leaves() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, an_outrun(0));
        net.start(0);
        net.run(500.0);
        net.s(0).outrun_says(lan_outrun::Verdict::Leads(2), 100);
        net.run(50.0);
        net.s(2).leave_game();
        net.run(100.0);
        assert_eq!(net.s(1).room().map(|r| r.leader), Some(0));
        assert_eq!(net.view(0).phase, Phase::Racing);
        assert_eq!(placed(&net, 1).last(), Some(&(2, RESULT_DISCONNECTED, 3)));
        net.s(1).leave_game();
        assert!(net.until(1000.0, |n| n.view(0).phase == Phase::Results));
        assert_eq!(placed(&net, 0)[0], (0, RESULT_WON, 10));
        // No one to race on with: the room.
        assert!(net.until(2000.0, |n| n.view(0).phase == Phase::Room));
    }

    /// Every mode's race, from the room to the go, the finish as that mode
    /// ends, its results in that mode's order, and the room again, twice.
    #[test]
    fn every_mode_goes_finishes_and_comes_back_to_the_room() {
        for mode in MODES.into_iter().filter(|&mode| mode != MODE_OUTRUN) {
            let mut net = Net::new(FAST, 2, 5.0);
            net.gather(
                0,
                GameSettings {
                    mode,
                    max_players: 3,
                    ..circuit("Modes", 3)
                },
            );
            for race in 0..2 {
                net.events.iter_mut().for_each(Vec::clear);
                net.start(0);
                net.run(500.0);
                for i in 0..3 {
                    let now = net.now;
                    net.s(i).score(1, 10.0, 100 * i as i32, now);
                    net.s(i).set_own_car(&circling(now, 50.0), now);
                }
                net.run(100.0);
                // A drag's losers blow and total; a drift's times lie.
                let ends: [(u8, u32, i32); 3] = match mode {
                    MODE_DRAG => [(RESULT_BLOWN, 0, 0), (1, 12_000, 0), (RESULT_TOTALED, 0, 0)],
                    MODE_DRIFT => [(1, 60_000, 10), (1, 61_000, 900), (1, 62_000, 500)],
                    _ => [(1, 62_000, 0), (1, 60_000, 0), (RESULT_UNFINISHED, 0, 0)],
                };
                let best = match mode {
                    MODE_DRAG => [1, 0, 2],
                    MODE_DRIFT => [1, 2, 0],
                    _ => [1, 0, 2],
                };
                for (i, &(result, ms, points)) in ends.iter().enumerate() {
                    if mode == MODE_DRIFT {
                        let slot = net.view(i).you;
                        let other = (i + 1) % 3;
                        let score = net.s(other).remote_score(slot);
                        assert_eq!(score.map(|s| s.points), Some(100 * i as i32), "live");
                    }
                    net.s(i).finish_as(result, ms, ms / 2, points);
                    net.run(50.0);
                }
                assert!(
                    net.until(1000.0, |n| (0..3)
                        .all(|i| n.view(i).phase == Phase::Results)),
                    "{mode}: the results, race {race}"
                );
                for i in 0..3 {
                    let results = net.view(i).results;
                    let got: Vec<_> = results.iter().map(|r| (r.result, r.points)).collect();
                    let want: Vec<_> = best
                        .iter()
                        .map(|&w: &usize| (ends[w].0, ends[w].2))
                        .collect();
                    assert_eq!(got, want, "{mode}: {i}'s rows");
                }
                assert!(
                    net.until(2000.0, |n| (0..3).all(|i| n.view(i).phase == Phase::Room)),
                    "{mode}: the room, race {race}"
                );
                net.driving = vec![false; 3];
            }
        }
    }

    #[test]
    fn the_host_s_restart_loads_the_race_again() {
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Again", 2));
        net.start(0);
        net.s(0).finish(true, 1, 1, 0);
        net.s(1).finish(true, 2, 2, 0);
        assert!(net.until(1000.0, |n| n.view(1).phase == Phase::Results));
        net.events.iter_mut().for_each(Vec::clear);
        net.s(0).restart_race();
        // Asked first; nobody loads before the answer.
        assert!(net.until(1000.0, |n| n.heard(1, asked)));
        assert!(!net.heard(0, asked), "not of the host");
        let seed = net.view(1).seed;
        net.run(3000.0);
        assert!(!net.heard(0, loads) && !net.heard(1, loads));
        assert_eq!(net.view(1).results.len(), 2, "the results stay up");
        net.s(1).set_ready(true);
        assert!(net.until(1000.0, |n| n.heard(0, loads) && n.heard(1, loads)));
        net.run(500.0);
        assert!(net.s(0).settled(), "all heard");
        assert_eq!(net.view(1).seed, seed, "the same scene again");
        // From the room it is another's.
        for i in 0..2 {
            net.s(i).race_loaded();
        }
        assert!(net.until(20_000.0, |n| n.view(1).phase == Phase::Racing));
        for i in 0..2 {
            net.s(i).finish(true, 1, 1, 0);
        }
        assert!(net.until(20_000.0, |n| n.view(1).phase == Phase::Room));
        net.s(1).set_ready(true);
        net.run(200.0);
        net.s(0).start_race();
        assert!(net.until(20_000.0, |n| {
            !matches!(n.view(1).phase, Phase::Room | Phase::Countdown)
        }));
        assert_ne!(net.view(1).seed, seed);
    }

    fn asked(e: &SessionEvent) -> bool {
        matches!(
            e,
            SessionEvent::Notice {
                notice: Notice::RestartRequested,
                ..
            }
        )
    }

    fn loads(e: &SessionEvent) -> bool {
        *e == SessionEvent::LoadRace { restart: true }
    }

    /// A client's No leaves the game, and the rest restart without it; one
    /// that never answers is dropped after its 15 s; with nobody left the
    /// results run out as they would have.
    #[test]
    fn a_restart_goes_on_without_those_who_do_not_want_it() {
        let mut net = Net::new(FAST, 3, 5.0);
        net.gather(0, circuit("Again", 4));
        net.start(0);
        for i in 0..4 {
            net.s(i).finish(true, 1000, 1000, 0);
        }
        assert!(net.until(1000.0, |n| n.view(3).phase == Phase::Results));
        net.events.iter_mut().for_each(Vec::clear);
        net.s(0).restart_race();
        assert!(net.until(1000.0, |n| (1..4).all(|i| n.heard(i, asked))));
        net.s(1).set_ready(true);
        net.s(2).leave_game();
        net.run(RESTART_ANSWER_MS);
        assert!(!net.heard(0, loads), "one has yet to answer");
        assert!(net.until(RESTART_MARGIN_MS + 1000.0, |n| {
            n.heard(0, loads) && n.heard(1, loads)
        }));
        assert!(!net.heard(2, loads) && !net.heard(3, loads));
        assert!(!net.in_game(3));

        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Alone", 2));
        net.start(0);
        net.s(0).finish(true, 1, 1, 0);
        net.s(1).finish(true, 2, 2, 0);
        assert!(net.until(1000.0, |n| n.view(1).phase == Phase::Results));
        net.events.iter_mut().for_each(Vec::clear);
        net.s(0).restart_race();
        assert!(net.until(1000.0, |n| n.heard(1, asked)));
        net.s(1).leave_game();
        assert!(net.until(RESTART_ANSWER_MS + 1000.0, |n| n
            .heard(0, |e| *e == SessionEvent::BackToRoom)));
        assert!(!net.heard(0, loads));
    }

    #[test]
    fn a_racer_who_leaves_is_0xc_and_the_host_leaving_ends_it() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(1, circuit("Leave", 4));
        net.start(1);
        net.run(300.0);
        let p2 = net.view(2).you;
        net.s(2).leave_game();
        assert!(net.until(1000.0, |n| n.heard(0, |e| matches!(
            e,
            SessionEvent::Notice { notice: Notice::Disconnected, name, .. } if name == "P2"
        ))));
        assert!(net.until(1000.0, |n| n
            .view(1)
            .results
            .iter()
            .any(|r| r.slot == p2 && r.result == RESULT_DISCONNECTED)));
        // The host (the joiner P1) leaves: the race over for the rest.
        net.s(1).leave_game();
        assert!(net.until(1000.0, |n| !n.in_game(0)));
        assert!(net.heard(0, |e| matches!(
            e,
            SessionEvent::Notice {
                notice: Notice::HostQuit,
                ..
            }
        )));
        assert!(net.heard(0, |e| *e == SessionEvent::LeftGame));
        assert!(net.snap(0).games.is_empty());
    }

    #[test]
    fn a_silent_racer_is_dropped_after_20_seconds() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Silence", 4));
        net.start(0);
        net.run(200.0);
        let p2 = net.view(2).you;
        net.dead[2] = true;
        let went = net.now;
        assert!(net.until(25_000.0, |n| n
            .view(0)
            .results
            .iter()
            .any(|r| r.slot == p2 && r.result == RESULT_DISCONNECTED)));
        let took = net.now - went;
        assert!((20_000.0..21_500.0).contains(&took), "{took}");
        assert!(net.until(500.0, |n| n.heard(1, |e| matches!(
            e,
            SessionEvent::Notice { notice: Notice::Disconnected, slot, .. } if *slot == p2
        ))));
        // The other two finish, and the results come.
        net.s(0).finish(true, 1, 1, 0);
        net.s(1).finish(true, 2, 2, 0);
        assert!(net.until(1000.0, |n| n.view(1).phase == Phase::Results));
    }

    #[test]
    fn the_server_gone_is_the_connection_lost() {
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Gone", 2));
        net.start(0);
        let now = net.now;
        let out = net.s(0).close(now);
        let (from, now) = (net.players[0].0, net.now);
        for o in out {
            net.flight.push((now + 5.0, from, o.to, o.bytes));
        }
        net.dead[0] = true;
        assert!(net.until(1000.0, |n| n
            .heard(1, |e| *e == SessionEvent::ConnectionLost)));
        assert!(!net.in_game(1));
    }

    #[test]
    fn a_start_never_under_way_cannot_start() {
        let mut net = Net::new(FAST, 2, 5.0);
        net.gather(0, circuit("Stuck", 4));
        for i in 1..3 {
            net.s(i).set_ready(true);
        }
        assert!(net.until(1000.0, |n| n.view(0).can_start));
        net.s(0).start_race();
        // One joiner falls silent as the countdown runs: it never loads.
        net.dead[2] = true;
        assert!(net.until(8000.0, |n| n.heard(1, |e| matches!(
            e,
            SessionEvent::Notice {
                notice: Notice::CannotStart,
                ..
            }
        ))));
        assert!(net.until(500.0, |n| n.view(1).phase == Phase::Room));
    }

    #[test]
    fn the_joiner_s_clock_is_the_host_s() {
        let mut net = Net::new(FAST, 1, 7.0);
        net.gather(0, circuit("Clock", 2));
        net.run(3000.0);
        let now = net.now;
        let host = net.s(1).host_ms(now).unwrap();
        assert!((host - now).abs() < 1.5, "{host} at {now}");
        net.start(0);
        net.run(1000.0);
        let now = net.now;
        let host = net.s(1).host_ms(now).unwrap();
        assert!((host - now).abs() < 1.5, "{host} at {now}");
    }

    #[test]
    fn a_drag_race_sends_its_control() {
        let mut net = Net::new(FAST, 1, 5.0);
        let drag = GameSettings {
            mode: MODE_DRAG,
            track: 4401,
            ..circuit("Drag", 2)
        };
        net.gather(0, drag);
        net.start(0);
        net.run(500.0);
        let you = net.view(1).you;
        let remote = net.s(0).remote(you).unwrap();
        assert_eq!(remote.pose.unwrap().drag_control, Some(0.0));
    }

    /// The whole of it over this machine's loopback: a game made, joined,
    /// readied, started, raced and its results.
    #[test]
    fn a_race_over_real_sockets() {
        let bind = Bind {
            ip: Ipv4Addr::LOCALHOST,
            game: 39_910,
            find: 39_911,
        };
        let mut host = LanPlay::host(me("Host"), "Loop", bind, [3; 16], FAST, 0.0).unwrap();
        let mut join = LanPlay::join(
            me("Joiner"),
            SocketAddrV4::new(Ipv4Addr::LOCALHOST, 39_910),
            Bind {
                ip: Ipv4Addr::LOCALHOST,
                game: 0,
                find: 0,
            },
            4242,
            FAST,
            0.0,
        )
        .unwrap();
        host.session.set_car(b"net0.model=HOST\n");
        join.session.set_car(b"net0.model=JOIN\n");
        host.session.create_game(circuit("Loop", 2));
        let started = Instant::now();
        let mut log = Vec::new();
        let (mut joined, mut readied, mut begun, mut finished) = (false, false, false, false);
        let mut host_events = Vec::new();
        let mut join_events = Vec::new();
        while started.elapsed() < Duration::from_secs(10) {
            let now = started.elapsed().as_secs_f64() * 1000.0;
            log.extend(host.pump(now));
            log.extend(join.pump(now));
            host_events.extend(host.session.take_events());
            join_events.extend(join.session.take_events());
            let snap = join.session.snapshot(now);
            if !joined && !snap.games.is_empty() {
                join.session.join_game(snap.games[0].id, "");
                joined = true;
            }
            if joined && !readied && snap.game.is_some() {
                join.session.set_ready(true);
                readied = true;
            }
            if readied && !begun && host.session.snapshot(now).game.is_some_and(|g| g.can_start) {
                host.session.start_race();
                begun = true;
            }
            for (play, events) in [(&mut host, &host_events), (&mut join, &join_events)] {
                if events
                    .iter()
                    .any(|e| matches!(e, SessionEvent::LoadRace { .. }))
                {
                    play.session.race_loaded();
                }
                if events
                    .iter()
                    .any(|e| matches!(e, SessionEvent::RaceStart { .. }))
                {
                    play.session.set_own_car(&circling(now, 60.0), now);
                }
            }
            let racing = |events: &Vec<SessionEvent>| {
                events
                    .iter()
                    .any(|e| matches!(e, SessionEvent::RaceStart { .. }))
            };
            if !finished
                && racing(&host_events)
                && racing(&join_events)
                && join.session.remote(0).is_some_and(|r| r.packets > 10)
                && host.session.remote(1).is_some_and(|r| r.packets > 10)
            {
                host.session.finish(true, 60_000, 30_000, 0);
                join.session.finish(true, 61_000, 30_500, 0);
                finished = true;
            }
            if join_events
                .iter()
                .any(|e| matches!(e, SessionEvent::Results { .. }))
            {
                break;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        let text = log.join("\n");
        assert!(finished, "{text}");
        assert!(
            join_events
                .iter()
                .any(|e| matches!(e, SessionEvent::Results { .. })),
            "{text}"
        );
        let now = started.elapsed().as_secs_f64() * 1000.0;
        let results = join.session.snapshot(now).game.unwrap().results;
        assert_eq!(results[0].name, "Host");
        assert_eq!(
            join.session.car_description(0),
            Some(&b"net0.model=HOST\n"[..])
        );
        assert_eq!((host.errors, join.errors), (0, 0));
        join.close(now);
        host.close(now);
    }

    fn seats(net: &Net, i: usize) -> Vec<(u8, String)> {
        let mut seats: Vec<(u8, String)> = net
            .view(i)
            .members
            .iter()
            .map(|m| (m.slot, m.name.clone()))
            .collect();
        seats.sort();
        seats
    }

    /// REJOIN is for a console starting itself again. From a player seated
    /// in the game it does nothing: it took another's seat, or a seat past
    /// the end of the list the leave had just shortened.
    #[test]
    fn a_seated_player_s_rejoin_does_nothing() {
        for slot in [0u8, 2] {
            let mut net = Net::new(FAST, 2, 5.0);
            let id = net.gather(0, circuit("Race", 4));
            let before = seats(&net, 0);
            let token = net.view(1).seed;
            net.s(1).view.request(Message::Rejoin { id, slot, token });
            net.run(500.0);
            for i in 0..3 {
                assert!(net.in_game(i), "slot {slot}: {i} in the game");
                assert_eq!(seats(&net, i), before, "slot {slot}");
                assert_eq!(net.view(i).you, i as u8, "slot {slot}");
            }
        }
    }

    /// The same from the host of a game, whose leaving takes its game out
    /// of the list the asked one was found in.
    #[test]
    fn a_host_s_rejoin_elsewhere_finds_its_way() {
        let mut net = Net::new(FAST, 2, 5.0);
        assert!(net.until(3000.0, |n| n
            .players
            .iter()
            .all(|p| p.1.snapshot(n.now).connected)));
        net.s(1).create_game(circuit("First", 4));
        assert!(net.until(1000.0, |n| n.in_game(1)));
        net.s(0).create_game(circuit("Second", 4));
        assert!(net.until(1000.0, |n| n.in_game(0)));
        let (id, token) = (net.view(0).id, net.view(0).seed);
        net.s(1)
            .view
            .request(Message::Rejoin { id, slot: 0, token });
        net.run(500.0);
        assert!(net.view(0).is_host);
        assert_eq!(seats(&net, 0), vec![(0, "Host".to_string())]);
    }

    /// What a room tells its members is not enough to take one's seat: a
    /// player who has left cannot come back as the host.
    #[test]
    fn a_seat_is_taken_back_by_its_own_console_alone() {
        let mut net = Net::new(FAST, 2, 5.0);
        let id = net.gather(1, circuit("Race", 4));
        let token = net.view(2).seed;
        net.s(2).leave_game();
        net.run(200.0);
        net.s(2)
            .view
            .request(Message::Rejoin { id, slot: 0, token });
        net.run(500.0);
        assert!(net.in_game(1) && net.view(1).is_host);
        assert_eq!(
            seats(&net, 0),
            vec![(0, "P1".to_string()), (1, "Host".to_string())]
        );
        assert!(!net.in_game(2));
    }

    /// One member asking again and again (its join, its Ready, its car, its
    /// chat) does not fill the queue of another whose console is starting
    /// itself again, which would drop it from the server.
    #[test]
    fn a_member_s_flood_unseats_nobody() {
        let mut net = Net::new(FAST, 2, 5.0);
        let id = net.gather(0, circuit("Race", 4));
        net.dead[2] = true;
        for i in 0..800u32 {
            if i % 4 == 0 && net.s(1).view.requests.len() < 8 {
                let ask = match i / 4 % 4 {
                    0 => Message::JoinGame {
                        id,
                        password: String::new(),
                    },
                    1 => Message::Ready { ready: true },
                    2 => Message::Ready { ready: false },
                    _ => Message::CarDescription {
                        slot: 0xFF,
                        fragment: 0,
                        fragments: 1,
                        bytes: format!("net0.model=CAR{i}\n").into_bytes(),
                    },
                };
                net.s(1).view.request(ask);
            }
            net.step(10.0);
        }
        net.dead[2] = false;
        net.run(1000.0);
        assert_eq!(net.view(0).members.len(), 3);
        assert!(net.in_game(2));
        assert!(!net.heard(2, |e| matches!(e, SessionEvent::ConnectionLost)));
        // The car it settled on reaches the others.
        net.run(10_000.0);
        assert_eq!(
            net.s(0).car_description(1),
            Some(&b"net0.model=CAR796\n"[..])
        );
        assert_eq!(
            net.s(2).car_description(1),
            Some(&b"net0.model=CAR796\n"[..])
        );
    }

    /// A server's lobby of `players`, in one game, its host the first.
    fn lobby(players: u8) -> Lobby {
        let mut lobby = Lobby::new(FAST, [1; 16]);
        for peer in 0..players {
            lobby.peer_joined(peer, &format!("P{peer}"));
        }
        lobby.on_message(0, Message::CreateGame(circuit("Race", 4)), 0.0);
        for peer in 1..players {
            let join = Message::JoinGame {
                id: lobby.games[0].id,
                password: String::new(),
            };
            lobby.on_message(peer, join, 0.0);
        }
        lobby.take_out();
        lobby
    }

    /// SCOREs are relayed the newest alone, however many came.
    #[test]
    fn a_racer_s_scores_are_relayed_once_a_poll() {
        let mut lobby = lobby(3);
        lobby.games[0].host_state = host_state::RACING;
        for lap in 0..200 {
            let score = Message::Score {
                slot: 0,
                lap,
                distance: 1.0,
                points: 0,
            };
            lobby.on_message(1, score, 0.0);
        }
        let scores: Vec<(u8, u8)> = lobby
            .take_out()
            .into_iter()
            .filter_map(|(to, message, _)| match message {
                Message::Score { slot: 1, lap, .. } => Some((to, lap)),
                _ => None,
            })
            .collect();
        assert_eq!(scores, vec![(0, 199), (2, 199)]);
    }

    /// Past 65,535 games the ids start again, never at one still open.
    #[test]
    fn a_game_s_id_is_its_own() {
        let mut lobby = lobby(3);
        assert_eq!(lobby.games[0].id, 1);
        lobby.next_id = u16::MAX;
        lobby.on_message(1, Message::CreateGame(circuit("B", 4)), 0.0);
        lobby.on_message(2, Message::CreateGame(circuit("C", 4)), 0.0);
        let mut ids: Vec<u16> = lobby.games.iter().map(|g| g.id).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), 3, "{ids:?}");
        assert!(!ids.contains(&0));
    }

    /// A flood on a port is read a part a frame, not until it stops.
    #[test]
    fn a_flood_is_read_a_part_a_frame() {
        let socket = bound(Ipv4Addr::LOCALHOST, 0).unwrap();
        let from = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        for _ in 0..200 {
            from.send_to(b"x", socket.local_addr().unwrap()).unwrap();
        }
        let mut errors = 0;
        let first = drain(&socket, &mut errors).len();
        assert!((1..=128).contains(&first), "{first}");
        assert_eq!(errors, 0);
        // The rest waits for the next frames.
        let rest: usize = (0..4).map(|_| drain(&socket, &mut errors).len()).sum();
        assert_eq!(first + rest, 200);
    }

    /// A racer's times are its own to send: one far in the past, its
    /// velocity then carried to now by an acceleration, threw its car out
    /// of the world.
    #[test]
    fn a_racer_s_times_cannot_throw_its_car() {
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Race", 2));
        net.start(0);
        net.driving[1] = false;
        net.run(300.0);
        let now = net.now;
        net.s(0).view.remotes[1] = None;
        let spam = |t: f64, motion: bool| {
            let spam = CarSpam {
                sim_time: t as f32,
                driver: 1,
                real_time: 0.0,
                pose: Some(SpamPose {
                    position: [10.0, 0.0, 0.0],
                    rotation: [0.0, 0.0, 0.0, 1.0],
                    acceleration: [100.0, 100.0, 0.0],
                    ..SpamPose::default()
                }),
                motion: motion.then_some(SpamMotion::default()),
                ..CarSpam::default()
            };
            RawSpam::encode(&spam, false).unwrap()
        };
        for (first, second) in [(-3.0e38, 0.0), (now / 1000.0 - 15.0, now / 1000.0)] {
            net.s(0).view.remotes[1] = None;
            net.s(0).view.on_car(spam(first, true), now);
            net.s(0).view.on_car(spam(second, false), now);
            net.s(0).view.on_car(spam(now / 1000.0, false), now);
            for ahead in [0.0, 100.0, 500.0, 60_000.0] {
                let pose = net.s(0).remote_pose(1, now + ahead).unwrap();
                for v in pose.position.iter().chain(&pose.velocity) {
                    assert!(
                        v.is_finite() && v.abs() < 1000.0,
                        "{first} {second}: {pose:?}"
                    );
                }
            }
        }
    }

    /// The start waits five times the largest one-way time: a racer's acks
    /// held back make its round trip any length, and held every racer at
    /// the line for minutes. A second is the most a clock's sample takes.
    #[test]
    fn a_racer_s_late_acks_do_not_put_the_start_off() {
        let mut lobby = lobby(2);
        lobby.games[0].racers = vec![0, 1];
        lobby.games[0].host_state = host_state::READY;
        lobby.poll(1000.0, &[Some(0.0), Some(60_000.0)]);
        let start = lobby.games[0].start_at.unwrap();
        assert!(start <= 1000.0 + 5000.0 + START_MARGIN_MS, "{start}");
    }

    /// A start the host's clock could not have meant is brought near.
    #[test]
    fn a_race_s_start_is_near() {
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Race", 2));
        let mut starts = Vec::new();
        for at_ms in [0, 4_000_000_000] {
            let now = net.now;
            net.s(1).view.events.clear();
            let state = host_state::RACING;
            net.s(1)
                .view
                .on_message(Message::SStateChange { state, at_ms }, now);
            for event in std::mem::take(&mut net.s(1).view.events) {
                if let SessionEvent::RaceStart { start_ms } = event {
                    starts.push(start_ms - now);
                }
            }
        }
        assert_eq!(starts.len(), 2);
        assert!(starts.iter().all(|s| s.abs() <= 30_000.0), "{starts:?}");
    }

    /// A server's room this game could not have made is not joined, nor its
    /// games listed.
    #[test]
    fn a_server_s_room_is_checked() {
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Race", 2));
        let good = net.s(1).view.room.clone().unwrap();
        let taken = |change: &dyn Fn(&mut RoomState)| {
            let mut view = View::new();
            let mut room = good.clone();
            change(&mut room);
            view.on_message(Message::GameRoom(Box::new(room)), 0.0);
            view.room.is_some()
        };
        assert!(taken(&|_| {}));
        assert!(!taken(&|r| r.settings.mode = 77));
        assert!(!taken(&|r| r.settings.laps = 255));
        let mut view = View::new();
        let row = |mode: u8| Listing {
            id: 1,
            settings: GameSettings {
                mode,
                ..good.settings.clone()
            },
            locked: false,
            started: false,
            players: 1,
        };
        view.on_message(Message::Games(vec![row(0), row(99)]), 0.0);
        assert_eq!(view.games, vec![row(0)]);
    }

    /// A carry spoiled on the card is no carry: its room out of the game's
    /// bounds, a car longer than a car goes, a host at port 0.
    #[test]
    fn a_spoiled_carry_is_none() {
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Race", 2));
        let carry = net.s(0).carry().unwrap();
        let reads = |change: &dyn Fn(&mut Carry)| {
            let mut carry = carry.clone();
            change(&mut carry);
            Carry::from_text(&carry.to_text()).is_some()
        };
        assert!(reads(&|_| {}));
        assert!(!reads(&|c| c.server.set_port(0)));
        assert!(!reads(&|c| c.room.settings.mode = 200));
        assert!(!reads(&|c| c.room.settings.laps = 0));
        assert!(!reads(&|c| c.room.you = 4));
        assert!(!reads(&|c| c.cars[0].0 = 9));
        // The car's length, past what one is sent in.
        let mut long = carry.clone();
        long.car = vec![b'a'; DESCRIPTION_MAX];
        let text = long.to_text();
        assert!(Carry::from_text(&text).is_some());
        let (at, len) = (
            text.find("a00f61616161").expect("the car's length"),
            format!(
                "{:02x}{:02x}",
                (DESCRIPTION_MAX + 1) & 0xFF,
                (DESCRIPTION_MAX + 1) >> 8
            ),
        );
        let longer = format!("{}{len}61{}", &text[..at], &text[at + 4..]);
        assert!(Carry::from_text(&longer).is_none());
    }

    /// What is typed to another player is between the two: the run log has
    /// that a line came, not the line.
    #[test]
    fn a_chat_line_stays_out_of_the_run_log() {
        let mut net = Net::new(FAST, 1, 5.0);
        net.gather(0, circuit("Race", 2));
        net.s(0).chat(Some(1), "meet me at the docks");
        net.run(200.0);
        assert!(net.heard(1, |e| matches!(e, SessionEvent::Chat { .. })));
        for i in 0..2 {
            let log = net.s(i).take_log().join("\n");
            assert!(log.contains("Chat"), "{log}");
            assert!(!log.contains("docks"), "{log}");
        }
    }
}
