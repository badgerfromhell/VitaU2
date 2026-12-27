//! The network's wire (item 203): the LAN finder's two datagrams, the game
//! datagram's header and its messages, read with a bounds-checked reader.
//!
//! The original speaks EA's DirtySock lobby (`server.dll`, TCP 9900) and its
//! own race packets (`0x5839A0`'s 18 messages, `0x581D00`'s bit packing);
//! the port does not speak that wire (`tools/research-net/REPORT.md`, "Not a
//! goal"). It keeps the original's numbers: discovery on UDP 9999
//! (`0x75025B`), the LAN server on 9900 (`.data 0x7FBE04`), the canon
//! message ids where a message is canon's, keepalive and the car channels'
//! rates. One UDP port carries a LAN server's lobby and every race in it
//! (`tools/research-lan/REPORT.md`, 2026-12-19), so a host forwards one port.
//!
//! A game datagram: `'NU2G' | proto u8 | flags u8 | key u32 | slot u8 | seq
//! u16 | ack u16 | ack bits u32` (19 bytes), then messages framed `id u8 |
//! length u16 | [reliable id u16, when id & 0x80] | body`. All
//! little-endian. A datagram that does not read cleanly is dropped whole and
//! counted, never a panic: the LAN server answers whoever types its address.
//!
//! CARSPAM is the original's own bits (`0x587830`, `0x5FCD60`): the header,
//! the four channels and their quantizers as `tools/research-lan/REPORT.md`
//! reads them, a car in 29 to 47 bytes. The games, the room and the race's
//! messages carry the original's ids where it has the message (CARDESCRIPTION,
//! SCORE, DRIVERFINISH, CSTATECHANGE, SSTATECHANGE, RESTARTLOAD) and the
//! game record's fields (`0x584860`); their layouts are ours.

/// The LAN finder's port, the original's advert module's (`0x75025B`).
pub const DISCOVERY_PORT: u16 = 9999;
/// A LAN server's one port: its lobby and every race in it. The original's
/// LAN lobby number (`.data 0x7FBE04`, 9900), on UDP here.
pub const SERVER_PORT: u16 = 9900;
/// The wire's version; a peer on another is refused. 2: the original's
/// CARSPAM and the games. 3: Outrun's leader and results.
pub const PROTO: u16 = 3;
/// The most a datagram carries (under every path's MTU).
pub const MAX_DATAGRAM: usize = 1200;
/// The most messages one datagram carries.
pub const MAX_MESSAGES: usize = 32;
/// A game datagram's header length.
pub const HEADER_LEN: usize = 19;
/// A server's name, as the original's list cuts it (`0x4F314A`).
pub const SERVER_NAME_LEN: usize = 12;
/// A player's name (the race object's `+0x30`, 15 and a terminator).
pub const PLAYER_NAME_LEN: usize = 16;
/// A chat line's field: the room's entry takes 160 characters (`0x4E4A30`
/// case 4, `0x555F80`'s 0xA0), and its terminator.
pub const CHAT_LEN: usize = 161;
/// A chat line's `to` for the whole room; any other is a slot's private line.
pub const CHAT_ROOM: u8 = 0xFF;
/// A finder's query is padded to this, past its answer's length, so the
/// answer never amplifies a forged source.
pub const QUERY_LEN: usize = 64;
/// A first CONNECT is padded to this, past CHALLENGE's and REFUSE's.
pub const CONNECT_LEN: usize = 96;

const GAME_MAGIC: &[u8; 4] = b"NU2G";
const FIND_MAGIC: &[u8; 4] = b"NU2D";
const RELIABLE: u8 = 0x80;
/// Padding: a frame of zeros, skipped (a first CONNECT's).
const PAD: u8 = 0x7E;

/// Bounds-checked little-endian reading: every read is `None` past the end.
pub struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        Reader { bytes, at: 0 }
    }

    /// The bytes read so far.
    pub fn at(&self) -> usize {
        self.at
    }
    pub fn take(&mut self, n: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(n)?;
        let out = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(out)
    }
    pub fn u8(&mut self) -> Option<u8> {
        Some(self.take(1)?[0])
    }
    pub fn i8(&mut self) -> Option<i8> {
        Some(self.u8()? as i8)
    }
    pub fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }
    pub fn i16(&mut self) -> Option<i16> {
        Some(self.u16()? as i16)
    }
    pub fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }
    pub fn i32(&mut self) -> Option<i32> {
        Some(self.u32()? as i32)
    }
    pub fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }
    pub fn f32(&mut self) -> Option<f32> {
        let value = f32::from_bits(self.u32()?);
        value.is_finite().then_some(value)
    }
    /// A fixed-length name: printable ASCII, NUL-padded, one NUL at the
    /// least; anything else is a bad datagram.
    pub fn name(&mut self, len: usize) -> Option<String> {
        let raw = self.take(len)?;
        let end = raw.iter().position(|&b| b == 0)?;
        if raw[end..].iter().any(|&b| b != 0)
            || !raw[..end].iter().all(|&b| (0x20..0x7F).contains(&b))
        {
            return None;
        }
        Some(String::from_utf8(raw[..end].to_vec()).ok()?)
    }
    pub fn remaining(&self) -> usize {
        self.bytes.len() - self.at
    }
    pub fn is_empty(&self) -> bool {
        self.remaining() == 0
    }
}

/// Little-endian writing into a growing buffer.
#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    pub fn new() -> Self {
        Writer::default()
    }
    pub fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }
    pub fn i8(&mut self, v: i8) {
        self.bytes.push(v as u8);
    }
    pub fn u16(&mut self, v: u16) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i16(&mut self, v: i16) {
        self.u16(v as u16);
    }
    pub fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn i32(&mut self, v: i32) {
        self.u32(v as u32);
    }
    pub fn u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }
    pub fn f32(&mut self, v: f32) {
        self.u32(if v.is_finite() { v } else { 0.0 }.to_bits());
    }
    /// A fixed-length name: printable ASCII kept, the rest `?`, cut to
    /// `len - 1` so a terminator always follows.
    pub fn name(&mut self, name: &str, len: usize) {
        let mut field = vec![0u8; len];
        for (slot, b) in field.iter_mut().take(len - 1).zip(name.bytes()) {
            *slot = if (0x20..0x7F).contains(&b) { b } else { b'?' };
        }
        self.bytes.extend_from_slice(&field);
    }
    pub fn pad_to(&mut self, len: usize) {
        if self.bytes.len() < len {
            self.bytes.resize(len, 0);
        }
    }
}

/// A name as the wire will carry it: printable ASCII, cut to `len - 1`.
pub fn wire_name(name: &str, len: usize) -> String {
    name.bytes()
        .take(len - 1)
        .map(|b| {
            if (0x20..0x7F).contains(&b) {
                b as char
            } else {
                '?'
            }
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The LAN finder (UDP 9999): a broadcast query and each server's advert.

#[derive(Clone, Debug, PartialEq)]
pub enum Find {
    /// Broadcast every 3 s while the server list is open (`0x4FB847`).
    Query { proto: u16, nonce: u32 },
    /// A LAN server's answer, sent to the query's source.
    Advert(Advert),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Advert {
    pub proto: u16,
    pub nonce: u32,
    pub build: u32,
    /// The server's game port (its one port).
    pub port: u16,
    /// Racers on the server, for the list's count (`scroll_racers_n`).
    pub players: u8,
    pub games: u8,
    pub name: String,
}

pub fn encode_find(find: &Find) -> Vec<u8> {
    let mut w = Writer::new();
    w.bytes.extend_from_slice(FIND_MAGIC);
    match find {
        Find::Query { proto, nonce } => {
            w.u8(1);
            w.u16(*proto);
            w.u32(*nonce);
            w.pad_to(QUERY_LEN);
        }
        Find::Advert(a) => {
            w.u8(2);
            w.u16(a.proto);
            w.u32(a.nonce);
            w.u32(a.build);
            w.u16(a.port);
            w.u8(a.players);
            w.u8(a.games);
            w.name(&a.name, SERVER_NAME_LEN + 1);
        }
    }
    w.bytes
}

pub fn decode_find(bytes: &[u8]) -> Option<Find> {
    let mut r = Reader::new(bytes);
    if r.take(4)? != FIND_MAGIC {
        return None;
    }
    match r.u8()? {
        1 if bytes.len() == QUERY_LEN => Some(Find::Query {
            proto: r.u16()?,
            nonce: r.u32()?,
        }),
        2 => {
            let advert = Advert {
                proto: r.u16()?,
                nonce: r.u32()?,
                build: r.u32()?,
                port: r.u16()?,
                players: r.u8()?,
                games: r.u8()?,
                name: r.name(SERVER_NAME_LEN + 1)?,
            };
            r.is_empty().then_some(Find::Advert(advert))
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The game datagram.

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct Header {
    /// The session key the server gave this link (0 before WELCOME).
    pub key: u32,
    /// The sender's slot (0xFF before WELCOME).
    pub slot: u8,
    pub seq: u16,
    /// The newest sequence received from the other side.
    pub ack: u16,
    /// Bit `i`: sequence `ack - 1 - i` received too.
    pub ack_bits: u32,
}

/// Why a server turned a connection away. The game shows the original's
/// own lines: "This game session is full.", "This game has already
/// started.", "Incorrect password entered.".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    Full = 1,
    Started = 2,
    Version = 3,
    Content = 4,
    Kicked = 5,
    Closed = 6,
    Busy = 7,
    Password = 8,
}

impl Refusal {
    fn from_u8(v: u8) -> Option<Self> {
        use Refusal::*;
        [
            Full, Started, Version, Content, Kicked, Closed, Busy, Password,
        ]
        .into_iter()
        .find(|r| *r as u8 == v)
    }
}

/// A joiner's opening (ours, 0x20): sent every 250 ms until answered; the
/// first carries no cookie and is padded to `CONNECT_LEN`.
#[derive(Clone, Debug, PartialEq)]
pub struct Connect {
    pub proto: u16,
    pub build: u32,
    /// The data's fingerprint (canon DATACRC's role): both sides race the
    /// same cook.
    pub content: u32,
    pub nonce: u32,
    pub cookie: u64,
    pub name: String,
}

/// A slot in the server's room.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    pub slot: u8,
    pub name: String,
}

/// The most racers in a game: six in URL (`0x4B3110`), the peer table's
/// five and the host (`0x8693C8`). A CARSPAM's driver number is one of them
/// (`m_driverNumberQuantizer`, `0x869088`, 0..5).
pub const MAX_SLOTS: usize = 6;
/// The most players a LAN server holds across its games (ours: the
/// original's server, `server.dll`, keeps its own count, not read).
pub const MAX_PEERS: usize = 16;
/// A game's name and its password on the wire (ours: the create-game rows'
/// lengths are not read).
pub const GAME_NAME_LEN: usize = 16;
pub const PASSWORD_LEN: usize = 16;
/// The most games a LAN server lists: `PC_OL_Lobby.fng`'s 15 rows (ours as
/// a cap).
pub const MAX_GAMES: usize = 15;
/// The last of a room's host states and phases (`net_session::host_state`,
/// `net_session::Phase`).
const HOST_STATE_MAX: u8 = 6;
const PHASE_MAX: u8 = 6;
/// A car's description: at most four fragments of 1000 bytes
/// (`tools/research-net`, Q5's caps).
pub const DESCRIPTION_FRAGMENT: usize = 1000;
pub const DESCRIPTION_FRAGMENTS: usize = 4;
pub const DESCRIPTION_MAX: usize = DESCRIPTION_FRAGMENT * DESCRIPTION_FRAGMENTS;

// ---------------------------------------------------------------------------
// Stage 0's car, kept for `net_test` and the tests: on the wire it travels
// as a canon CARSPAM (`CarBlock::to_spam`).

/// One car's state as stage 0 framed it: the pose, the drivetrain, the
/// looks and the progress. The wire carries it as the original's CARSPAM.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CarBlock {
    pub slot: u8,
    /// The host's race clock, ms.
    pub time_ms: u32,
    pub pose: Option<Pose>,
    pub drive: Option<Drive>,
    pub looks: Option<Looks>,
    pub progress: Option<Progress>,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Pose {
    pub position: [f32; 3],
    /// A unit quaternion (x, y, z, w).
    pub rotation: [f32; 4],
    pub velocity: [f32; 3],
    pub angular_velocity: [f32; 3],
    /// -1..1.
    pub steer: f32,
    /// 0..1.
    pub throttle: f32,
    pub brake: f32,
    /// Handbrake 1, nitrous 2, reverse 4, horn 8, airborne 16.
    pub bits: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Drive {
    pub rpm: u16,
    /// -1 reverse, 0 neutral, 1 first.
    pub gear: i8,
    pub clutch: u8,
    pub boost: u8,
    pub wheel_spin: [f32; 4],
    pub suspension: [u8; 4],
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Looks {
    pub lamps: u8,
    pub damage: [u8; 4],
    pub nitrous: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Progress {
    pub lap: u8,
    pub fraction: f32,
    pub distance: f32,
}

impl CarBlock {
    /// The original's CARSPAM for it, `real_time` the sender's clock (s):
    /// the pose's place, turn and nitrous bit in channel 0, its velocities
    /// and the gear in channel 1, the pedals, steering and rpm in channel 3
    /// when the drivetrain is there. Stage 0's lamps, damage, clutch, boost,
    /// wheel spin and progress have no place in it (the original sends
    /// none of them).
    pub fn to_spam(&self, real_time: f32) -> CarSpam {
        let pose = self.pose.unwrap_or(Pose {
            rotation: [0.0, 0.0, 0.0, 1.0],
            ..Pose::default()
        });
        CarSpam {
            sim_time: self.time_ms as f32 / 1000.0,
            driver: self.slot.min(MAX_SLOTS as u8 - 1),
            real_time,
            pose: Some(SpamPose {
                position: pose.position,
                rotation: pose.rotation,
                acceleration: [0.0; 3],
                nitrous: self
                    .looks
                    .map_or(0.0, |l| f32::from(l.nitrous) / 255.0 * Q_NITROUS.max),
                flags: if pose.bits & 2 != 0 {
                    flags::NITROUS
                } else {
                    0
                },
                drag_control: None,
            }),
            motion: Some(SpamMotion {
                velocity: pose.velocity,
                angular_velocity: pose.angular_velocity,
                gear: self
                    .drive
                    .map_or(1, |d| (i16::from(d.gear) + 1).clamp(0, 7) as u8),
            }),
            hydraulics: None,
            controls: self.drive.map(|d| SpamControls {
                steering: pose.steer,
                gas: pose.throttle,
                brake: pose.brake,
                handbrake: if pose.bits & 1 != 0 { 1.0 } else { 0.0 },
                rpm: f32::from(d.rpm),
            }),
        }
    }
}

// ---------------------------------------------------------------------------
// Bit packing: the original packs every message bit by bit (`0x581D00`).
// Its bit order is not read; these pack each byte from its low bit (ours).

#[derive(Default)]
pub struct BitWriter {
    pub bytes: Vec<u8>,
    bits: usize,
}

impl BitWriter {
    pub fn new() -> Self {
        BitWriter::default()
    }
    /// The low `bits` bits of `value`, low bit first.
    pub fn put(&mut self, value: u32, bits: u32) {
        for i in 0..bits {
            if self.bits % 8 == 0 {
                self.bytes.push(0);
            }
            if (value >> i) & 1 != 0 {
                *self.bytes.last_mut().unwrap() |= 1 << (self.bits % 8);
            }
            self.bits += 1;
        }
    }
    pub fn put_f32(&mut self, v: f32) {
        self.put(if v.is_finite() { v } else { 0.0 }.to_bits(), 32);
    }
    pub fn bits(&self) -> usize {
        self.bits
    }
}

pub struct BitReader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> BitReader<'a> {
    pub fn new(bytes: &'a [u8]) -> Self {
        BitReader { bytes, at: 0 }
    }
    /// Past `bits` already read.
    pub fn skip(&mut self, bits: usize) {
        self.at += bits;
    }
    pub fn get(&mut self, bits: u32) -> Option<u32> {
        if self.at + bits as usize > self.bytes.len() * 8 {
            return None;
        }
        let mut value = 0u32;
        for i in 0..bits {
            let bit = (self.bytes[self.at / 8] >> (self.at % 8)) & 1;
            value |= u32::from(bit) << i;
            self.at += 1;
        }
        Some(value)
    }
    /// A float; one that is not a number is a bad packet.
    pub fn get_f32(&mut self) -> Option<f32> {
        let v = f32::from_bits(self.get(32)?);
        v.is_finite().then_some(v)
    }
}

/// The original's quantizer (`0x5EFAC0`): a range cut in `2^bits - 1`
/// steps, a value clamped to it and rounded to the nearest step,
/// `q = trunc((clamp(v) - min) / step + 0.5)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quantizer {
    pub min: f32,
    pub max: f32,
    pub bits: u32,
}

impl Quantizer {
    pub const fn new(min: f32, max: f32, bits: u32) -> Self {
        Quantizer { min, max, bits }
    }
    pub fn step(&self) -> f32 {
        (self.max - self.min) / ((1u32 << self.bits) - 1) as f32
    }
    pub fn quantize(&self, v: f32) -> u32 {
        // A value that is not a number takes the middle (ours).
        let v = if v.is_nan() {
            0.5 * (self.min + self.max)
        } else {
            v.clamp(self.min, self.max)
        };
        (((v - self.min) / self.step() + 0.5) as u32).min((1u32 << self.bits) - 1)
    }
    pub fn value(&self, q: u32) -> f32 {
        self.min + q as f32 * self.step()
    }
    /// The original's sizing of a field (`0x5EFAC0`) from its range and
    /// tolerance (half a step): `n = trunc(range / (2 tol) + 0.5)`, the
    /// least `b` with `2^b >= n + 1`.
    pub fn bits_for(range: f32, tolerance: f32) -> u32 {
        let n = (range / (2.0 * tolerance) + 0.5) as u64;
        (0..32).find(|b| (1u64 << b) > n).unwrap_or(32)
    }
}

/// The CARSPAM fields' quantizers (`0x5EFAC0`'s table, read in
/// `tools/research-lan/REPORT.md`, "The CARSPAM serializer").
pub const Q_POSITION_XY: Quantizer = Quantizer::new(-16384.0, 16384.0, 21);
pub const Q_POSITION_Z: Quantizer = Quantizer::new(-2048.0, 2048.0, 18);
pub const Q_VELOCITY: Quantizer = Quantizer::new(-200.0, 200.0, 15);
pub const Q_QUATERNION: Quantizer = Quantizer::new(-1.0, 1.0, 7);
pub const Q_ACCELERATION: Quantizer = Quantizer::new(-100.0, 100.0, 14);
pub const Q_ANGULAR: Quantizer = Quantizer::new(-20.0, 20.0, 11);
pub const Q_CONTROL: Quantizer = Quantizer::new(0.0, 1.0, 4);
pub const Q_RPM: Quantizer = Quantizer::new(500.0, 10000.0, 6);
pub const Q_HYDRAULIC: Quantizer = Quantizer::new(0.0, 1.0, 3);
pub const Q_NITROUS: Quantizer = Quantizer::new(0.0, 18.0, 10);
/// The gear, an integer 0..7 (car `+0x434`: 0 reverse, 1 neutral, 2 first).
pub const GEAR_BITS: u32 = 3;
/// The driver number, an integer 0..5 (`0x869088`).
pub const DRIVER_BITS: u32 = 3;

// ---------------------------------------------------------------------------
// CARSPAM, the original's serializer (`0x587830`, the car's net object
// `0x5FCD60` / `0x5FD360`): an 83-bit header and four channels, each sent
// at its own rate (`0x583710`, `.data 0x7FBE68`).

/// CARSPAM's message id (`0x5839A0`).
pub const CARSPAM_ID: u8 = 0x02;
/// The channels' bits in the mask.
pub const CH_POSE: u8 = 1;
pub const CH_MOTION: u8 = 2;
pub const CH_HYDRAULICS: u8 = 4;
pub const CH_CONTROLS: u8 = 8;
/// Their rates, Hz: 20, 10, 5, 5 (`.data 0x7FBE68`). Channels 1 to 3 ride
/// only in a packet where channel 0 is due.
pub const CHANNEL_HZ: [f64; 4] = [20.0, 10.0, 5.0, 5.0];

/// Channel 0's five flags, in the order sent.
pub mod flags {
    /// Nitrous firing (`0x59FA30`).
    pub const NITROUS: u8 = 1;
    /// The reset's ghost timer running (car `+0x974`/`+0x978`, `0x5EBFA0`,
    /// 2.0 s at `0x7A55C0`).
    pub const GHOST: u8 = 2;
    /// Car `+0x38` not 0 (its meaning not read).
    pub const FLAG_38: u8 = 4;
    /// The body's `+0x124` above 0 (its meaning not read).
    pub const FLAG_124: u8 = 8;
    /// The body's collision flag (`+0x190`, COLLON at the start, `0x6097D0`).
    pub const COLLISION: u8 = 16;
}

/// The header: id 8, sim time 32, driver 3, real time 32, mask 8.
pub const SPAM_HEADER_BITS: usize = 83;
const POSE_BITS: usize = 21 + 21 + 18 + 4 * 7 + 3 * 14 + 10 + 5;
/// A drag's one more Control in channel 0 (`0x89E7D8` / `0x890108`).
const DRAG_BITS: usize = 4;
const MOTION_BITS: usize = 3 * 15 + 3 * 11 + 3;
const HYDRAULIC_BITS: usize = 4 * 3;
const CONTROL_BITS: usize = 32 + 3 * 4 + 6;

/// A CARSPAM's bytes, its id included, for a mask: 29 with channel 0, 39
/// with 0 and 1, 47 with all four (`tools/research-lan/REPORT.md`).
pub fn spam_len(mask: u8, drag: bool) -> usize {
    let mut bits = SPAM_HEADER_BITS;
    if mask & CH_POSE != 0 {
        bits += POSE_BITS + if drag { DRAG_BITS } else { 0 };
    }
    if mask & CH_MOTION != 0 {
        bits += MOTION_BITS;
    }
    if mask & CH_HYDRAULICS != 0 {
        bits += HYDRAULIC_BITS;
    }
    if mask & CH_CONTROLS != 0 {
        bits += CONTROL_BITS;
    }
    bits.div_ceil(8)
}

/// Channel 0, 20 Hz.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SpamPose {
    /// Car `+0x60/64/68`, world metres, z up.
    pub position: [f32; 3],
    /// The car's matrix as a quaternion (x, y, z, w; `0x43CBD0`).
    pub rotation: [f32; 4],
    /// The averaged force over the mass (`0x5EF640`, the body's `+0x168`),
    /// m/s/s.
    pub acceleration: [f32; 3],
    /// The bottle's nitrous, seconds (`0x592480`).
    pub nitrous: f32,
    /// [`flags`].
    pub flags: u8,
    /// A drag's one more Control, 0..1 (sent only in a drag).
    pub drag_control: Option<f32>,
}

/// Channel 1, 10 Hz.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SpamMotion {
    pub velocity: [f32; 3],
    /// Car `+0x110`, rad/s.
    pub angular_velocity: [f32; 3],
    /// Car `+0x434`: 0 reverse, 1 neutral, 2 first ... 7.
    pub gear: u8,
}

/// Channel 3, 5 Hz.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct SpamControls {
    /// The steering word (`+0x1E0`), sent raw: here the steering's -1..1 as
    /// a float's bits.
    pub steering: f32,
    /// `+0x20C`, `+0x214`, `+0x210`, 0..1.
    pub gas: f32,
    pub brake: f32,
    pub handbrake: f32,
    /// Car `+0x440`.
    pub rpm: f32,
}

/// One car's CARSPAM, decoded.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct CarSpam {
    /// The host's sim time at the sample, s (`0x86518C`).
    pub sim_time: f32,
    /// The race slot, 0..5.
    pub driver: u8,
    /// The sender's real time, s: the host echoes it back.
    pub real_time: f32,
    pub pose: Option<SpamPose>,
    pub motion: Option<SpamMotion>,
    /// Channel 2, 5 Hz: the hydraulics' input block (`+0x1FC..+0x208`).
    pub hydraulics: Option<[f32; 4]>,
    pub controls: Option<SpamControls>,
}

/// A CARSPAM's header, read without its channels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SpamHeader {
    pub sim_time: f32,
    pub driver: u8,
    pub real_time: f32,
    pub mask: u8,
}

impl CarSpam {
    /// The channels present; 1 to 3 only beside 0.
    pub fn mask(&self) -> u8 {
        if self.pose.is_none() {
            return 0;
        }
        CH_POSE
            | self.motion.map_or(0, |_| CH_MOTION)
            | self.hydraulics.map_or(0, |_| CH_HYDRAULICS)
            | self.controls.map_or(0, |_| CH_CONTROLS)
    }

    /// The original's bytes, the id first. `drag`: the race is a drag (one
    /// more Control in channel 0).
    pub fn encode(&self, drag: bool) -> Vec<u8> {
        let mask = self.mask();
        let mut w = BitWriter::new();
        w.put(u32::from(CARSPAM_ID), 8);
        w.put_f32(self.sim_time);
        w.put(u32::from(self.driver.min(MAX_SLOTS as u8 - 1)), DRIVER_BITS);
        w.put_f32(self.real_time);
        w.put(u32::from(mask), 8);
        if let Some(p) = &self.pose {
            w.put(Q_POSITION_XY.quantize(p.position[0]), Q_POSITION_XY.bits);
            w.put(Q_POSITION_XY.quantize(p.position[1]), Q_POSITION_XY.bits);
            w.put(Q_POSITION_Z.quantize(p.position[2]), Q_POSITION_Z.bits);
            // One hemisphere, so a turn always quantises the same (ours).
            let sign = if p.rotation[3] < 0.0 { -1.0 } else { 1.0 };
            for v in p.rotation {
                w.put(Q_QUATERNION.quantize(v * sign), Q_QUATERNION.bits);
            }
            for v in p.acceleration {
                w.put(Q_ACCELERATION.quantize(v), Q_ACCELERATION.bits);
            }
            w.put(Q_NITROUS.quantize(p.nitrous), Q_NITROUS.bits);
            w.put(u32::from(p.flags & 0x1F), 5);
            if drag {
                w.put(
                    Q_CONTROL.quantize(p.drag_control.unwrap_or(0.0)),
                    Q_CONTROL.bits,
                );
            }
        }
        if let (Some(m), true) = (&self.motion, mask & CH_MOTION != 0) {
            for v in m.velocity {
                w.put(Q_VELOCITY.quantize(v), Q_VELOCITY.bits);
            }
            for v in m.angular_velocity {
                w.put(Q_ANGULAR.quantize(v), Q_ANGULAR.bits);
            }
            w.put(u32::from(m.gear.min(7)), GEAR_BITS);
        }
        if let (Some(h), true) = (&self.hydraulics, mask & CH_HYDRAULICS != 0) {
            for v in h {
                w.put(Q_HYDRAULIC.quantize(*v), Q_HYDRAULIC.bits);
            }
        }
        if let (Some(c), true) = (&self.controls, mask & CH_CONTROLS != 0) {
            w.put_f32(c.steering);
            w.put(Q_CONTROL.quantize(c.gas), Q_CONTROL.bits);
            w.put(Q_CONTROL.quantize(c.brake), Q_CONTROL.bits);
            w.put(Q_CONTROL.quantize(c.handbrake), Q_CONTROL.bits);
            w.put(Q_RPM.quantize(c.rpm), Q_RPM.bits);
        }
        w.bytes
    }

    /// The header alone: the id, finite times, a driver 0..5 and a mask of
    /// the four channels with channel 0 in it.
    pub fn peek(bytes: &[u8]) -> Option<SpamHeader> {
        let mut r = BitReader::new(bytes);
        if r.get(8)? != u32::from(CARSPAM_ID) {
            return None;
        }
        let sim_time = r.get_f32()?;
        let driver = r.get(DRIVER_BITS)? as u8;
        let real_time = r.get_f32()?;
        let mask = r.get(8)? as u8;
        if driver as usize >= MAX_SLOTS || mask & !0x0F != 0 || mask & CH_POSE == 0 {
            return None;
        }
        Some(SpamHeader {
            sim_time,
            driver,
            real_time,
            mask,
        })
    }

    /// The original's bytes back, the race's `drag` known; `None` when they
    /// are not one CARSPAM of that race's length.
    pub fn decode(bytes: &[u8], drag: bool) -> Option<CarSpam> {
        let header = Self::peek(bytes)?;
        if bytes.len() != spam_len(header.mask, drag) {
            return None;
        }
        let mut r = BitReader::new(bytes);
        r.skip(SPAM_HEADER_BITS);
        let mut spam = CarSpam {
            sim_time: header.sim_time,
            driver: header.driver,
            real_time: header.real_time,
            ..CarSpam::default()
        };
        let q = |r: &mut BitReader, q: Quantizer| Some(q.value(r.get(q.bits)?));
        let position = [
            q(&mut r, Q_POSITION_XY)?,
            q(&mut r, Q_POSITION_XY)?,
            q(&mut r, Q_POSITION_Z)?,
        ];
        let mut rotation = [0.0f32; 4];
        for v in &mut rotation {
            *v = q(&mut r, Q_QUATERNION)?;
        }
        let length = rotation.iter().map(|v| v * v).sum::<f32>().sqrt();
        if length < 0.5 {
            return None;
        }
        let rotation = rotation.map(|v| v / length);
        let mut acceleration = [0.0f32; 3];
        for v in &mut acceleration {
            *v = q(&mut r, Q_ACCELERATION)?;
        }
        let nitrous = q(&mut r, Q_NITROUS)?;
        let flag_bits = r.get(5)? as u8;
        let drag_control = if drag {
            Some(q(&mut r, Q_CONTROL)?)
        } else {
            None
        };
        spam.pose = Some(SpamPose {
            position,
            rotation,
            acceleration,
            nitrous,
            flags: flag_bits,
            drag_control,
        });
        if header.mask & CH_MOTION != 0 {
            let mut velocity = [0.0f32; 3];
            for v in &mut velocity {
                *v = q(&mut r, Q_VELOCITY)?;
            }
            let mut angular_velocity = [0.0f32; 3];
            for v in &mut angular_velocity {
                *v = q(&mut r, Q_ANGULAR)?;
            }
            spam.motion = Some(SpamMotion {
                velocity,
                angular_velocity,
                gear: r.get(GEAR_BITS)? as u8,
            });
        }
        if header.mask & CH_HYDRAULICS != 0 {
            let mut h = [0.0f32; 4];
            for v in &mut h {
                *v = q(&mut r, Q_HYDRAULIC)?;
            }
            spam.hydraulics = Some(h);
        }
        if header.mask & CH_CONTROLS != 0 {
            spam.controls = Some(SpamControls {
                steering: r.get_f32()?.clamp(-1.0, 1.0),
                gas: q(&mut r, Q_CONTROL)?,
                brake: q(&mut r, Q_CONTROL)?,
                handbrake: q(&mut r, Q_CONTROL)?,
                rpm: q(&mut r, Q_RPM)?,
            });
        }
        Some(spam)
    }
}

/// A CARSPAM as it travels: the original's bytes, its header checked and
/// its length one of the two a mask can have (with and without the drag's
/// Control), so the hub relays it unread, as `0x5895C0` forwards the same
/// packet.
#[derive(Clone, Debug, PartialEq)]
pub struct RawSpam(Vec<u8>);

impl RawSpam {
    pub fn new(bytes: Vec<u8>) -> Option<RawSpam> {
        let header = CarSpam::peek(&bytes)?;
        (bytes.len() == spam_len(header.mask, false) || bytes.len() == spam_len(header.mask, true))
            .then_some(RawSpam(bytes))
    }
    /// `spam` encoded; `None` when it has no channel 0.
    pub fn encode(spam: &CarSpam, drag: bool) -> Option<RawSpam> {
        RawSpam::new(spam.encode(drag))
    }
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
    pub fn header(&self) -> SpamHeader {
        CarSpam::peek(&self.0).expect("a RawSpam's header was checked")
    }
    pub fn decode(&self, drag: bool) -> Option<CarSpam> {
        CarSpam::decode(&self.0, drag)
    }
}

// ---------------------------------------------------------------------------
// The games in a LAN server (ours, standing for EA's lobby, `server.dll`).

/// A game record (`0x584860`: GAMENAME, GAMEMODE, MAXPLYS, COLLON, CCLASS,
/// RBRKR, NUMLAPS, PASSWORD, OTRPTS, OTRTIME, TRKHASH, TRKDIR; RANKED has
/// no place on a LAN).
#[derive(Clone, Debug, PartialEq, Default)]
pub struct GameSettings {
    pub name: String,
    /// 0 Circuit, 1 Sprint, 2 Drag, 3 Drift, 4 URL, 8 Outrun, 10 Street X.
    pub mode: u8,
    /// 2 to 4; 6 in URL; 3 on drag track 4402 (`0x4B3110`).
    pub max_players: u8,
    /// COLLON (`0x85009A`): car against car on or off.
    pub collisions: bool,
    /// CCLASS (`0x85008C`): 0 None, else Evenly Matched, one past the
    /// host's car's class (1 to 4; ours, the original's search flags name
    /// the class); stored, shown and filtered, no race effect.
    pub class: u8,
    /// RBRKR (`0x850099`): the style points' nitrous refill.
    pub race_breaker: bool,
    pub laps: u8,
    /// Empty: none.
    pub password: String,
    /// OTRPTS: the index into 10, 20, 30, 40, 50, 100, Unlimited
    /// (`.rdata 0x78DA98`).
    pub outrun_points: u8,
    /// OTRTIME: the index into none, 2, 5, 8, 10 minutes (`0x78DAA0`).
    pub outrun_time: u8,
    /// The track's number (Quick Race's; 4402 a drag strip).
    pub track: u32,
    /// TRKDIR: the track run backwards.
    pub reverse: bool,
}

/// A game in the lobby's list.
#[derive(Clone, Debug, PartialEq)]
pub struct Listing {
    pub id: u16,
    /// Its settings, the password left out.
    pub settings: GameSettings,
    /// A password asked (the record's `+0x114` flag `0x10000`).
    pub locked: bool,
    /// Its session begun: joins are refused.
    pub started: bool,
    pub players: u8,
}

/// One player in a game's room.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomMember {
    /// The race slot, the driver number; the host's is 0.
    pub slot: u8,
    pub name: String,
    pub ready: bool,
    /// The player's own session state (CSTATECHANGE): 0 in the room, 3
    /// loading, 6 loaded and ready, 7 the start known.
    pub state: u8,
    /// The round trip to the server, ms; 0 for the server's own player.
    pub ping_ms: u16,
    /// Its car's description is in.
    pub car: bool,
}

/// One row of a race's results.
#[derive(Clone, Debug, PartialEq)]
pub struct ResultRow {
    pub slot: u8,
    pub name: String,
    /// 0 none yet, 1 finished, 0xB not finished, 0xC disconnected
    /// (`0x6090F0`).
    pub result: u8,
    pub race_ms: u32,
    pub best_lap_ms: u32,
    pub points: i32,
    /// The order the results came in, from 1.
    pub order: u8,
}

/// A game's room as the server holds it, sent to each member.
#[derive(Clone, Debug, PartialEq)]
pub struct RoomState {
    pub id: u16,
    /// The password left out.
    pub settings: GameSettings,
    pub locked: bool,
    /// The intro's seed (`0x89D00C`, written from the game record at
    /// `0x4D27EC`); ours, the server's.
    pub seed: u32,
    /// The receiver's own slot.
    pub you: u8,
    /// The host's session state, the original's numbers (1 to 6; 0 the
    /// room, ours).
    pub host_state: u8,
    /// `net_session::Phase` as a number.
    pub phase: u8,
    /// When the room's countdown began, host ms.
    pub countdown_ms: Option<u32>,
    /// The race's start, host ms (SSTATECHANGE(6)).
    pub start_ms: Option<u32>,
    /// The start's deadline or the next race's, host ms.
    pub deadline_ms: Option<u32>,
    pub members: Vec<RoomMember>,
    pub results: Vec<ResultRow>,
    /// An outrun's leader, its slot (`lan_outrun`); the last one's winner
    /// until the next starts, `NO_LEADER` in any other race.
    pub leader: u8,
}

/// [`RoomState::leader`] with none.
pub const NO_LEADER: u8 = 0xFF;

/// What the server tells a player about its game.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    /// "This game session is full."
    Full = 1,
    /// "This game has already started."
    Started = 2,
    /// "Incorrect password entered."
    Password = 3,
    /// The game is gone (ours).
    NoGame = 4,
    /// The host kicked this player (`0x58AC50`).
    Kicked = 5,
    /// The game's host left: in the room OL_HOST_QUIT_MESS, in a race "The
    /// connection has been lost" (`0x6099C0`).
    HostQuit = 6,
    /// The start's 15 s passed (OL_MSG_GAMEROOM_CANNOT_START_GAME_HOST /
    /// _CLIENT).
    CannotStart = 7,
    /// The countdown stopped (OL_INSUFFICIENT_PLAYERS_REMAIN).
    InsufficientPlayers = 8,
    /// Nobody else left before the race (OL_NOT_ENOUGH_PLAYERS).
    NotEnoughPlayers = 9,
    /// "%s disconnected" (`0x4EC4A0`), the slot and name with it.
    Disconnected = 10,
    /// "The host has requested to restart the race".
    RestartRequested = 11,
    /// A game not made: its settings out of range, or the server's games
    /// all taken (ours).
    Invalid = 12,
}

impl Notice {
    fn from_u8(v: u8) -> Option<Self> {
        use Notice::*;
        [
            Full,
            Started,
            Password,
            NoGame,
            Kicked,
            HostQuit,
            CannotStart,
            InsufficientPlayers,
            NotEnoughPlayers,
            Disconnected,
            RestartRequested,
            Invalid,
        ]
        .into_iter()
        .find(|n| *n as u8 == v)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    /// 0x00, canon WELCOME: the server's answer to a valid CONNECT.
    Welcome {
        nonce: u32,
        key: u32,
        slot: u8,
        host_ms: u32,
        name: String,
    },
    /// 0x01, canon CARDESCRIPTION: a player's car as text (the save's car
    /// lines), in fragments; the server relays it to the game.
    CarDescription {
        slot: u8,
        fragment: u8,
        fragments: u8,
        bytes: Vec<u8>,
    },
    /// 0x02, canon CARSPAM: one car's state, the original's bits; the
    /// server relays a joiner's to the others (`0x5895C0`).
    CarSpam(RawSpam),
    /// 0x03, canon CLOCKSYNC's id: a joiner's time out, the host's back
    /// (ours: the original's carries the host's real time back so the host
    /// learns the one-way time, which the link's round trip gives here).
    ClockSync {
        client_ms: u32,
        host_ms: u32,
    },
    /// 0x04, canon CARSPAMCLOCKSYNC: the host's answer to each CARSPAM
    /// (`0x588220`): the sender's real time echoed and the host's times (s).
    /// The original adds the host's own car; here it rides beside it in the
    /// same datagram.
    CarSpamClockSync {
        echo: f32,
        host_sim: f32,
        host_real: f32,
    },
    /// 0x05, canon SCORE: a racer's progress and points (ours: its fields).
    Score {
        slot: u8,
        lap: u8,
        distance: f32,
        points: i32,
    },
    /// 0x07, canon DRIVERFINISH: a racer's result.
    DriverFinish {
        slot: u8,
        result: u8,
        race_ms: u32,
        best_lap_ms: u32,
        points: i32,
    },
    /// 0x08, canon KEEPALIVE, every second (`0x589550`).
    KeepAlive,
    /// 0x09, canon CLIENTQUIT.
    ClientQuit {
        reason: u8,
    },
    /// 0x0A, canon SERVERQUIT.
    ServerQuit {
        reason: u8,
    },
    /// 0x0B, canon CLIENTLEFT.
    ClientLeft {
        slot: u8,
        reason: u8,
    },
    /// 0x0C, canon CSTATECHANGE: a player's own state.
    CStateChange {
        state: u8,
    },
    /// 0x0D, canon SSTATECHANGE: the host's state, and its time (host ms;
    /// the start's in 6, the next race's in 2).
    SStateChange {
        state: u8,
        at_ms: u32,
    },
    /// 0x11, canon RESTARTLOAD: the host's Restart (`0x5FE500`).
    RestartLoad {
        at_ms: u32,
    },
    /// 0x0F, canon GETAWAYLEADER: the host's judge has this slot lead the
    /// outrun, `at_ms` into the race.
    OutrunLeads {
        slot: u8,
        at_ms: u32,
    },
    /// 0x10, canon GETAWAYLOST: ... has this slot lose it.
    OutrunLost {
        slot: u8,
        at_ms: u32,
    },
    Connect(Connect),
    /// 0x21: the server's no, with what it runs.
    Refuse {
        nonce: u32,
        reason: Refusal,
        build: u32,
        content: u32,
    },
    /// 0x22: who is on the server.
    Room(Vec<Member>),
    /// 0x23: a joiner's Ready or Cancel Ready.
    Ready {
        ready: bool,
    },
    /// 0x24: Create Game.
    CreateGame(GameSettings),
    /// 0x25: the host's kick.
    Kick {
        slot: u8,
    },
    /// 0x26: the host's Start Race.
    StartRace,
    /// 0x27: Join Game.
    JoinGame {
        id: u16,
        password: String,
    },
    /// 0x2D (ours): back into a game's race after the runtime started
    /// itself again for the race's load (`boot_request`): the game, the
    /// slot held and its token (the carry's). The original keeps one
    /// process through the load and has no such message.
    Rejoin {
        id: u16,
        slot: u8,
        token: u32,
    },
    /// 0x28: the server's stateless check that the joiner owns its address:
    /// the CONNECT is repeated with this cookie.
    Challenge {
        nonce: u32,
        cookie: u64,
    },
    /// 0x29: leaving the game for the lobby.
    LeaveGame,
    /// 0x2A: the lobby's list.
    Games(Vec<Listing>),
    /// 0x2B: the game's room.
    GameRoom(Box<RoomState>),
    /// 0x2C: a notice about the game; `slot` and `name` for Disconnected.
    GameNotice {
        notice: Notice,
        slot: u8,
        name: String,
    },
    /// 0x2E (ours): a chat line to the game's room, or to one slot's
    /// player (Send Private Message). The original's chat is the online
    /// service's ("chat" and "priv" messages, `0x5928..`); here the LAN
    /// server relays it.
    Chat {
        to: u8,
        text: String,
    },
    /// 0x2F (ours): a chat line relayed to the room: the sender's slot and
    /// name, `to` [`CHAT_ROOM`] or the private line's slot.
    ChatLine {
        from: u8,
        to: u8,
        name: String,
        text: String,
    },
}

fn opt_ms(w: &mut Writer, v: Option<u32>) {
    w.u32(v.unwrap_or(u32::MAX));
}

fn read_opt_ms(r: &mut Reader) -> Option<Option<u32>> {
    let v = r.u32()?;
    Some((v != u32::MAX).then_some(v))
}

/// Whether each slot is under `most` and named once.
fn distinct(slots: impl Iterator<Item = u8>, most: usize) -> bool {
    let mut seen = 0u32;
    for slot in slots {
        if usize::from(slot) >= most || seen & (1 << slot) != 0 {
            return false;
        }
        seen |= 1 << slot;
    }
    true
}

fn bool8(r: &mut Reader) -> Option<bool> {
    match r.u8()? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

fn write_settings(w: &mut Writer, s: &GameSettings, password: bool) {
    w.name(&s.name, GAME_NAME_LEN);
    w.u8(s.mode);
    w.u8(s.max_players);
    w.u8(u8::from(s.collisions));
    w.u8(s.class);
    w.u8(u8::from(s.race_breaker));
    w.u8(s.laps);
    w.u8(s.outrun_points);
    w.u8(s.outrun_time);
    w.u32(s.track);
    w.u8(u8::from(s.reverse));
    if password {
        w.name(&s.password, PASSWORD_LEN);
    }
}

fn read_settings(r: &mut Reader, password: bool) -> Option<GameSettings> {
    Some(GameSettings {
        name: r.name(GAME_NAME_LEN)?,
        mode: r.u8()?,
        max_players: r.u8()?,
        collisions: bool8(r)?,
        class: r.u8()?,
        race_breaker: bool8(r)?,
        laps: r.u8()?,
        outrun_points: r.u8()?,
        outrun_time: r.u8()?,
        track: r.u32()?,
        reverse: bool8(r)?,
        password: if password {
            r.name(PASSWORD_LEN)?
        } else {
            String::new()
        },
    })
}

impl Message {
    pub fn id(&self) -> u8 {
        match self {
            Message::Welcome { .. } => 0x00,
            Message::CarDescription { .. } => 0x01,
            Message::CarSpam(_) => 0x02,
            Message::ClockSync { .. } => 0x03,
            Message::CarSpamClockSync { .. } => 0x04,
            Message::Score { .. } => 0x05,
            Message::DriverFinish { .. } => 0x07,
            Message::KeepAlive => 0x08,
            Message::ClientQuit { .. } => 0x09,
            Message::ServerQuit { .. } => 0x0A,
            Message::ClientLeft { .. } => 0x0B,
            Message::CStateChange { .. } => 0x0C,
            Message::SStateChange { .. } => 0x0D,
            Message::RestartLoad { .. } => 0x11,
            Message::OutrunLeads { .. } => 0x0F,
            Message::OutrunLost { .. } => 0x10,
            Message::Connect(_) => 0x20,
            Message::Refuse { .. } => 0x21,
            Message::Room(_) => 0x22,
            Message::Ready { .. } => 0x23,
            Message::CreateGame(_) => 0x24,
            Message::Kick { .. } => 0x25,
            Message::StartRace => 0x26,
            Message::JoinGame { .. } => 0x27,
            Message::Challenge { .. } => 0x28,
            Message::LeaveGame => 0x29,
            Message::Games(_) => 0x2A,
            Message::GameRoom(_) => 0x2B,
            Message::GameNotice { .. } => 0x2C,
            Message::Rejoin { .. } => 0x2D,
            Message::Chat { .. } => 0x2E,
            Message::ChatLine { .. } => 0x2F,
        }
    }

    fn body(&self, w: &mut Writer) {
        match self {
            Message::Welcome {
                nonce,
                key,
                slot,
                host_ms,
                name,
            } => {
                w.u32(*nonce);
                w.u32(*key);
                w.u8(*slot);
                w.u32(*host_ms);
                w.name(name, SERVER_NAME_LEN + 1);
            }
            Message::CarDescription {
                slot,
                fragment,
                fragments,
                bytes,
            } => {
                w.u8(*slot);
                w.u8(*fragment);
                w.u8(*fragments);
                w.bytes
                    .extend_from_slice(&bytes[..bytes.len().min(DESCRIPTION_FRAGMENT)]);
            }
            // The id is the frame's; the body the rest of the original's.
            Message::CarSpam(spam) => w.bytes.extend_from_slice(&spam.bytes()[1..]),
            Message::ClockSync { client_ms, host_ms } => {
                w.u32(*client_ms);
                w.u32(*host_ms);
            }
            Message::CarSpamClockSync {
                echo,
                host_sim,
                host_real,
            } => {
                w.f32(*echo);
                w.f32(*host_sim);
                w.f32(*host_real);
            }
            Message::Score {
                slot,
                lap,
                distance,
                points,
            } => {
                w.u8(*slot);
                w.u8(*lap);
                w.f32(*distance);
                w.i32(*points);
            }
            Message::DriverFinish {
                slot,
                result,
                race_ms,
                best_lap_ms,
                points,
            } => {
                w.u8(*slot);
                w.u8(*result);
                w.u32(*race_ms);
                w.u32(*best_lap_ms);
                w.i32(*points);
            }
            Message::KeepAlive | Message::StartRace | Message::LeaveGame => {}
            Message::ClientQuit { reason } | Message::ServerQuit { reason } => w.u8(*reason),
            Message::ClientLeft { slot, reason } => {
                w.u8(*slot);
                w.u8(*reason);
            }
            Message::CStateChange { state } => w.u8(*state),
            Message::SStateChange { state, at_ms } => {
                w.u8(*state);
                w.u32(*at_ms);
            }
            Message::RestartLoad { at_ms } => w.u32(*at_ms),
            Message::OutrunLeads { slot, at_ms } | Message::OutrunLost { slot, at_ms } => {
                w.u8(*slot);
                w.u32(*at_ms);
            }
            Message::Connect(c) => {
                w.u16(c.proto);
                w.u32(c.build);
                w.u32(c.content);
                w.u32(c.nonce);
                w.u64(c.cookie);
                w.name(&c.name, PLAYER_NAME_LEN);
            }
            Message::Refuse {
                nonce,
                reason,
                build,
                content,
            } => {
                w.u32(*nonce);
                w.u8(*reason as u8);
                w.u32(*build);
                w.u32(*content);
            }
            Message::Room(members) => {
                w.u8(members.len() as u8);
                for m in members {
                    w.u8(m.slot);
                    w.name(&m.name, PLAYER_NAME_LEN);
                }
            }
            Message::Ready { ready } => w.u8(u8::from(*ready)),
            Message::CreateGame(settings) => write_settings(w, settings, true),
            Message::Kick { slot } => w.u8(*slot),
            Message::JoinGame { id, password } => {
                w.u16(*id);
                w.name(password, PASSWORD_LEN);
            }
            Message::Challenge { nonce, cookie } => {
                w.u32(*nonce);
                w.u64(*cookie);
            }
            Message::Games(games) => {
                w.u8(games.len() as u8);
                for g in games {
                    w.u16(g.id);
                    write_settings(w, &g.settings, false);
                    w.u8(u8::from(g.locked));
                    w.u8(u8::from(g.started));
                    w.u8(g.players);
                }
            }
            Message::GameRoom(room) => {
                w.u16(room.id);
                write_settings(w, &room.settings, false);
                w.u8(u8::from(room.locked));
                w.u32(room.seed);
                w.u8(room.you);
                w.u8(room.host_state);
                w.u8(room.phase);
                opt_ms(w, room.countdown_ms);
                opt_ms(w, room.start_ms);
                opt_ms(w, room.deadline_ms);
                w.u8(room.members.len() as u8);
                for m in &room.members {
                    w.u8(m.slot);
                    w.name(&m.name, PLAYER_NAME_LEN);
                    w.u8(u8::from(m.ready));
                    w.u8(m.state);
                    w.u16(m.ping_ms);
                    w.u8(u8::from(m.car));
                }
                w.u8(room.results.len() as u8);
                for row in &room.results {
                    w.u8(row.slot);
                    w.name(&row.name, PLAYER_NAME_LEN);
                    w.u8(row.result);
                    w.u32(row.race_ms);
                    w.u32(row.best_lap_ms);
                    w.i32(row.points);
                    w.u8(row.order);
                }
                w.u8(room.leader);
            }
            Message::GameNotice { notice, slot, name } => {
                w.u8(*notice as u8);
                w.u8(*slot);
                w.name(name, PLAYER_NAME_LEN);
            }
            Message::Rejoin { id, slot, token } => {
                w.u16(*id);
                w.u8(*slot);
                w.u32(*token);
            }
            Message::Chat { to, text } => {
                w.u8(*to);
                w.name(text, CHAT_LEN);
            }
            Message::ChatLine {
                from,
                to,
                name,
                text,
            } => {
                w.u8(*from);
                w.u8(*to);
                w.name(name, PLAYER_NAME_LEN);
                w.name(text, CHAT_LEN);
            }
        }
    }

    fn read(id: u8, r: &mut Reader) -> Option<Message> {
        let message = match id {
            0x00 => Message::Welcome {
                nonce: r.u32()?,
                key: r.u32()?,
                slot: r.u8()?,
                host_ms: r.u32()?,
                name: r.name(SERVER_NAME_LEN + 1)?,
            },
            0x01 => {
                let slot = r.u8()?;
                let fragment = r.u8()?;
                let fragments = r.u8()?;
                let bytes = r.take(r.remaining())?.to_vec();
                if fragments == 0
                    || fragments as usize > DESCRIPTION_FRAGMENTS
                    || fragment >= fragments
                    || bytes.len() > DESCRIPTION_FRAGMENT
                {
                    return None;
                }
                Message::CarDescription {
                    slot,
                    fragment,
                    fragments,
                    bytes,
                }
            }
            0x02 => {
                let mut bytes = vec![CARSPAM_ID];
                bytes.extend_from_slice(r.take(r.remaining())?);
                Message::CarSpam(RawSpam::new(bytes)?)
            }
            0x03 => Message::ClockSync {
                client_ms: r.u32()?,
                host_ms: r.u32()?,
            },
            0x04 => Message::CarSpamClockSync {
                echo: r.f32()?,
                host_sim: r.f32()?,
                host_real: r.f32()?,
            },
            0x05 => Message::Score {
                slot: r.u8()?,
                lap: r.u8()?,
                distance: r.f32()?,
                points: r.i32()?,
            },
            0x07 => Message::DriverFinish {
                slot: r.u8()?,
                result: r.u8()?,
                race_ms: r.u32()?,
                best_lap_ms: r.u32()?,
                points: r.i32()?,
            },
            0x08 => Message::KeepAlive,
            0x09 => Message::ClientQuit { reason: r.u8()? },
            0x0A => Message::ServerQuit { reason: r.u8()? },
            0x0B => Message::ClientLeft {
                slot: r.u8()?,
                reason: r.u8()?,
            },
            0x0C => Message::CStateChange { state: r.u8()? },
            0x0D => Message::SStateChange {
                state: r.u8().filter(|&state| state <= HOST_STATE_MAX)?,
                at_ms: r.u32()?,
            },
            0x11 => Message::RestartLoad { at_ms: r.u32()? },
            0x0F => Message::OutrunLeads {
                slot: r.u8()?,
                at_ms: r.u32()?,
            },
            0x10 => Message::OutrunLost {
                slot: r.u8()?,
                at_ms: r.u32()?,
            },
            0x20 => Message::Connect(Connect {
                proto: r.u16()?,
                build: r.u32()?,
                content: r.u32()?,
                nonce: r.u32()?,
                cookie: r.u64()?,
                name: r.name(PLAYER_NAME_LEN)?,
            }),
            0x21 => Message::Refuse {
                nonce: r.u32()?,
                reason: Refusal::from_u8(r.u8()?)?,
                build: r.u32()?,
                content: r.u32()?,
            },
            0x22 => {
                let count = r.u8()? as usize;
                if count > MAX_PEERS {
                    return None;
                }
                let mut members = Vec::with_capacity(count);
                for _ in 0..count {
                    members.push(Member {
                        slot: r.u8()?,
                        name: r.name(PLAYER_NAME_LEN)?,
                    });
                }
                if !distinct(members.iter().map(|m| m.slot), MAX_PEERS) {
                    return None;
                }
                Message::Room(members)
            }
            0x23 => Message::Ready { ready: bool8(r)? },
            0x24 => Message::CreateGame(read_settings(r, true)?),
            0x25 => Message::Kick { slot: r.u8()? },
            0x26 => Message::StartRace,
            0x27 => Message::JoinGame {
                id: r.u16()?,
                password: r.name(PASSWORD_LEN)?,
            },
            0x28 => Message::Challenge {
                nonce: r.u32()?,
                cookie: r.u64()?,
            },
            0x29 => Message::LeaveGame,
            0x2A => {
                let count = r.u8()? as usize;
                if count > MAX_GAMES {
                    return None;
                }
                let mut games = Vec::with_capacity(count);
                for _ in 0..count {
                    games.push(Listing {
                        id: r.u16()?,
                        settings: read_settings(r, false)?,
                        locked: bool8(r)?,
                        started: bool8(r)?,
                        players: r.u8()?,
                    });
                }
                Message::Games(games)
            }
            0x2B => {
                let id = r.u16()?;
                let settings = read_settings(r, false)?;
                let locked = bool8(r)?;
                let seed = r.u32()?;
                let you = r.u8()?;
                let host_state = r.u8()?;
                let phase = r.u8()?;
                let countdown_ms = read_opt_ms(r)?;
                let start_ms = read_opt_ms(r)?;
                let deadline_ms = read_opt_ms(r)?;
                let count = r.u8()? as usize;
                if count > MAX_SLOTS {
                    return None;
                }
                let mut members = Vec::with_capacity(count);
                for _ in 0..count {
                    members.push(RoomMember {
                        slot: r.u8()?,
                        name: r.name(PLAYER_NAME_LEN)?,
                        ready: bool8(r)?,
                        state: r.u8()?,
                        ping_ms: r.u16()?,
                        car: bool8(r)?,
                    });
                }
                let count = r.u8()? as usize;
                if count > MAX_SLOTS {
                    return None;
                }
                let mut results = Vec::with_capacity(count);
                for _ in 0..count {
                    results.push(ResultRow {
                        slot: r.u8()?,
                        name: r.name(PLAYER_NAME_LEN)?,
                        result: r.u8()?,
                        race_ms: r.u32()?,
                        best_lap_ms: r.u32()?,
                        points: r.i32()?,
                        order: r.u8()?,
                    });
                }
                // Its readers index by slot: each a slot of the six, held
                // once, the reader's among them, in a state there is.
                if !distinct(members.iter().map(|m| m.slot), MAX_SLOTS)
                    || !distinct(results.iter().map(|r| r.slot), MAX_SLOTS)
                    || !members.iter().any(|m| m.slot == you)
                    || host_state > HOST_STATE_MAX
                    || phase > PHASE_MAX
                {
                    return None;
                }
                let leader = r
                    .u8()
                    .filter(|&l| l == NO_LEADER || usize::from(l) < MAX_SLOTS)?;
                Message::GameRoom(Box::new(RoomState {
                    leader,
                    id,
                    settings,
                    locked,
                    seed,
                    you,
                    host_state,
                    phase,
                    countdown_ms,
                    start_ms,
                    deadline_ms,
                    members,
                    results,
                }))
            }
            0x2C => Message::GameNotice {
                notice: Notice::from_u8(r.u8()?)?,
                slot: r.u8()?,
                name: r.name(PLAYER_NAME_LEN)?,
            },
            0x2D => Message::Rejoin {
                id: r.u16()?,
                slot: r.u8()?,
                token: r.u32()?,
            },
            0x2E => Message::Chat {
                to: r.u8()?,
                text: r.name(CHAT_LEN)?,
            },
            0x2F => Message::ChatLine {
                from: r.u8()?,
                to: r.u8()?,
                name: r.name(PLAYER_NAME_LEN)?,
                text: r.name(CHAT_LEN)?,
            },
            _ => return None,
        };
        Some(message)
    }
}

/// A framed message: its reliable id when it is one.
#[derive(Clone, Debug, PartialEq)]
pub struct Framed {
    pub reliable: Option<u16>,
    pub message: Message,
}

/// A message alone, its id then its body: `net_session::Carry`'s room in
/// the boot request (ours), not a datagram.
pub fn message_bytes(message: &Message) -> Vec<u8> {
    let mut w = Writer::new();
    w.u8(message.id());
    message.body(&mut w);
    w.bytes
}

/// `message_bytes` read back.
pub fn message_of(bytes: &[u8]) -> Option<Message> {
    let mut r = Reader::new(bytes);
    let id = r.u8()?;
    Message::read(id, &mut r)
}

/// A message's framed length, to fill a datagram without passing
/// `MAX_DATAGRAM`.
pub fn framed_len(framed: &Framed) -> usize {
    let mut w = Writer::new();
    framed.message.body(&mut w);
    3 + framed.reliable.map_or(0, |_| 2) + w.bytes.len()
}

/// A datagram from a header and messages. `pad_to` pads a first CONNECT.
pub fn encode_packet(header: &Header, messages: &[Framed], pad_to: usize) -> Vec<u8> {
    let mut w = Writer::new();
    w.bytes.extend_from_slice(GAME_MAGIC);
    w.u8(PROTO as u8);
    w.u8(0);
    w.u32(header.key);
    w.u8(header.slot);
    w.u16(header.seq);
    w.u16(header.ack);
    w.u32(header.ack_bits);
    for framed in messages {
        let mut body = Writer::new();
        framed.message.body(&mut body);
        let id = framed.message.id();
        w.u8(if framed.reliable.is_some() {
            id | RELIABLE
        } else {
            id
        });
        w.u16(body.bytes.len() as u16);
        if let Some(rid) = framed.reliable {
            w.u16(rid);
        }
        w.bytes.extend_from_slice(&body.bytes);
    }
    if w.bytes.len() + 3 <= pad_to {
        let zeros = pad_to - w.bytes.len() - 3;
        w.u8(PAD);
        w.u16(zeros as u16);
        w.pad_to(pad_to);
    }
    w.bytes
}

/// The session key a game datagram names, its messages unread; `None` when
/// it is none of this protocol's. A stranger's is dropped on it alone.
pub fn peek_key(bytes: &[u8]) -> Option<u32> {
    let mut r = Reader::new(bytes);
    let ours = bytes.len() <= MAX_DATAGRAM
        && r.take(4)? == GAME_MAGIC
        && r.u8()? == PROTO as u8
        && r.u8()? == 0;
    if ours {
        r.u32()
    } else {
        None
    }
}

/// Reads a datagram whole or not at all: a frame that does not read, an
/// unknown id, a body with bytes left over or a 33rd message drops it.
pub fn decode_packet(bytes: &[u8]) -> Option<(Header, Vec<Framed>)> {
    if bytes.len() > MAX_DATAGRAM {
        return None;
    }
    let mut r = Reader::new(bytes);
    if r.take(4)? != GAME_MAGIC || r.u8()? != PROTO as u8 || r.u8()? != 0 {
        return None;
    }
    let header = Header {
        key: r.u32()?,
        slot: r.u8()?,
        seq: r.u16()?,
        ack: r.u16()?,
        ack_bits: r.u32()?,
    };
    let mut messages = Vec::new();
    while !r.is_empty() {
        let id = r.u8()?;
        let len = r.u16()? as usize;
        if id == PAD {
            if !r.take(len)?.iter().all(|&b| b == 0) {
                return None;
            }
            continue;
        }
        let reliable = if id & RELIABLE != 0 {
            Some(r.u16()?)
        } else {
            None
        };
        let body = r.take(len)?;
        let mut br = Reader::new(body);
        let message = Message::read(id & !RELIABLE, &mut br)?;
        if !br.is_empty() || messages.len() == MAX_MESSAGES {
            return None;
        }
        messages.push(Framed { reliable, message });
    }
    Some((header, messages))
}

// ---------------------------------------------------------------------------

/// A build's id on the wire: its label hashed (`BUILD_LABEL`, "v90" or the
/// public build's version), so two consoles race only on the same build.
pub fn build_id(label: &str) -> u32 {
    siphash24(&[0; 16], label.as_bytes()) as u32
}

/// SipHash-2-4 (Aumasson and Bernstein): the server's keyed hash for the
/// connection cookie, so a CONNECT from a forged address never takes a slot.
pub fn siphash24(key: &[u8; 16], data: &[u8]) -> u64 {
    let k0 = u64::from_le_bytes(key[..8].try_into().unwrap());
    let k1 = u64::from_le_bytes(key[8..].try_into().unwrap());
    let mut v = [
        k0 ^ 0x736f6d6570736575,
        k1 ^ 0x646f72616e646f6d,
        k0 ^ 0x6c7967656e657261,
        k1 ^ 0x7465646279746573,
    ];
    fn round(v: &mut [u64; 4]) {
        v[0] = v[0].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(13) ^ v[0];
        v[0] = v[0].rotate_left(32);
        v[2] = v[2].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(16) ^ v[2];
        v[0] = v[0].wrapping_add(v[3]);
        v[3] = v[3].rotate_left(21) ^ v[0];
        v[2] = v[2].wrapping_add(v[1]);
        v[1] = v[1].rotate_left(17) ^ v[2];
        v[2] = v[2].rotate_left(32);
    }
    let mut chunks = data.chunks_exact(8);
    for chunk in &mut chunks {
        let m = u64::from_le_bytes(chunk.try_into().unwrap());
        v[3] ^= m;
        round(&mut v);
        round(&mut v);
        v[0] ^= m;
    }
    let mut last = [0u8; 8];
    last[..chunks.remainder().len()].copy_from_slice(chunks.remainder());
    let m = u64::from_le_bytes(last) | ((data.len() as u64) << 56);
    v[3] ^= m;
    round(&mut v);
    round(&mut v);
    v[0] ^= m;
    v[2] ^= 0xff;
    for _ in 0..4 {
        round(&mut v);
    }
    v[0] ^ v[1] ^ v[2] ^ v[3]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A car at full state: every channel, the values off their steps.
    fn spam(driver: u8) -> CarSpam {
        CarSpam {
            sim_time: 123.456,
            driver,
            real_time: 77.125,
            pose: Some(SpamPose {
                position: [1739.903, -704.312, 23.618],
                rotation: [0.0, 0.0, 0.7071068, 0.7071068],
                acceleration: [3.21, -9.87, 0.05],
                nitrous: 12.5,
                flags: flags::NITROUS | flags::COLLISION,
                drag_control: None,
            }),
            motion: Some(SpamMotion {
                velocity: [12.34, -5.67, 0.89],
                angular_velocity: [0.012, -0.034, 1.234],
                gear: 4,
            }),
            hydraulics: Some([0.0, 0.5, 1.0, 0.25]),
            controls: Some(SpamControls {
                steering: -0.4321,
                gas: 1.0,
                brake: 0.3,
                handbrake: 0.0,
                rpm: 6500.0,
            }),
        }
    }

    fn settings() -> GameSettings {
        GameSettings {
            name: "Docks race".into(),
            mode: 0,
            max_players: 4,
            collisions: true,
            class: 1,
            race_breaker: true,
            laps: 3,
            password: "secret".into(),
            outrun_points: 6,
            outrun_time: 2,
            track: 4101,
            reverse: true,
        }
    }

    fn every_message() -> Vec<Message> {
        let mut no_password = settings();
        no_password.password.clear();
        vec![
            Message::Welcome {
                nonce: 7,
                key: 0xDEAD_BEEF,
                slot: 2,
                host_ms: 99,
                name: "BAYVIEW".into(),
            },
            Message::CarDescription {
                slot: 3,
                fragment: 1,
                fragments: 2,
                bytes: b"net.3.model=SKYLINE\n".to_vec(),
            },
            Message::CarSpam(RawSpam::encode(&spam(5), false).unwrap()),
            Message::ClockSync {
                client_ms: 1,
                host_ms: 2,
            },
            Message::CarSpamClockSync {
                echo: 1.5,
                host_sim: 2.25,
                host_real: 2.25,
            },
            Message::Score {
                slot: 2,
                lap: 1,
                distance: 812.5,
                points: -4,
            },
            Message::DriverFinish {
                slot: 1,
                result: 1,
                race_ms: 161_080,
                best_lap_ms: 52_000,
                points: 0,
            },
            Message::KeepAlive,
            Message::ClientQuit { reason: 1 },
            Message::ServerQuit { reason: 2 },
            Message::ClientLeft { slot: 3, reason: 4 },
            Message::CStateChange { state: 6 },
            Message::SStateChange {
                state: 6,
                at_ms: 70_500,
            },
            Message::RestartLoad { at_ms: 5 },
            Message::OutrunLeads { slot: 1, at_ms: 9 },
            Message::OutrunLost {
                slot: 2,
                at_ms: 61_000,
            },
            Message::Connect(Connect {
                proto: PROTO,
                build: 90,
                content: 0x1234_5678,
                nonce: 42,
                cookie: 0,
                name: "Racer".into(),
            }),
            Message::Refuse {
                nonce: 42,
                reason: Refusal::Full,
                build: 90,
                content: 7,
            },
            Message::Room(vec![
                Member {
                    slot: 0,
                    name: "Host".into(),
                },
                Member {
                    slot: 1,
                    name: "Joiner".into(),
                },
            ]),
            Message::Ready { ready: true },
            Message::CreateGame(settings()),
            Message::Kick { slot: 2 },
            Message::StartRace,
            Message::JoinGame {
                id: 9,
                password: "secret".into(),
            },
            Message::Challenge {
                nonce: 42,
                cookie: 0x0102_0304_0506_0708,
            },
            Message::LeaveGame,
            Message::Games(vec![Listing {
                id: 9,
                settings: no_password.clone(),
                locked: true,
                started: false,
                players: 2,
            }]),
            Message::GameRoom(Box::new(RoomState {
                id: 9,
                settings: no_password,
                locked: true,
                seed: 0xABCD,
                you: 1,
                host_state: 6,
                phase: 5,
                countdown_ms: None,
                start_ms: Some(70_500),
                deadline_ms: Some(0),
                members: vec![RoomMember {
                    slot: 1,
                    name: "Joiner".into(),
                    ready: true,
                    state: 7,
                    ping_ms: 23,
                    car: true,
                }],
                results: vec![ResultRow {
                    slot: 1,
                    name: "Joiner".into(),
                    result: 1,
                    race_ms: 161_080,
                    best_lap_ms: 52_000,
                    points: 0,
                    order: 1,
                }],
                leader: 1,
            })),
            Message::GameNotice {
                notice: Notice::Disconnected,
                slot: 2,
                name: "Vita 12".into(),
            },
            Message::Rejoin {
                id: 3,
                slot: 2,
                token: 0xDEAD_BEEF,
            },
            Message::Chat {
                to: CHAT_ROOM,
                text: "good race".into(),
            },
            Message::ChatLine {
                from: 1,
                to: 0,
                name: "Vita 3".into(),
                text: "rematch?".into(),
            },
        ]
    }

    fn close(a: f32, b: f32, tolerance: f32) -> bool {
        (a - b).abs() <= tolerance
    }

    /// Every message survives a round trip whole.
    #[test]
    fn every_message_reads_back() {
        let header = Header {
            key: 5,
            slot: 1,
            seq: 65535,
            ack: 3,
            ack_bits: 0x8000_0001,
        };
        for (i, message) in every_message().into_iter().enumerate() {
            let framed = Framed {
                reliable: (i % 2 == 0).then_some(i as u16 * 1000),
                message: message.clone(),
            };
            let bytes = encode_packet(&header, &[framed.clone()], 0);
            assert_eq!(bytes.len(), HEADER_LEN + framed_len(&framed));
            let (h, back) = decode_packet(&bytes).expect("reads");
            assert_eq!(h, header);
            assert_eq!(back, vec![framed]);
        }
    }

    /// The original's sizes: a car 29 bytes with channel 0, 39 with 0 and
    /// 1, 47 with all four; a drag's channel 0 four bits longer; the bit
    /// counts 83, 145 (149), 81, 12 and 50.
    #[test]
    fn a_carspam_is_the_original_s_size() {
        assert_eq!(SPAM_HEADER_BITS, 83);
        assert_eq!((POSE_BITS, POSE_BITS + DRAG_BITS), (145, 149));
        assert_eq!((MOTION_BITS, HYDRAULIC_BITS, CONTROL_BITS), (81, 12, 50));
        let full = spam(2);
        let mut pose_only = full.clone();
        pose_only.motion = None;
        pose_only.hydraulics = None;
        pose_only.controls = None;
        let mut pose_motion = pose_only.clone();
        pose_motion.motion = full.motion;
        for (car, len) in [(&pose_only, 29), (&pose_motion, 39), (&full, 47)] {
            assert_eq!(car.encode(false).len(), len);
            assert_eq!(spam_len(car.mask(), false), len);
        }
        assert_eq!(pose_only.encode(true).len(), 29);
        assert_eq!(full.encode(true).len(), 47);
        assert_eq!(spam_len(CH_POSE | CH_MOTION, true), 40);
        // About 710 bytes a second a car at 20/10/5/5 Hz.
        let per_second = 20 * 29 + 10 * (39 - 29) + 5 * (spam_len(15, false) - 39);
        assert!((700..=720).contains(&per_second), "{per_second}");
    }

    /// Every field back within half its step; the flags, gear, driver and
    /// times exact; the steering word raw.
    #[test]
    fn a_carspam_reads_back_within_its_steps() {
        for drag in [false, true] {
            let mut sent = spam(4);
            if drag {
                sent.pose.as_mut().unwrap().drag_control = Some(0.6);
            }
            let got = CarSpam::decode(&sent.encode(drag), drag).expect("reads");
            assert_eq!(
                (got.sim_time, got.driver, got.real_time),
                (123.456, 4, 77.125)
            );
            let (g, s) = (got.pose.unwrap(), sent.pose.unwrap());
            for k in 0..2 {
                assert!(close(
                    g.position[k],
                    s.position[k],
                    Q_POSITION_XY.step() / 2.0
                ));
            }
            assert!(close(
                g.position[2],
                s.position[2],
                Q_POSITION_Z.step() / 2.0
            ));
            for k in 0..4 {
                // Renormalised after rounding: within a step.
                assert!(close(g.rotation[k], s.rotation[k], Q_QUATERNION.step()));
            }
            for k in 0..3 {
                assert!(close(
                    g.acceleration[k],
                    s.acceleration[k],
                    Q_ACCELERATION.step() / 2.0
                ));
            }
            assert!(close(g.nitrous, 12.5, Q_NITROUS.step() / 2.0));
            assert_eq!(g.flags, flags::NITROUS | flags::COLLISION);
            if drag {
                assert!(close(g.drag_control.unwrap(), 0.6, Q_CONTROL.step() / 2.0));
            } else {
                assert_eq!(g.drag_control, None);
            }
            let (gm, sm) = (got.motion.unwrap(), sent.motion.unwrap());
            for k in 0..3 {
                assert!(close(
                    gm.velocity[k],
                    sm.velocity[k],
                    Q_VELOCITY.step() / 2.0
                ));
                assert!(close(
                    gm.angular_velocity[k],
                    sm.angular_velocity[k],
                    Q_ANGULAR.step() / 2.0
                ));
            }
            assert_eq!(gm.gear, 4);
            for (g, s) in got.hydraulics.unwrap().iter().zip(sent.hydraulics.unwrap()) {
                assert!(close(*g, s, Q_HYDRAULIC.step() / 2.0));
            }
            let (gc, sc) = (got.controls.unwrap(), sent.controls.unwrap());
            assert_eq!(gc.steering, sc.steering);
            assert!(close(gc.brake, 0.3, Q_CONTROL.step() / 2.0));
            assert!(close(gc.rpm, 6500.0, Q_RPM.step() / 2.0));
            // The other race's length does not read where the two differ
            // (39 bytes against 40); at 29 and 47 they are the same bytes'
            // count, so the race's mode is the session's to know.
            let mut two = sent.clone();
            two.hydraulics = None;
            two.controls = None;
            assert_eq!(two.encode(drag).len(), if drag { 40 } else { 39 });
            assert_eq!(CarSpam::decode(&two.encode(drag), !drag), None);
        }
    }

    /// The quantizers are the table's: their steps, the clamp at the ends,
    /// and the original's sizing from a tolerance of half a step.
    #[test]
    fn the_quantizers_are_the_original_s() {
        for (q, step) in [
            (Q_POSITION_XY, 0.015625),
            (Q_POSITION_Z, 0.015625),
            (Q_VELOCITY, 0.0122),
            (Q_QUATERNION, 0.0157),
            (Q_ACCELERATION, 0.0122),
            (Q_ANGULAR, 0.0195),
            (Q_CONTROL, 1.0 / 15.0),
            (Q_RPM, 150.8),
            (Q_HYDRAULIC, 1.0 / 7.0),
            (Q_NITROUS, 0.0176),
        ] {
            assert!((q.step() - step).abs() / step < 0.005, "{q:?}");
            assert_eq!(q.quantize(q.min - 1000.0), 0);
            assert_eq!(q.quantize(q.max + 1000.0), (1 << q.bits) - 1);
            assert_eq!(q.value(q.quantize(q.max)), q.max);
            assert_eq!(
                Quantizer::bits_for(q.max - q.min, q.step() / 2.0 * 1.0001),
                q.bits,
                "{q:?}"
            );
        }
    }

    /// Stage 0's car travels as a CARSPAM: its place, turn, velocities,
    /// gear and pedals.
    #[test]
    fn a_stage_0_car_becomes_a_carspam() {
        let block = CarBlock {
            slot: 3,
            time_ms: 4500,
            pose: Some(Pose {
                position: [10.0, -20.0, 3.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                velocity: [5.0, 0.0, 0.0],
                angular_velocity: [0.0, 0.0, 0.5],
                steer: 0.25,
                throttle: 1.0,
                brake: 0.0,
                bits: 3,
            }),
            drive: Some(Drive {
                rpm: 5200,
                gear: 3,
                ..Drive::default()
            }),
            ..CarBlock::default()
        };
        let spam = block.to_spam(9.5);
        let raw = RawSpam::encode(&spam, false).unwrap();
        assert_eq!(raw.bytes().len(), 47 - 2);
        let back = raw.decode(false).unwrap();
        assert_eq!((back.driver, back.sim_time), (3, 4.5));
        assert_eq!(back.motion.unwrap().gear, 4);
        assert_eq!(back.pose.unwrap().flags, flags::NITROUS);
        assert_eq!(back.controls.unwrap().handbrake, 1.0);
    }

    /// The finder's query is longer than any advert, so it cannot amplify.
    #[test]
    fn the_finder_never_amplifies() {
        let query = encode_find(&Find::Query {
            proto: PROTO,
            nonce: 9,
        });
        assert_eq!(query.len(), QUERY_LEN);
        assert_eq!(
            decode_find(&query),
            Some(Find::Query {
                proto: PROTO,
                nonce: 9
            })
        );
        let advert = Find::Advert(Advert {
            proto: PROTO,
            nonce: 9,
            build: 90,
            port: SERVER_PORT,
            players: 3,
            games: 1,
            name: "A LONG SERVER NAME".into(),
        });
        let bytes = encode_find(&advert);
        assert!(bytes.len() < QUERY_LEN);
        match decode_find(&bytes) {
            Some(Find::Advert(a)) => assert_eq!(a.name, "A LONG SERVE"),
            other => panic!("{other:?}"),
        }
        // A short query is not one.
        assert_eq!(decode_find(&query[..20]), None);
    }

    /// A padded first CONNECT reads as the one message; its answers are
    /// shorter than it.
    #[test]
    fn a_padded_connect_is_one_message() {
        let find = |id: u8| every_message().into_iter().find(|m| m.id() == id).unwrap();
        let connect = Framed {
            reliable: None,
            message: find(0x20),
        };
        let bytes = encode_packet(&Header::default(), &[connect.clone()], CONNECT_LEN);
        assert_eq!(bytes.len(), CONNECT_LEN);
        assert_eq!(decode_packet(&bytes).unwrap().1, vec![connect]);
        for answer in [find(0x21), find(0x28)] {
            let framed = Framed {
                reliable: None,
                message: answer,
            };
            assert!(encode_packet(&Header::default(), &[framed], 0).len() < CONNECT_LEN);
        }
    }

    /// Names: printable ASCII only, cut, and a bad one drops the datagram.
    #[test]
    fn names_are_printable_and_cut() {
        assert_eq!(
            wire_name("ÅÄÖ racer with a long name", 16),
            "?????? racer wi"
        );
        let mut w = Writer::new();
        w.name("abc", 4);
        assert_eq!(w.bytes, b"abc\0");
        assert_eq!(Reader::new(b"ab\x01\0").name(4), None);
        assert_eq!(Reader::new(b"a\0b\0").name(4), None);
    }

    /// SipHash-2-4's reference vector (the paper's appendix A).
    #[test]
    fn siphash_is_the_reference() {
        let key: [u8; 16] = core::array::from_fn(|i| i as u8);
        let data: Vec<u8> = (0..15).collect();
        assert_eq!(siphash24(&key, &data), 0xa129_ca61_49be_45e5);
    }

    /// A million mangled datagrams: never a panic, and nothing read past
    /// its bounds (the reader returns None instead).
    #[test]
    fn mangled_datagrams_never_panic() {
        let mut seed = 0x9E37_79B9_7F4A_7C15u64;
        let mut next = || {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            seed
        };
        let header = Header {
            key: 1,
            slot: 0,
            seq: 1,
            ack: 0,
            ack_bits: 0,
        };
        let seeds: Vec<Vec<u8>> = every_message()
            .into_iter()
            .map(|m| {
                encode_packet(
                    &header,
                    &[Framed {
                        reliable: Some(1),
                        message: m,
                    }],
                    0,
                )
            })
            .collect();
        let mut read = 0;
        for i in 0..1_000_000u32 {
            let mut bytes = seeds[i as usize % seeds.len()].clone();
            match next() % 4 {
                0 => {
                    let at = next() as usize % bytes.len();
                    bytes[at] ^= 1 << (next() % 8);
                }
                1 => bytes.truncate(next() as usize % bytes.len()),
                2 => {
                    let at = next() as usize % bytes.len();
                    bytes[at] = next() as u8;
                }
                _ => bytes = (0..next() % 64).map(|_| next() as u8).collect(),
            }
            if decode_packet(&bytes).is_some() {
                read += 1;
            }
            let _ = decode_find(&bytes);
        }
        // Single-bit flips in a body mostly still read; garbage never does.
        assert!(read > 0 && read < 1_000_000);
    }

    /// A room out of its bounds (a server's of our own making never is, a
    /// hostile one's or a spoiled carry's may be): a slot past the six, one
    /// seated twice, a reader who is no member, a state there is none of.
    #[test]
    fn a_room_out_of_its_bounds_does_not_read() {
        let room = every_message()
            .into_iter()
            .find_map(|m| match m {
                Message::GameRoom(room) => Some(*room),
                _ => None,
            })
            .unwrap();
        let reads = |change: &dyn Fn(&mut RoomState)| {
            let mut room = room.clone();
            change(&mut room);
            message_of(&message_bytes(&Message::GameRoom(Box::new(room)))).is_some()
        };
        assert!(reads(&|_| {}));
        assert!(!reads(&|r| {
            r.you = 200;
            r.members[0].slot = 200;
        }));
        assert!(!reads(&|r| r.you = 0));
        assert!(!reads(&|r| r.members.clear()));
        assert!(!reads(&|r| r.members.push(r.members[0].clone())));
        assert!(!reads(&|r| r.results[0].slot = MAX_SLOTS as u8));
        assert!(!reads(&|r| r.results.push(r.results[0].clone())));
        assert!(!reads(&|r| r.host_state = 7));
        assert!(!reads(&|r| r.phase = 7));
        let told = |state| {
            let message = Message::SStateChange { state, at_ms: 0 };
            message_of(&message_bytes(&message)).is_some()
        };
        assert!(told(0) && told(6) && !told(7));
        let member = |slot| Member {
            slot,
            name: "A".into(),
        };
        let list = |slots: &[u8]| {
            let room = Message::Room(slots.iter().map(|&s| member(s)).collect());
            message_of(&message_bytes(&room)).is_some()
        };
        assert!(list(&[0, 3, 15]));
        assert!(!list(&[0, 16]));
        assert!(!list(&[0, 3, 3]));
    }

    /// The steering word is sent raw, any float: read back it is a
    /// steering, -1 to 1.
    #[test]
    fn a_steering_word_is_read_within_its_range() {
        for (sent, read) in [(0.25, 0.25), (3.0e38, 1.0), (-7.0, -1.0)] {
            let mut car = spam(1);
            car.controls.as_mut().unwrap().steering = sent;
            let raw = RawSpam::encode(&car, false).unwrap();
            assert_eq!(raw.decode(false).unwrap().controls.unwrap().steering, read);
        }
    }

    /// A name's field always ends in the NUL its writer leaves: one filled
    /// to its last byte read a character longer than any name.
    #[test]
    fn a_name_without_its_end_is_refused() {
        let read = |bytes: &[u8]| Reader::new(bytes).name(4);
        assert_eq!(read(b"abc\0"), Some("abc".to_string()));
        assert_eq!(read(b"\0\0\0\0"), Some(String::new()));
        assert_eq!(read(b"abcd"), None);
        assert_eq!(read(b"a\0b\0"), None);
    }
}
