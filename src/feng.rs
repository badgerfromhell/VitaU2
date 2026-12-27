//! The original's front end, FEng: its packages (`.fng`), their objects and
//! scripts, its fonts, and what a screen draws, for the runtime to draw the
//! original's pause menu, shops and driving HUD out of the game's own data.
//! Read in `tools/research-run46-51/FENG.md`, `feng.py` and `fengrender.py`
//! (the research decoder and renderer, 2026-09-27); addresses are
//! `SPEED2.EXE`'s, logic only.
//!
//! - **Packages** are chunk `0x30203` (the package itself) or `0x30210`
//!   (`[u32 name hash][JDLZ]`) in the front-end bundles. A package is an
//!   `FEn\xe7` container of `PkHd`, `TypS`, `Res\xcc {RsNm, RsRq}`,
//!   `Obj\xcc {Butn, FOb\xea {ObjD, Scrp*, MsgR}}`, `Targ` and `PkgR`;
//!   `ObjD` and `Scrp` are tag streams, `u16 tag, u16 length, payload`.
//! - **An object** carries `FEObjData` words: colour BGRA, pivot, position,
//!   a rotation quaternion, size, the UV rectangle and, on a coloured image,
//!   four vertex colours. Scripts animate those words by tracks (`0x52BDC0`);
//!   `Init` (id `0x1744B3`) sets an object up.
//! - **The frame**: 640 by 480 with the origin at the centre, y down, each
//!   object's matrix `S(size) T(-pivot) R T(pivot) T(position)` times its
//!   group's (`0x51B0B0`), drawn by depth (position z plus the groups'),
//!   farthest first ([`drawn_before`]), an object at 0 or nearer not at all;
//!   the canvas stretches to the screen (`0x5C5020`).
//! - **Fonts** are chunk `0x30201` (GLOBALA and the language file): a name, a
//!   texture name and an `FNTF` table of glyphs and kerning (`0x51C110`
//!   lays a string out).

use std::collections::HashMap;
use std::hash::BuildHasherDefault;

/// A multiplicative hasher for the small integer keys the HUD looks up
/// every frame (object hashes, indices, glyph codes): SipHash was most of
/// those lookups' cost (REPORT-cpu 2.5). Not for keys an outsider chooses.
#[derive(Clone, Copy, Debug, Default)]
pub struct KeyHasher(u64);

const KEY_HASH_FACTOR: u64 = 0x517C_C1B7_2722_0A95;

impl std::hash::Hasher for KeyHasher {
    fn finish(&self) -> u64 {
        self.0
    }

    fn write(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.0 = (self.0.rotate_left(5) ^ u64::from(byte)).wrapping_mul(KEY_HASH_FACTOR);
        }
    }

    fn write_u16(&mut self, n: u16) {
        self.write_u64(u64::from(n));
    }

    fn write_u32(&mut self, n: u32) {
        self.write_u64(u64::from(n));
    }

    fn write_u64(&mut self, n: u64) {
        self.0 = (self.0.rotate_left(5) ^ n).wrapping_mul(KEY_HASH_FACTOR);
    }

    fn write_usize(&mut self, n: usize) {
        self.write_u64(n as u64);
    }
}

/// A map on [`KeyHasher`].
pub type KeyMap<K, V> = HashMap<K, V, BuildHasherDefault<KeyHasher>>;

pub const PACKAGE_PLAIN: u32 = 0x0003_0203;
pub const PACKAGE_PACKED: u32 = 0x0003_0210;
pub const FONT_CHUNK: u32 = 0x0003_0201;
/// `Init`'s id (`feng_hash("INIT")`).
pub const SCRIPT_INIT: u32 = 0x0017_44B3;

const fn fourcc(bytes: &[u8; 4]) -> u32 {
    u32::from_le_bytes(*bytes)
}

const PKHD: u32 = fourcc(b"PkHd");
const RSNM: u32 = fourcc(b"RsNm");
const RSRQ: u32 = fourcc(b"RsRq");
const FOBJ: u32 = fourcc(b"FOb\xea");
const OBJD: u32 = fourcc(b"ObjD");
const SCRP: u32 = fourcc(b"Scrp");
const MSGR: u32 = fourcc(b"MsgR");
const PKGR: u32 = fourcc(b"PkgR");
const TARG: u32 = fourcc(b"Targ");

/// FEng's name hash (`0x505450`): `bStringHash` of the name upper-cased.
pub fn feng_hash(name: &str) -> u32 {
    // `car_materials::bstring_hash` over the capitals, with no string made of
    // them: a screen's changes name some fifty objects a frame (item 62).
    name.bytes().fold(0xFFFF_FFFF, |hash: u32, byte| {
        hash.wrapping_mul(33)
            .wrapping_add(u32::from(byte.to_ascii_uppercase()))
    })
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn i32_at(bytes: &[u8], at: usize) -> Option<i32> {
    u32_at(bytes, at).map(|value| value as i32)
}

fn c_string(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    bytes[..end].iter().map(|&b| b as char).collect()
}

/// Every chunk in `data[start..end]`, containers (the id's top bit) walked
/// into: `visit(id, payload start, payload end)`.
fn walk(data: &[u8], start: usize, end: usize, visit: &mut dyn FnMut(u32, usize, usize)) {
    let mut at = start;
    while at + 8 <= end {
        let (Some(id), Some(size)) = (u32_at(data, at), u32_at(data, at + 4)) else {
            return;
        };
        let size = size as usize;
        if size > end - at - 8 {
            return;
        }
        visit(id, at + 8, at + 8 + size);
        if id & 0x8000_0000 != 0 {
            walk(data, at + 8, at + 8 + size, visit);
        }
        at += 8 + size;
    }
}

/// A tag stream's entries: `(tag, payload)`.
fn tags(bytes: &[u8]) -> Vec<([u8; 2], &[u8])> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 4 <= bytes.len() {
        let tag = [bytes[at], bytes[at + 1]];
        let length = usize::from(u16_at(bytes, at + 2).unwrap_or(0));
        let Some(payload) = bytes.get(at + 4..at + 4 + length) else {
            break;
        };
        out.push((tag, payload));
        at += 4 + length;
    }
    out
}

/// The packages in a bundle's bytes, by name: each package's body,
/// decompressed.
pub fn packages(bundle: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut out = Vec::new();
    walk(bundle, 0, bundle.len(), &mut |id, start, end| {
        let body = match id {
            PACKAGE_PLAIN => bundle[start..end].to_vec(),
            PACKAGE_PACKED if end >= start + 4 => {
                match gizmo_nfs::compression::decompress(&bundle[start + 4..end]) {
                    Ok(body) => body,
                    Err(_) => return,
                }
            }
            _ => return,
        };
        if !body.starts_with(b"FEn\xe7") {
            return;
        }
        let name = body
            .windows(4)
            .position(|w| w == b"PkHd")
            .and_then(|at| body.get(at + 8 + 0x18..at + 8 + 0x18 + 64))
            .map(c_string)
            .unwrap_or_default();
        out.push((name, body));
    });
    out
}

/// A resource the package asks for (`RsRq`): a texture's `.tga` name or a
/// font's `.ffn`.
#[derive(Clone, Debug, PartialEq)]
pub struct Resource {
    pub name: String,
    /// 1 texture, 2 font, 3 model, 4 movie, 5 effect.
    pub kind: u32,
}

impl Resource {
    /// The name the texture's pack keys it by, as the original's binder
    /// makes it (`0x50C250`, `0x50C300`; N18): the basename after the last
    /// slash, before the last dot, uppercased and hashed. A font (kind 2)
    /// binds a font, not a texture, and a movie (kind 4) keeps its string:
    /// neither has one.
    pub fn texture_hash(&self) -> Option<u32> {
        if self.name.starts_with('(') || self.kind == 2 || self.kind == 4 {
            return None;
        }
        Some(feng_hash(resource_stem(&self.name)))
    }
}

/// `0x50C250`'s copy: the name after its last `/` or `\`, before its last
/// dot.
pub fn resource_stem(name: &str) -> &str {
    let base = name.rsplit(['/', '\\']).next().unwrap_or(name);
    base.rsplit_once('.').map_or(base, |(stem, _)| stem)
}

/// The front end's placeholder names that the original never shows as
/// themselves: each gauge face a package names is replaced by the fitted
/// set's `<NAME>_CUSTOM_nn` (FENG.md 4.6; N18's six families).
pub fn gauge_placeholder(stem: &str) -> bool {
    [
        "TACH_FILL",
        "3RDPERSON_TURBOLINES",
        "3RDPERSON_RPMDIAL",
        "3RDPERSON_10500LINES",
        "3RDPERSON_TURBODIAL",
        "3RDPERSON_TURBOFILL",
    ]
    .iter()
    .any(|name| stem.eq_ignore_ascii_case(name))
}

/// Names the original's own installation does not hold either (N18's
/// audit of all 835 files; `car_thumb` of `LS_LangSelect.fng`): an image
/// drawn with one shows the transparent `DEFAULTALPHA` (`0x4901D0`,
/// `0x48FDF3`), which is what a skipped quad is.
pub const ABSENT_IN_ORIGINAL: [&str; 4] = [
    "3RDPERSON_TURBOLIGHT",
    "UI_ICON_MAP",
    "DECAL_ICON_NIZMO",
    "CAR_THUMB",
];

/// Whether `resource`'s name is one of [`ABSENT_IN_ORIGINAL`].
pub fn absent_in_original(name: &str) -> bool {
    let stem = resource_stem(name);
    ABSENT_IN_ORIGINAL
        .iter()
        .any(|absent| stem.eq_ignore_ascii_case(absent))
}

/// A script's track: the words it writes and its keys.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// 1 int, 2 float, 3 vector2, 4 vector3, 5 quaternion, 6 colour.
    pub param_type: u8,
    pub words: usize,
    pub action: u8,
    pub length: i32,
    /// The first `FEObjData` word it writes.
    pub offset: Option<usize>,
    /// The first key's value; the others are deltas on it.
    pub base: Vec<u32>,
    pub keys: Vec<(i32, Vec<u32>)>,
}

impl Track {
    fn ints(&self) -> bool {
        matches!(self.param_type, 1 | 6)
    }

    /// Its value at `t` ms, as `0x52BDC0` evaluates a linear track: the
    /// base plus the delta keys' interpolation; quaternions composed.
    pub fn value_at(&self, t: f32) -> Vec<u32> {
        if self.keys.is_empty() {
            return self.base.clone();
        }
        let action = self.action & 0x7F;
        let next = self
            .keys
            .iter()
            .position(|(time, _)| *time as f32 >= t)
            .unwrap_or(self.keys.len() - 1);
        let last = self.keys.len() - 1;
        let (a, v0, v1) = if action == 1 && t > self.keys[next].0 as f32 {
            let span = (self.length + self.keys[0].0 - self.keys[last].0) as f32;
            let a = if span > 0.0 {
                (t - self.keys[last].0 as f32) / span
            } else {
                0.0
            };
            (a, &self.keys[last].1, &self.keys[0].1)
        } else if next == 0 {
            (1.0, &self.keys[0].1, &self.keys[0].1)
        } else if t < self.keys[next].0 as f32 {
            let (from, to) = (&self.keys[next - 1], &self.keys[next]);
            let span = (to.0 - from.0) as f32;
            let a = if span > 0.0 {
                (t - from.0 as f32) / span
            } else {
                0.0
            };
            (a, &from.1, &to.1)
        } else {
            (1.0, &self.keys[next].1, &self.keys[next].1)
        };
        if self.param_type == 5 && self.base.len() >= 4 && v0.len() >= 4 && v1.len() >= 4 {
            let f =
                |words: &[u32]| -> [f32; 4] { std::array::from_fn(|k| f32::from_bits(words[k])) };
            let q = if a == 0.0 {
                f(v0)
            } else if a == 1.0 {
                f(v1)
            } else {
                slerp(f(v0), f(v1), a)
            };
            return quat_mul(q, f(&self.base))
                .iter()
                .map(|v| v.to_bits())
                .collect();
        }
        self.base
            .iter()
            .zip(v0.iter().zip(v1.iter()))
            .map(|(&base, (&x0, &x1))| {
                if self.ints() {
                    let (b, x0, x1) = (base as i32, x0 as i32, x1 as i32);
                    b.wrapping_add((x0 as f32 + (x1 - x0) as f32 * a) as i32) as u32
                } else {
                    let (b, x0, x1) =
                        (f32::from_bits(base), f32::from_bits(x0), f32::from_bits(x1));
                    (b + x0 + (x1 - x0) * a).to_bits()
                }
            })
            .collect()
    }
}

/// `0x4FE6B0`: `a` then `b`, quaternions as (x, y, z, w).
fn quat_mul(a: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [ax, ay, az, aw] = a;
    let [bx, by, bz, bw] = b;
    [
        bw * ax + aw * bx + (ay * bz - by * az),
        by * aw + bw * ay + (bx * az - ax * bz),
        bw * az + aw * bz + (by * ax - ay * bx),
        bw * aw - (bz * az + by * ay + bx * ax),
    ]
}

fn slerp(a: [f32; 4], mut b: [f32; 4], t: f32) -> [f32; 4] {
    let mut dot: f32 = (0..4).map(|k| a[k] * b[k]).sum();
    if dot < 0.0 {
        b = b.map(|v| -v);
        dot = -dot;
    }
    let r: [f32; 4] = if dot > 0.9995 {
        std::array::from_fn(|k| a[k] + (b[k] - a[k]) * t)
    } else {
        let theta = dot.min(1.0).acos();
        let s = theta.sin();
        let (wa, wb) = (((1.0 - t) * theta).sin() / s, (t * theta).sin() / s);
        std::array::from_fn(|k| wa * a[k] + wb * b[k])
    };
    let n = r.iter().map(|v| v * v).sum::<f32>().sqrt();
    let n = if n > 0.0 { n } else { 1.0 };
    r.map(|v| v / n)
}

/// A message a script sends at a time into it (`EV`, 12 bytes a row, fired
/// by `0x534C70` as the tick passes it): to every loaded package with
/// target 0 (but `0x1B3909AA`, which is a focus), to its own package with
/// `0xFFFFFFFC`, to the screen's code with `0xFFFFFFFF`, or to one object
/// by its guid. The shipped `CALL` events that open a screen carry 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Event {
    pub message: u32,
    pub target: u32,
    pub time: u32,
}

/// An event's target: every loaded package, or the sender's own.
pub const TARGET_ALL: u32 = 0;
pub const TARGET_PACKAGE: u32 = 0xFFFF_FFFC;
/// The one target-0 message that is not queued: a focus (`0x534C70`,
/// `0x52B3A0`).
pub const MESSAGE_FOCUS: u32 = 0x1B39_09AA;

/// A script: its id (`feng_hash` of its name), its length, flags and
/// tracks, the script that takes over at its end and the messages it sends
/// (`0x5554A0` reads them; `0x54CE60` runs them).
#[derive(Clone, Debug, PartialEq)]
pub struct Script {
    pub id: u32,
    pub length: u32,
    /// `Sh`'s third word (`+0x14` once loaded): bits 0-1 say what happens
    /// at the end with no chain, 0 stop, 1 loop, 2 ping-pong.
    pub flags: u32,
    /// `Sc`: the id of the object's script that takes over at the end
    /// (`+0x18`, which the load resolves to that script).
    pub chain: Option<u32>,
    pub events: Vec<Event>,
    pub tracks: Vec<Track>,
}

impl Script {
    /// Where `t` ms stands in the script: round again in a loop with no
    /// chain, `t` itself otherwise.
    pub fn looped(&self, t: f32) -> f32 {
        let length = self.length as f32;
        if self.flags & 3 == 1 && self.chain.is_none() && self.length > 0 && t > length {
            t % length
        } else {
            t
        }
    }
}

fn parse_script(bytes: &[u8]) -> Script {
    let mut script = Script {
        id: 0,
        length: 0,
        flags: 0,
        chain: None,
        events: Vec::new(),
        tracks: Vec::new(),
    };
    for (tag, payload) in tags(bytes) {
        match &tag {
            b"Sh" => {
                script.id = u32_at(payload, 0).unwrap_or(0);
                script.length = u32_at(payload, 4).unwrap_or(0);
                script.flags = u32_at(payload, 8).unwrap_or(0);
            }
            b"Sl" => script.length = u32_at(payload, 0).unwrap_or(script.length),
            b"Sf" => script.flags = u32_at(payload, 0).unwrap_or(script.flags),
            b"Sc" => script.chain = u32_at(payload, 0),
            b"EV" => script
                .events
                .extend(payload.chunks_exact(12).map(|row| Event {
                    message: u32_at(row, 0).unwrap_or(0),
                    target: u32_at(row, 4).unwrap_or(0),
                    time: u32_at(row, 8).unwrap_or(0),
                })),
            b"FI" if payload.len() >= 8 => script.tracks.push(Track {
                param_type: payload[0],
                words: usize::from(payload[1]) / 4,
                action: payload[3],
                length: i32_at(payload, 4).unwrap_or(0),
                offset: None,
                base: Vec::new(),
                keys: Vec::new(),
            }),
            b"To" => {
                if let (Some(track), Some(&offset)) = (script.tracks.last_mut(), payload.first()) {
                    track.offset = Some(usize::from(offset));
                }
            }
            b"Ta" => {
                if let (Some(track), Some(&action)) = (script.tracks.last_mut(), payload.first()) {
                    track.action = action;
                }
            }
            b"Kd" => {
                if let Some(track) = script.tracks.last_mut() {
                    let stride = track.words * 4 + 4;
                    if stride > 4 {
                        for (index, key) in payload.chunks_exact(stride).enumerate() {
                            let time = i32_at(key, 0).unwrap_or(0);
                            let value = (0..track.words)
                                .map(|k| u32_at(key, 4 + 4 * k).unwrap_or(0))
                                .collect::<Vec<_>>();
                            if index == 0 {
                                track.base = value;
                            } else {
                                track.keys.push((time, value));
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }
    script
}

/// One command of a message response (`Ri`, `Ru`, `Rt`), as `0x52C7C0`
/// runs it: 0 makes the script `param` current from t = 0 (`0x5046B0`,
/// `0x5178B0`); 1, 2 and 3 send the message `param`; `0x300` and `0x301`
/// open a block run only if the current script is, or is not, `param`,
/// `0x500` its else and `0x501` its end.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Command {
    pub id: u32,
    pub param: u32,
    pub target: u32,
}

pub const COMMAND_SET_SCRIPT: u32 = 0;
pub const COMMAND_IF_SCRIPT: u32 = 0x300;
pub const COMMAND_IF_NOT_SCRIPT: u32 = 0x301;
pub const COMMAND_ELSE: u32 = 0x500;
pub const COMMAND_END: u32 = 0x501;

/// What an object (`MsgR`) or a package (`PkgR`) does on a message (`Mi`):
/// its commands in order.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Response {
    pub message: u32,
    pub commands: Vec<Command>,
}

fn parse_responses(bytes: &[u8]) -> Vec<Response> {
    let mut out: Vec<Response> = Vec::new();
    for (tag, payload) in tags(bytes) {
        let word = u32_at(payload, 0).unwrap_or(0);
        match &tag {
            b"Mi" => out.push(Response {
                message: word,
                commands: Vec::new(),
            }),
            b"Ri" => {
                if let Some(response) = out.last_mut() {
                    response.commands.push(Command {
                        id: word,
                        ..Command::default()
                    });
                }
            }
            b"Ru" => {
                if let Some(command) = out.last_mut().and_then(|r| r.commands.last_mut()) {
                    command.param = word;
                }
            }
            b"Rt" => {
                if let Some(command) = out.last_mut().and_then(|r| r.commands.last_mut()) {
                    command.target = word;
                }
            }
            _ => {}
        }
    }
    out
}

/// `0x504490`: from the block opened at `at` (`0x300`, `0x301`) or its
/// else (`0x500`), the index of its else or its end, nested blocks
/// counted; the commands' count when there is none.
fn skip_block(commands: &[Command], at: usize) -> usize {
    let count = commands.len();
    let mut depth = 1;
    let mut index = at;
    while index + 1 < count {
        index += 1;
        match commands[index].id {
            COMMAND_ELSE if depth == 1 => depth = 0,
            COMMAND_IF_SCRIPT | COMMAND_IF_NOT_SCRIPT => depth += 1,
            COMMAND_END => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return index;
        }
    }
    count
}

/// An object's kind (`0x534DF0`).
pub mod kind {
    pub const IMAGE: u32 = 1;
    pub const STRING: u32 = 2;
    pub const GROUP: u32 = 5;
    pub const MOVIE: u32 = 7;
    pub const COLOURED_IMAGE: u32 = 9;
    pub const MULTI_IMAGE: u32 = 12;
}

/// Whether dark red text is lifted to a red that reads (ours,
/// runs 0071 to 0078): the Performance Shop's package list turned a bought
/// part's name `PURCHASED`'s rgba(100, 0, 0), next to black on its panel.
/// The original never runs that script on the name (`0x53B7B0` marks the
/// price, orange), and since the runtime does not either no shop draws the
/// red; the lift stays for anything else that may, On (its row hidden).
pub static LEGIBLE_RED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

/// A text colour as it is drawn: a dark red (red at least twice either other
/// channel, luminance under 45) lifted to at least (230, 60, 55), which
/// keeps its hue and reads on the dark panels; every other colour as it is.
pub fn legible_text(rgba: [u8; 4]) -> [u8; 4] {
    let [r, g, b, a] = rgba;
    let luminance = 0.2126 * f32::from(r) + 0.7152 * f32::from(g) + 0.0722 * f32::from(b);
    if r >= 50
        && u16::from(r) > 2 * u16::from(g)
        && u16::from(r) > 2 * u16::from(b)
        && luminance < 45.0
    {
        [r.max(230), g.max(60), b.max(55), a]
    } else {
        rgba
    }
}

/// Object flags: invisible, and text the code supplies.
pub const FLAG_INVISIBLE: u32 = 0x1;
/// The console prompts and bottom bars the PC hides under its help bar
/// (`0x51C860`, run last in `0x54E4A0`; [`quads_with`]).
pub const FLAG_PROMPT: u32 = 0x40;
/// The flag-`0x40` objects the Vita keeps under the help bar (ours): the
/// car lots' and the vinyl layers' shoulder-button filter prompts, which no
/// help bar label names and which the PC reaches with the mouse.
pub const PROMPTS_KEPT: [u32; 7] = [
    // `FILTERTYPE`.
    0xD999_B6E7,
    0x9F24_C67A,
    0x9F24_C659,
    0xA317_237C,
    0x066A_5A8F,
    0x0048_0E37,
    0x76BD_10F1,
];
pub const FLAG_CODE_TEXT: u32 = 0x2;

/// One object of a package.
#[derive(Clone, Debug, PartialEq)]
pub struct Object {
    pub kind: u32,
    /// Its name's hash, which the code finds it by.
    pub hash: u32,
    pub guid: u32,
    pub flags: u32,
    /// Its resource: the texture or the font.
    pub resource: Option<usize>,
    pub parent: Option<u32>,
    /// `FEObjData`, as words.
    pub data: Vec<u32>,
    /// A string's text as the package holds it, its label's hash, and how
    /// it is laid out.
    pub text: String,
    pub label_hash: Option<u32>,
    pub justification: u32,
    pub leading: i32,
    pub max_width: u32,
    /// A string's buffer in characters with its NUL (`Sb`, the FEString's
    /// `+0x68` once loaded): what the original's printf cuts its text to
    /// ([`printed`]); 0 where the package gives none.
    pub buffer: u32,
    pub scripts: Vec<Script>,
    /// `MsgR`: what it does on each message ([`Package::deliver`]).
    pub responses: Vec<Response>,
    pub children: Vec<usize>,
    /// How it stands after `Init` ([`Object::init_state`]), at least 17
    /// words, and its own matrix from those words: the package as stored
    /// (`SA`), for a reader of the stored state and the probes.
    pub init_words: Vec<u32>,
    pub init_matrix: Matrix,
    /// How it stands once the package's init and open broadcast have run
    /// ([`Package::rest`]), at least 17 words, and its matrix: the PC's
    /// resting picture but for flag `0x40` (`0x51C860`). What the screens
    /// draw ([`quads`]), and what a script the code runs starts from
    /// ([`Object::scripted_at`]); both fixed once the package is read.
    pub rest_words: Vec<u32>,
    pub rest_matrix: Matrix,
}

impl Object {
    pub fn script(&self, id: u32) -> Option<&Script> {
        self.scripts.iter().find(|script| script.id == id)
    }

    /// The words after `script` at `t` ms over the object's own, every
    /// track written, as the load evaluates `Init` (`0x541F60` a track; no
    /// alpha gate). A screen's `Change::script` is [`Object::scripted_at`];
    /// the tick's gated evaluation is [`apply`].
    pub fn state_at(&self, script: &Script, t: f32) -> Vec<u32> {
        let mut words = self.data.clone();
        for track in &script.tracks {
            let (Some(offset), false) = (track.offset, track.base.is_empty()) else {
                continue;
            };
            for (k, value) in track.value_at(t).into_iter().enumerate() {
                if let Some(word) = words.get_mut(offset + k) {
                    *word = value;
                }
            }
        }
        words
    }

    /// The words after `script` at `t` ms as the screens draw a script the
    /// code runs (`0x5178B0`, then the tick's `0x541DB0`): over the rest
    /// ([`Object::rest_words`]) through [`apply`]'s alpha-0 gate, so a
    /// script with no colour track leaves a hidden object hidden and one
    /// that zeroes the alpha moves nothing. A loop goes round (`0x54CE60`).
    /// A chain is not followed: a screen's `t` is within the script, or past
    /// its end to hold it there.
    pub fn scripted_at(&self, script: &Script, t: f32) -> Vec<u32> {
        let mut words = self.rest_words.clone();
        apply(&mut words, script, script.looped(t));
        words
    }

    /// The words after `Init` at its first key: how the object stands.
    pub fn init_state(&self) -> Vec<u32> {
        match self.script(SCRIPT_INIT) {
            Some(script) => self.state_at(script, 0.0),
            None => self.data.clone(),
        }
    }
}

/// `0x541DB0`: `script` at `t` ms written over `words`, as the tick
/// evaluates it. Track 0 is written first when it writes word 0 (it is the
/// colour track in every script that has one); then, only if the alpha
/// (word 3) is not 0, every track, track 0 again. So a script that zeroes
/// the alpha (`HIDE`, `HIDDEN`, a fade's first keys) moves and resizes
/// nothing, and one with no colour track does nothing to an object already
/// at alpha 0. `0x5354F0`'s static bit only skips a rewrite of the same
/// value. A track past the words grows them, as the object's data is the
/// type's whole size in the original.
pub fn apply(words: &mut Vec<u32>, script: &Script, t: f32) {
    fn write(words: &mut Vec<u32>, track: &Track, t: f32) {
        let (Some(offset), false) = (track.offset, track.base.is_empty()) else {
            return;
        };
        for (k, value) in track.value_at(t).into_iter().enumerate() {
            if words.len() <= offset + k {
                words.resize(offset + k + 1, 0);
            }
            words[offset + k] = value;
        }
    }
    if let Some(first) = script
        .tracks
        .first()
        .filter(|track| track.offset == Some(0))
    {
        write(words, first, t);
    }
    if words.get(3).copied().unwrap_or(0) == 0 {
        return;
    }
    for track in &script.tracks {
        write(words, track, t);
    }
}

/// `0x51B0B0`: an object's colour word `k` under its parent's. The original
/// multiplies them as signed numbers and holds neither to a byte; an image
/// and a string take the alpha's low byte as it falls (`0x536BB1`,
/// `0x51C1FE`), so `HUD_Drift`'s shift light, whose `Pulse` goes from alpha
/// 200 to -55, stays lit but for the crossing. The three colours are held to
/// 0..255 (ours: past it theirs would spill into the next).
fn tint(k: usize, word: u32, parent: u32) -> u32 {
    if k == 3 {
        ((word as i32).wrapping_mul(parent as i32).wrapping_add(128) >> 8) as u32
    } else {
        ((word as i32).clamp(0, 255) as u32 * parent + 128) >> 8
    }
}

/// Where [`settle`] left an object.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settled {
    /// The script current at rest (`obj+0x54`).
    pub script: u32,
    /// Whether it still runs: a loop, a ping-pong or a cycle of chains that
    /// takes time. Held at its t = 0 (a design ruling, a static settle).
    pub animated: bool,
    /// The scripts it went through, `start` first; a cycle's re-entered
    /// script last again.
    pub walk: Vec<u32>,
}

/// `start` made current at t = 0 (`0x5178B0`, `0x517720`) and ticked to its
/// rest over `words` (`0x54CE60`), with no time passing between scripts:
/// - it is evaluated at 0;
/// - at its end with a chain, it is evaluated once more at its end and the
///   chain becomes current and is evaluated at 0 (the dt-0 tick of the
///   package's init does this for a zero-length `Init`);
/// - at its end without one, flags & 3 decide: a stop holds t = length + 1
///   and is evaluated there; a loop or a ping-pong with a length runs on,
///   held here at t = 0 and reported animated; with no length it holds 0;
/// - a chain back to a script already walked (the masters' `HIDDEN` chains
///   to itself and is re-applied every frame) ends the walk where it
///   re-enters, animated when the cycle takes time.
pub fn settle(words: &mut Vec<u32>, object: &Object, start: &Script) -> Settled {
    let mut script = start;
    let mut walk = vec![script.id];
    apply(words, script, 0.0);
    loop {
        if let Some(next) = script.chain.and_then(|id| object.script(id)) {
            apply(words, script, script.length as f32);
            apply(words, next, 0.0);
            let cycle = walk.iter().position(|&id| id == next.id);
            walk.push(next.id);
            if let Some(at) = cycle {
                let animated = walk[at..walk.len() - 1]
                    .iter()
                    .filter_map(|&id| object.script(id))
                    .any(|script| script.length > 0);
                return Settled {
                    script: next.id,
                    animated,
                    walk,
                };
            }
            script = next;
            continue;
        }
        let animated = match script.flags & 3 {
            1 | 2 => script.length > 0,
            _ => {
                apply(words, script, script.length as f32 + 1.0);
                false
            }
        };
        return Settled {
            script: script.id,
            animated,
            walk,
        };
    }
}

/// An object as the package's init and open broadcast leave it
/// ([`Package::rest`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rest {
    pub words: Vec<u32>,
    /// The script current at rest; `None` with no `Init`.
    pub script: Option<u32>,
    pub animated: bool,
    /// Each settle it went through: 0 and `Init`'s walk first, then each
    /// message whose response set a script, with that script's walk.
    pub walks: Vec<(u32, Vec<u32>)>,
}

/// Which package one is, for the screens kept of it ([`QuadsCache`], ours):
/// a number no other has had, so a package read where another stood is not
/// taken for it. It is no part of what a package holds: all are equal.
#[derive(Clone, Copy, Debug)]
pub struct Serial(u64);

impl Default for Serial {
    fn default() -> Self {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        Self(NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
    }
}

impl PartialEq for Serial {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

/// A package.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Package {
    pub serial: Serial,
    pub name: String,
    pub resources: Vec<Resource>,
    pub objects: Vec<Object>,
    /// The objects with no parent, in package order.
    pub roots: Vec<usize>,
    /// Each resource's `feng_hash` of its name less the extension: a
    /// string's font, as [`quads`] looks it up.
    pub font_hashes: Vec<u32>,
    /// `Targ`'s `Mt` rows: the objects (guids, in order) a message is
    /// delivered to (`+0x6C`, `+0x70`).
    pub targets: KeyMap<u32, Vec<u32>>,
    /// `PkgR`: the package's own responses (`+0x5C`), run before the
    /// targets' (`0x541FC0`). They only send messages: a set script needs
    /// an object (`0x52C7C0`).
    pub responses: Vec<Response>,
    /// Whether it holds a coloured image, which draws its four colours
    /// whatever its parents' alpha ([`quads`] walks such a package under an
    /// object at alpha 0): the four loading screens'.
    pub coloured_images: bool,
}

impl Package {
    /// Every object in the order the original draws a frame's
    /// ([`drawn_before`]), at rest: for the pieces drawn by hand, whose
    /// places among the package's are fixed once it is read.
    pub fn drawing_order(&self) -> Vec<usize> {
        fn visit(package: &Package, index: usize, z: f32, out: &mut Vec<(f32, usize)>) {
            let object = &package.objects[index];
            let z = z + float(&object.rest_words, 9);
            out.push((z, index));
            for &child in &object.children {
                visit(package, child, z, out);
            }
        }
        let mut found = Vec::with_capacity(self.objects.len());
        for &root in &self.roots {
            visit(self, root, 0.0, &mut found);
        }
        let mut order: Vec<usize> = (0..found.len()).collect();
        order.sort_by(|&a, &b| drawn_before((found[a].0, a), (found[b].0, b)));
        order.into_iter().map(|at| found[at].1).collect()
    }

    pub fn parse(body: &[u8]) -> Self {
        let mut package = Package::default();
        let mut names: &[u8] = &[];
        walk(body, 0, body.len(), &mut |id, start, end| {
            let payload = &body[start..end];
            match id {
                PKHD => {
                    let name_length = u32_at(payload, 16).unwrap_or(0) as usize;
                    if let Some(name) = payload.get(0x18..0x18 + name_length) {
                        package.name = c_string(name);
                    }
                }
                RSNM => names = payload,
                RSRQ => {
                    let count = u32_at(payload, 0).unwrap_or(0) as usize;
                    for index in 0..count {
                        let at = 4 + 0x18 * index;
                        let (Some(offset), Some(kind)) =
                            (u32_at(payload, at + 4), u32_at(payload, at + 8))
                        else {
                            break;
                        };
                        let name = names
                            .get(offset as usize..)
                            .map(c_string)
                            .unwrap_or_default();
                        package.resources.push(Resource { name, kind });
                    }
                }
                FOBJ => {
                    let mut object = Object {
                        kind: 0,
                        hash: 0,
                        guid: 0,
                        flags: 0,
                        resource: None,
                        parent: None,
                        data: Vec::new(),
                        text: String::new(),
                        label_hash: None,
                        justification: 0,
                        leading: 0,
                        max_width: 0,
                        buffer: 0,
                        scripts: Vec::new(),
                        responses: Vec::new(),
                        children: Vec::new(),
                        init_words: Vec::new(),
                        init_matrix: IDENTITY,
                        rest_words: Vec::new(),
                        rest_matrix: IDENTITY,
                    };
                    walk(body, start, end, &mut |inner, from, to| {
                        let data = &body[from..to];
                        match inner {
                            OBJD => parse_objd(data, &mut object),
                            SCRP => object.scripts.push(parse_script(data)),
                            MSGR => object.responses = parse_responses(data),
                            _ => {}
                        }
                    });
                    package.objects.push(object);
                }
                TARG => {
                    for (tag, row) in tags(payload) {
                        let words = row
                            .chunks_exact(4)
                            .map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
                            .collect::<Vec<_>>();
                        if let (b"Mt", Some((&message, guids))) = (&tag, words.split_first()) {
                            package
                                .targets
                                .entry(message)
                                .or_default()
                                .extend_from_slice(guids);
                        }
                    }
                }
                PKGR => package.responses = parse_responses(payload),
                _ => {}
            }
        });
        let by_guid = package
            .objects
            .iter()
            .enumerate()
            .map(|(index, object)| (object.guid, index))
            .collect::<HashMap<_, _>>();
        for index in 0..package.objects.len() {
            match package.objects[index].parent {
                None => package.roots.push(index),
                Some(parent) => {
                    if let Some(&at) = by_guid.get(&parent) {
                        package.objects[at].children.push(index);
                    }
                }
            }
        }
        for object in &mut package.objects {
            let mut words = object.init_state();
            if words.len() < 17 {
                words.resize(17, 0);
            }
            object.init_matrix = local_matrix(&words);
            object.init_words = words;
        }
        for (index, rest) in package.rest().into_iter().enumerate() {
            let object = &mut package.objects[index];
            let mut words = rest.words;
            if words.len() < 17 {
                words.resize(17, 0);
            }
            object.rest_matrix = local_matrix(&words);
            object.rest_words = words;
        }
        package.font_hashes = package
            .resources
            .iter()
            .map(|resource| feng_hash(font_stem(&resource.name)))
            .collect();
        package.coloured_images = package
            .objects
            .iter()
            .any(|object| object.kind == kind::COLOURED_IMAGE);
        package
    }

    /// The objects named `name` (`feng_hash`), in package order.
    pub fn named(&self, name: &str) -> Vec<usize> {
        let hash = feng_hash(name);
        (0..self.objects.len())
            .filter(|&index| self.objects[index].hash == hash)
            .collect()
    }

    /// How every object stands once the package is initialised and its
    /// screen open, as `0x54E4A0` and the first frames leave it:
    /// 1. [`Package::settle_init`], the load's `Init` and the dt-0 tick;
    /// 2. the open broadcast ([`Package::open_messages`]), each message
    ///    delivered in time order ([`Package::deliver`]).
    ///
    /// Static, once a package (a design ruling): what is animated is
    /// held at its t = 0, and transitions are not run. Flag `0x40`'s hide
    /// (`0x51C860`, after the screen's constructor) is not applied here.
    pub fn rest(&self) -> Vec<Rest> {
        let mut rests = self.settle_init();
        for (_, message) in self.open_messages(&rests) {
            self.deliver(&mut rests, message);
        }
        rests
    }

    /// Every object's `Init` as the load leaves it (`0x5554A0`: current at
    /// t = 0, every track written, `0x541F60`), then ticked once with dt = 0
    /// by the package's init (`0x54E4A0`, `0x54D190`) and on: run to its
    /// rest through its chain ([`settle`]).
    pub fn settle_init(&self) -> Vec<Rest> {
        self.objects
            .iter()
            .map(|object| {
                let mut words = object.init_state();
                match object.script(SCRIPT_INIT) {
                    Some(init) => {
                        let settled = settle(&mut words, object, init);
                        Rest {
                            words,
                            script: Some(settled.script),
                            animated: settled.animated,
                            walks: vec![(0, settled.walk)],
                        }
                    }
                    None => Rest {
                        words,
                        ..Rest::default()
                    },
                }
            })
            .collect()
    }

    /// The open broadcast: the messages the scripts of every object's
    /// `Init` walk send to every package (target 0) or their own
    /// (`0xFFFFFFFC`), as `(ms from the open, message)` in time order, a tie
    /// in package order. An event fires only within its script
    /// (`0x534C70`, `[from, length]`); a script's events count from where
    /// the walk reached it. A screen opens this way: its Event Handler's
    /// `Init` (length 0) chains to `CALL`, which broadcasts `0xBDFD2DF9`
    /// at 0 ms (320 on `UI_PostRaceResults` and `UI_ReplayControl`).
    pub fn open_messages(&self, rests: &[Rest]) -> Vec<(u32, u32)> {
        let mut out = Vec::new();
        for (object, rest) in self.objects.iter().zip(rests) {
            let Some((_, walk)) = rest.walks.first() else {
                continue;
            };
            let mut walked: Vec<u32> = Vec::new();
            let mut at = 0u32;
            for &id in walk {
                if walked.contains(&id) {
                    break;
                }
                walked.push(id);
                let Some(script) = object.script(id) else {
                    break;
                };
                for event in &script.events {
                    let broadcast = (event.target == TARGET_ALL && event.message != MESSAGE_FOCUS)
                        || event.target == TARGET_PACKAGE;
                    if broadcast && event.time <= script.length {
                        out.push((at + event.time, event.message));
                    }
                }
                at += script.length;
            }
        }
        out.sort_by_key(|&(time, _)| time);
        out
    }

    /// `message` delivered to this package as `0x541FC0` does: the
    /// package's own responses (which only send messages, not followed
    /// here), then each object `Targ` lists for it, in order, runs its first
    /// response to it (`0x5367E0`). Of the commands (`0x52C7C0`) a set
    /// script settles that script from the object's rest; `0x300`,
    /// `0x301` and `0x500` skip by the current script (`0x504490`); sends
    /// and focus are not followed (the shipped open responses hold none).
    pub fn deliver(&self, rests: &mut [Rest], message: u32) {
        let Some(guids) = self.targets.get(&message) else {
            return;
        };
        let by_guid = self
            .objects
            .iter()
            .enumerate()
            .map(|(index, object)| (object.guid, index))
            .collect::<KeyMap<_, _>>();
        for guid in guids {
            let Some(&index) = by_guid.get(guid) else {
                continue;
            };
            let object = &self.objects[index];
            let Some(response) = object.responses.iter().find(|r| r.message == message) else {
                continue;
            };
            let rest = &mut rests[index];
            let commands = &response.commands;
            let mut at = 0;
            while at < commands.len() {
                let command = commands[at];
                match command.id {
                    COMMAND_SET_SCRIPT => {
                        if let Some(script) = object.script(command.param) {
                            let settled = settle(&mut rest.words, object, script);
                            rest.script = Some(settled.script);
                            rest.animated = settled.animated;
                            rest.walks.push((message, settled.walk));
                        }
                    }
                    COMMAND_IF_SCRIPT if rest.script != Some(command.param) => {
                        at = skip_block(commands, at)
                    }
                    COMMAND_IF_NOT_SCRIPT if rest.script == Some(command.param) => {
                        at = skip_block(commands, at)
                    }
                    COMMAND_ELSE => at = skip_block(commands, at),
                    _ => {}
                }
                at += 1;
            }
        }
    }
}

fn parse_objd(bytes: &[u8], object: &mut Object) {
    for (tag, payload) in tags(bytes) {
        match &tag {
            b"Ot" => object.kind = u32_at(payload, 0).unwrap_or(0),
            b"Oh" => object.hash = u32_at(payload, 0).unwrap_or(0),
            b"OP" => {
                object.guid = u32_at(payload, 0).unwrap_or(0);
                object.flags = u32_at(payload, 8).unwrap_or(0);
                let resource = u16_at(payload, 12).map(|value| value as i16).unwrap_or(-1);
                object.resource = (resource >= 0).then_some(resource as usize);
            }
            b"PA" => object.parent = u32_at(payload, 0),
            b"SA" => {
                object.data = payload
                    .chunks_exact(4)
                    .map(|word| u32::from_le_bytes([word[0], word[1], word[2], word[3]]))
                    .collect()
            }
            b"St" => {
                let units = payload
                    .chunks_exact(2)
                    .map(|pair| u16::from_le_bytes([pair[0], pair[1]]))
                    .take_while(|&unit| unit != 0)
                    .collect::<Vec<_>>();
                object.text = String::from_utf16_lossy(&units);
            }
            b"Sj" => object.justification = u32_at(payload, 0).unwrap_or(0),
            b"Sl" => object.leading = i32_at(payload, 0).unwrap_or(0),
            b"Sw" => object.max_width = u32_at(payload, 0).unwrap_or(0),
            b"Sb" => object.buffer = u32_at(payload, 0).unwrap_or(0),
            b"SH" => object.label_hash = u32_at(payload, 0),
            _ => {}
        }
    }
}

/// `text` as the original's printf into a string object leaves it
/// (`0x537B80`, `0x542600` through `0x537B30`): formatted into a 1024-byte
/// scratch, then cut at the object's buffer less its NUL (`+0x68`, under
/// `0x400`) before it is set, so a printed string never grows its buffer
/// (a direct set does, `0x532670`). Uncut without an object or a buffer.
pub fn printed(object: Option<&Object>, text: &str) -> String {
    match object.map(|object| object.buffer as usize) {
        Some(buffer @ 1..0x400) => text.chars().take(buffer - 1).collect(),
        _ => text.to_string(),
    }
}

/// `FEObjData` read as floats: `word as f32 bits`.
pub fn float(words: &[u32], index: usize) -> f32 {
    words.get(index).map_or(0.0, |&word| f32::from_bits(word))
}

/// A row-vector 4x4 matrix, `v * m`.
pub type Matrix = [f32; 16];

pub const IDENTITY: Matrix = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// `a * b`: `a` applies first.
pub fn multiply(a: &Matrix, b: &Matrix) -> Matrix {
    std::array::from_fn(|at| {
        let (i, j) = (at / 4, at % 4);
        (0..4).map(|k| a[i * 4 + k] * b[k * 4 + j]).sum()
    })
}

pub fn translation(x: f32, y: f32, z: f32) -> Matrix {
    let mut m = IDENTITY;
    m[12] = x;
    m[13] = y;
    m[14] = z;
    m
}

pub fn scale(x: f32, y: f32, z: f32) -> Matrix {
    let mut m = IDENTITY;
    m[0] = x;
    m[5] = y;
    m[10] = z;
    m
}

/// `0x4FD980`: a quaternion (x, y, z, w) as a row-vector matrix.
pub fn rotation(q: [f32; 4]) -> Matrix {
    let [x, y, z, w] = q;
    let (x2, y2, z2) = (x + x, y + y, z + z);
    let mut m = IDENTITY;
    m[0] = 1.0 - y2 * y - z2 * z;
    m[4] = y2 * x - z2 * w;
    m[8] = y2 * w + z2 * x;
    m[1] = z2 * w + y2 * x;
    m[5] = 1.0 - x2 * x - z2 * z;
    m[9] = z2 * y - x2 * w;
    m[2] = z2 * x - y2 * w;
    m[6] = x2 * w + z2 * y;
    m[10] = 1.0 - x2 * x - y2 * y;
    m
}

/// A point through `m`, x and y.
pub fn transform(m: &Matrix, x: f32, y: f32) -> [f32; 2] {
    [x * m[0] + y * m[4] + m[12], x * m[1] + y * m[5] + m[13]]
}

/// An object's own matrix (`0x51B0B0`): `S(size) T(-pivot) R T(pivot)
/// T(position)`, the pivot only around a rotation.
pub fn local_matrix(words: &[u32]) -> Matrix {
    let f = |k: usize| float(words, k);
    let pivot = [f(4), f(5), f(6)];
    let position = [f(7), f(8), f(9)];
    let q = [f(10), f(11), f(12), f(13)];
    let mut m = scale(f(14), f(15), f(16));
    let rotated = !(q[0] == 0.0 && q[1] == 0.0 && q[2] == 0.0 && q[3] == 1.0);
    if rotated {
        let pivoted = pivot.iter().any(|v| v.abs() > 0.0);
        if pivoted {
            m = multiply(&m, &translation(-pivot[0], -pivot[1], -pivot[2]));
        }
        m = multiply(&m, &rotation(q));
        if pivoted {
            m = multiply(&m, &translation(pivot[0], pivot[1], pivot[2]));
        }
    }
    multiply(&m, &translation(position[0], position[1], position[2]))
}

// ---------------------------------------------------------------------------
// Fonts
// ---------------------------------------------------------------------------

/// One glyph of a font.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Glyph {
    pub code: u16,
    pub width: u8,
    pub height: u8,
    pub x: u16,
    pub y: u16,
    pub x_offset: i8,
    pub y_offset: i8,
    pub kern_count: u8,
    pub kern_index: u16,
    pub advance: i16,
}

/// A font (`0x30201`, `FNTF`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Font {
    pub name: String,
    /// The glyph texture's name.
    pub texture: String,
    pub line_height: i32,
    pub texture_size: [u32; 2],
    pub glyphs: KeyMap<u16, Glyph>,
    /// `feng_hash` of the texture's name.
    pub texture_hash: u32,
    /// (previous character, amount, this glyph's).
    pub kerns: Vec<(i16, i8, u8)>,
    /// The original's own shift and leading for the font ([`FontOffset`]).
    pub offset: FontOffset,
}

/// What `0x51BDC0` sets on a font from `0x7F918C`'s table, by its whole
/// name's hash: `+0x28`, added to every glyph's top (`0x51BFC0`), and
/// `+0x2C`, multiplying the object's leading (`0x51C110`: `fild
/// [esi+0x70]`, `fmul [edi+0x2C]`). Korean's and Chinese's two fonts are
/// in it: their glyphs' offsets are from the baseline (Korean's 21-point
/// `O` at -16, the Latin font's at 6), the shift puts them back on the
/// line. Every other font: 0 and 1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FontOffset {
    pub y: f32,
    pub leading_scale: f32,
}

impl Default for FontOffset {
    fn default() -> Self {
        FontOffset {
            y: 0.0,
            leading_scale: 1.0,
        }
    }
}

/// `0x7F918C`'s four rows, read from the reference executable (the
/// executable is canon): a font's whole name, its `+0x28` and `+0x2C`.
pub const FONT_OFFSETS: [(&str, f32, f32); 4] = [
    ("CONDUITMDITC_TT14I_KOREAN", 18.0, 2.0),
    ("CONDUITMDITC_TT21I_KOREAN", 21.5, 2.0),
    ("CONDUITMDITC_TT14I_CHINESE", 18.0, 1.0),
    ("CONDUITMDITC_TT21I_CHINESE", 23.0, 1.0),
];

impl FontOffset {
    /// The row for a font's whole name (`0x505450`'s hash, case folded).
    pub fn of(name: &str) -> Self {
        let hash = feng_hash(name);
        FONT_OFFSETS
            .iter()
            .find(|(each, _, _)| feng_hash(each) == hash)
            .map_or_else(FontOffset::default, |&(_, y, leading_scale)| FontOffset {
                y,
                leading_scale,
            })
    }
}

impl Font {
    /// A `0x30201` chunk's payload: a `0x100`-byte name, a `0x100`-byte
    /// texture name, then `FNTF`.
    pub fn parse(body: &[u8]) -> Option<Self> {
        let name = c_string(body.get(..0x100)?);
        let texture = c_string(body.get(0x100..0x200)?);
        let table = body.get(0x200..)?;
        if !table.starts_with(b"FNTF") {
            return None;
        }
        let glyph_count = usize::from(u16_at(table, 10)?);
        let flags = u32_at(table, 0x0C)?;
        let glyph_offset = u32_at(table, 0x14)? as usize;
        let kern_offset = u32_at(table, 0x18)? as usize;
        let line_height = i32_at(table, 0x24)?;
        let u_scale = f32::from_bits(u32_at(table, 0x40)?);
        let v_scale = f32::from_bits(u32_at(table, 0x44)?);
        let size = |scale: f32| {
            if scale > 0.0 {
                (1.0 / scale).round() as u32
            } else {
                0
            }
        };
        let record = if flags & 0x40000 != 0 { 16 } else { 12 };
        let mut glyphs = KeyMap::default();
        for index in 0..glyph_count {
            let at = glyph_offset + record * index;
            let g = table.get(at..at + record)?;
            let glyph = Glyph {
                code: u16_at(g, 0)?,
                width: g[2],
                height: g[3],
                x: u16_at(g, 4)?,
                y: u16_at(g, 6)?,
                x_offset: g[9] as i8,
                y_offset: g[10] as i8,
                kern_count: g[11],
                kern_index: if record == 16 { u16_at(g, 12)? } else { 0 },
                advance: if record == 16 {
                    u16_at(g, 14)? as i16
                } else {
                    i16::from(g[8])
                },
            };
            glyphs.insert(glyph.code, glyph);
        }
        // The kerning table at `+0x18`, which the original reads only
        // through a glyph's own count (`0x6F45F0`, `+0xB`). An offset of 0
        // is a font without one: the Korean, Chinese and Japanese fonts'
        // (`conduitmditc_tt14i_korean` and the rest), whose glyphs kern
        // none and whose word at 0 is `FNTF` itself, which read as a count
        // was 1.18 billion steps a font, about 2.7 s here and minutes on
        // the device (run 0345's language question, stopped at Korean).
        // The count is held to the entries the table has room for.
        let kern_count = if kern_offset == 0 {
            0
        } else {
            let room = table.len().saturating_sub(kern_offset.saturating_add(4)) / 4;
            (u32_at(table, kern_offset).unwrap_or(0) as usize).min(room)
        };
        let kerns = (0..kern_count)
            .filter_map(|index| {
                let at = kern_offset + 4 + 4 * index;
                Some((
                    u16_at(table, at)? as i16,
                    *table.get(at + 2)? as i8,
                    *table.get(at + 3)?,
                ))
            })
            .collect();
        Some(Font {
            offset: FontOffset::of(&name),
            name,
            texture_hash: feng_hash(&texture),
            texture,
            line_height,
            texture_size: [size(u_scale), size(v_scale)],
            glyphs,
            kerns,
        })
    }

    /// `0x6F45F0`: the kerning of `glyph` after `previous`.
    pub fn kern(&self, glyph: &Glyph, previous: u16) -> i32 {
        (0..usize::from(glyph.kern_count))
            .filter_map(|k| self.kerns.get(usize::from(glyph.kern_index) + k))
            .find(|(prev, _, _)| *prev as i32 == i32::from(previous))
            .map_or(0, |(_, amount, _)| i32::from(*amount))
    }

    /// [`Font::layout`]'s glyphs for `text`, kept from an earlier frame
    /// when the same font laid out the same string the same way: the layout
    /// is the same every time, and rebuilding it (its wrap a string per
    /// word) was much of the HUD's cost in the drift race (REPORT-cpu 2.5).
    pub fn with_layout<R>(
        &self,
        text: &str,
        justification: u32,
        leading: i32,
        max_width: u32,
        use_glyphs: impl FnOnce(&[(Glyph, f32, f32)]) -> R,
    ) -> R {
        struct Laid {
            font: (u32, i32, usize, usize),
            text: String,
            way: (u32, i32, u32),
            glyphs: Vec<(Glyph, f32, f32)>,
        }
        thread_local! {
            static LAID: std::cell::RefCell<(KeyMap<u64, Vec<Laid>>, usize)> =
                std::cell::RefCell::new((KeyMap::default(), 0));
        }
        /// Laid strings kept before all are let go.
        const MOST: usize = 512;
        let key = {
            use std::hash::Hasher;
            let mut hasher = KeyHasher::default();
            hasher.write_u32(self.texture_hash);
            hasher.write_u32(self.line_height as u32);
            hasher.write_u32(justification);
            hasher.write_u32(leading as u32);
            hasher.write_u32(max_width);
            hasher.write(text.as_bytes());
            hasher.finish()
        };
        let font = (
            self.texture_hash,
            self.line_height,
            self.glyphs.len(),
            self.kerns.len(),
        );
        let way = (justification, leading, max_width);
        LAID.with(|laid| {
            let mut laid = laid.borrow_mut();
            let found = laid.0.get(&key).and_then(|bucket| {
                bucket
                    .iter()
                    .position(|each| each.text == text && each.way == way && each.font == font)
            });
            let at = match found {
                Some(at) => at,
                None => {
                    if laid.1 >= MOST {
                        laid.0.clear();
                        laid.1 = 0;
                    }
                    laid.1 += 1;
                    let glyphs = self.layout(text, justification, leading, max_width);
                    let bucket = laid.0.entry(key).or_default();
                    bucket.push(Laid {
                        font,
                        text: text.to_string(),
                        way,
                        glyphs,
                    });
                    bucket.len() - 1
                }
            };
            use_glyphs(&laid.0[&key][at].glyphs)
        })
    }

    /// A one-line string's width in the font's own pixels, as it lays out.
    pub fn text_width(&self, text: &str) -> f32 {
        self.line_width(&text.chars().map(|c| c as u32 as u16).collect::<Vec<_>>())
    }

    fn line_width(&self, line: &[u16]) -> f32 {
        let mut x = 0i32;
        let mut previous = None;
        for &c in line {
            let Some(glyph) = self.glyphs.get(&c) else {
                continue;
            };
            if let Some(previous) = previous {
                x += self.kern(glyph, previous);
            }
            x += i32::from(glyph.advance);
            previous = Some(c);
        }
        x as f32
    }

    /// `0x51C110`: a string's glyphs and where each goes, in the string's
    /// own pixels: `^` breaks a line, `$...$` escapes are skipped
    /// (`0x50BAC0`), lines wrap at `max_width` on spaces (`0x50BCE0`);
    /// justification 1 centres across, 2 right, 4 centres down, 8 bottom.
    /// A line steps the leading times the font's [`FontOffset`] scale,
    /// truncated, and the line height; every glyph sits the font's shift
    /// lower (`0x51BFC0`). The height it centres or bottoms on: a string
    /// centred either way (`& 5`) its lines, wrapped, each a scaled leading
    /// and a line high (`0x50C080`); any other its breaks' steps and one
    /// line (`0x50BF40`), wrapping not counted.
    pub fn layout(
        &self,
        text: &str,
        justification: u32,
        leading: i32,
        max_width: u32,
    ) -> Vec<(Glyph, f32, f32)> {
        let scale = self.offset.leading_scale;
        let leading_px = (leading as f32 * scale) as i32;
        let step = (leading_px + self.line_height) as f32;
        let mut lines: Vec<Vec<u16>> = Vec::new();
        let mut breaks = 0usize;
        for raw in text.split(['^', '\n']) {
            breaks += 1;
            let mut plain = String::new();
            let mut rest = raw;
            while let Some(at) = rest.find('$') {
                let after = &rest[at + 1..];
                match after.find('$') {
                    Some(close) if close > 0 => {
                        plain.push_str(&rest[..at]);
                        rest = &after[close + 1..];
                    }
                    _ => {
                        plain.push_str(&rest[..=at]);
                        rest = after;
                    }
                }
            }
            plain.push_str(rest);
            let units = |s: &str| -> Vec<u16> {
                s.chars()
                    .map(|c| if c == '\u{a0}' { 32 } else { c as u32 as u16 })
                    .collect()
            };
            if max_width > 0 {
                let mut current = String::new();
                for word in plain.split(' ') {
                    let candidate = if current.is_empty() {
                        word.to_string()
                    } else {
                        format!("{current} {word}")
                    };
                    if !current.is_empty() && self.line_width(&units(&candidate)) > max_width as f32
                    {
                        lines.push(units(&current));
                        current = word.to_string();
                    } else {
                        current = candidate;
                    }
                }
                lines.push(units(&current));
            } else {
                lines.push(units(&plain));
            }
        }
        let total = if justification & 5 != 0 {
            (leading as f32 * scale + self.line_height as f32) * lines.len() as f32
        } else {
            step * breaks as f32 - leading_px as f32
        };
        let mut y = if justification & 4 != 0 {
            -total * 0.5
        } else if justification & 8 != 0 {
            -total
        } else {
            0.0
        };
        let mut out = Vec::new();
        for line in &lines {
            let width = self.line_width(line);
            let mut x = if justification & 1 != 0 {
                -width * 0.5
            } else if justification & 2 != 0 {
                -width
            } else {
                0.0
            };
            let mut previous = None;
            for &c in line {
                let Some(glyph) = self.glyphs.get(&c) else {
                    previous = Some(c);
                    continue;
                };
                if let Some(previous) = previous {
                    x += self.kern(glyph, previous) as f32;
                }
                out.push((
                    *glyph,
                    x + f32::from(glyph.x_offset),
                    y + f32::from(glyph.y_offset) + self.offset.y,
                ));
                x += f32::from(glyph.advance);
                previous = Some(c);
            }
            y += step;
        }
        out
    }
}

/// Every font in a bundle's or language file's bytes, by `feng_hash` of its
/// name.
pub fn fonts(bytes: &[u8]) -> HashMap<u32, Font> {
    let mut out = HashMap::new();
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        if id == FONT_CHUNK {
            if let Some(font) = Font::parse(&bytes[start..end]) {
                out.entry(feng_hash(&font.name)).or_insert(font);
            }
        }
    });
    out
}

/// A language file's fonts, each filed under its name less the language
/// (`0x51BDC0`, `language::font_base_name`): Korean's
/// `conduitmditc_tt21i_korean` is found as `conduitmditc_tt21i`.
pub fn language_fonts(bytes: &[u8]) -> HashMap<u32, Font> {
    let mut out = HashMap::new();
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        if id == FONT_CHUNK {
            if let Some(font) = Font::parse(&bytes[start..end]) {
                let base = crate::language::font_base_name(&font.name);
                out.entry(feng_hash(base)).or_insert(font);
            }
        }
    });
    out
}

/// The fonts the front end draws in: GLOBALA's, the language file's over
/// them. The original puts each font it loads at its list's head
/// (`0x51BD70` searches from there) and loads the language's after
/// GLOBALA's, so Korean's `conduitmditc_tt21i_korean` stands in for
/// GLOBALA's `conduitmditc_tt21i`.
pub fn fonts_with_language(globala: &[u8], language: &[u8]) -> HashMap<u32, Font> {
    let mut out = fonts(globala);
    out.extend(language_fonts(language));
    out
}

// ---------------------------------------------------------------------------
// Textures
// ---------------------------------------------------------------------------

/// A front-end texture as RGBA, with its pack's blend byte (`+0x56`: 0
/// opaque, 1 over, 2 added, 5 and 6 through the destination's alpha) and
/// alpha test (`+0x55`).
#[derive(Clone, Debug, PartialEq)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
    pub blend: u8,
    pub alpha_test: bool,
}

/// The TPK containers (`0xB3300000`) at a bundle's top level, which
/// `world_tpk` reads.
pub fn texture_packs(bundle: &[u8]) -> Vec<Vec<u8>> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bundle.len() {
        let (Some(id), Some(size)) = (u32_at(bundle, at), u32_at(bundle, at + 4)) else {
            break;
        };
        let end = at + 8 + size as usize;
        if end > bundle.len() {
            break;
        }
        if id == 0xB330_0000 {
            out.push(bundle[at..end].to_vec());
        }
        at = end;
    }
    out
}

/// [`texture_packs`] borrowed from the bundle, no copy: for a screen built
/// in a full heap (the relaunch's loading screen, run 0239's dump, out of
/// memory copying GLOBALB's packs and decoding `PC_LOAD`).
pub fn texture_pack_slices(bundle: &[u8]) -> Vec<&[u8]> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= bundle.len() {
        let (Some(id), Some(size)) = (u32_at(bundle, at), u32_at(bundle, at + 4)) else {
            break;
        };
        let end = at + 8 + size as usize;
        if end > bundle.len() {
            break;
        }
        if id == 0xB330_0000 {
            out.push(&bundle[at..end]);
        }
        at = end;
    }
    out
}

/// A texture out of a TPK container: RGBA whatever its format, P8 with its
/// palette's own alpha, A8R8G8B8 and X8R8G8B8 read raw.
pub fn pack_texture<P: AsRef<[u8]>>(packs: &[P], hash: u32) -> Option<Texture> {
    let (blend, alpha_test) = packs.iter().find_map(|bytes| {
        let tpk = crate::world_tpk::parse_world_tpk(bytes.as_ref()).ok()?;
        let entry = tpk.entry(hash)?;
        Some((entry.blend, entry.alpha_test != 0))
    })?;
    if let Some((w, h, rgba)) = crate::world_texture_decode::find_argb_in_packs(packs, hash) {
        return Some(Texture {
            width: u32::from(w),
            height: u32::from(h),
            rgba,
            blend,
            alpha_test,
        });
    }
    let decoded = crate::world_texture_decode::find_with_alpha_in_packs(packs, hash)?;
    let rgba = decoded.rgba_for_upload().ok()?.into_owned();
    Some(Texture {
        width: u32::from(decoded.width),
        height: u32::from(decoded.height),
        rgba,
        blend,
        alpha_test,
    })
}

/// [`pack_texture`] for many lookups in the same packs: each pack parsed
/// once, and each hash's packs listed, where `pack_texture` parses every
/// pack up to the one holding it three times a lookup. The front end's
/// boot looks up about 410 textures in 13 packs (`load_front_end`,
/// `tools/research-race-load/REPORT.md`).
pub struct PackIndex {
    tpks: Vec<Option<crate::world_tpk::WorldTpk>>,
    /// Each hash's packs, in the packs' order, with the entry's place.
    by_hash: HashMap<u32, Vec<(usize, usize)>>,
}

impl PackIndex {
    pub fn new<P: AsRef<[u8]>>(packs: &[P]) -> Self {
        let tpks = packs
            .iter()
            .map(|bytes| crate::world_tpk::parse_world_tpk(bytes.as_ref()).ok())
            .collect::<Vec<_>>();
        let mut by_hash = HashMap::<u32, Vec<(usize, usize)>>::new();
        for (pack, tpk) in tpks.iter().enumerate() {
            let Some(tpk) = tpk else { continue };
            for (at, entry) in tpk.entries.iter().enumerate() {
                let places = by_hash.entry(entry.hash).or_default();
                // `WorldTpk::entry` finds a pack's first entry of a hash.
                if !places.iter().any(|&(each, _)| each == pack) {
                    places.push((pack, at));
                }
            }
        }
        Self { tpks, by_hash }
    }

    /// [`pack_texture`] out of `packs`, the packs this index was made of.
    pub fn texture<P: AsRef<[u8]>>(&self, packs: &[P], hash: u32) -> Option<Texture> {
        let places = self.by_hash.get(&hash)?;
        let entry = |&(pack, at): &(usize, usize)| {
            let tpk = self.tpks.get(pack)?.as_ref()?;
            Some((packs.get(pack)?.as_ref(), tpk, tpk.entries.get(at)?))
        };
        let (_, _, first) = places.iter().find_map(entry)?;
        let (blend, alpha_test) = (first.blend, first.alpha_test != 0);
        let argb = places.iter().find_map(|place| {
            let (bytes, _, entry) = entry(place)?;
            crate::world_texture_decode::argb_entry(bytes, entry)
        });
        if let Some((w, h, rgba)) = argb {
            return Some(Texture {
                width: u32::from(w),
                height: u32::from(h),
                rgba,
                blend,
                alpha_test,
            });
        }
        let decoded = places.iter().find_map(|place| {
            let (bytes, tpk, entry) = entry(place)?;
            crate::world_texture_decode::with_alpha_entry(bytes, tpk, entry)
        })?;
        let rgba = decoded.rgba_for_upload().ok()?.into_owned();
        Some(Texture {
            width: u32::from(decoded.width),
            height: u32::from(decoded.height),
            rgba,
            blend,
            alpha_test,
        })
    }
}

/// The hash a pack keys `name` by: its own when a pack holds it; otherwise,
/// since a pack stores at most 23 characters of a name and keys by the full
/// one's hash, the entry whose stored name is `name`'s first 23.
pub fn texture_hash_named(packs: &[impl AsRef<[u8]>], name: &str) -> Option<u32> {
    let full = feng_hash(name);
    let clipped = &name[..name.len().min(23)];
    let mut by_name = None;
    for bytes in packs {
        let Ok(tpk) = crate::world_tpk::parse_world_tpk(bytes.as_ref()) else {
            continue;
        };
        if tpk.entry(full).is_some() {
            return Some(full);
        }
        by_name = by_name.or_else(|| {
            tpk.entries
                .iter()
                .find(|entry| entry.name.eq_ignore_ascii_case(clipped))
                .map(|entry| entry.hash)
        });
    }
    by_name
}

/// One texture of a packed table (`0x33310003`, `LanguageTextures.bin` and
/// `HUD_CustomTextures_nn.bin`): its hash and where its compressed block is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Packed {
    pub hash: u32,
    pub offset: usize,
    pub size: usize,
}

/// A file's packed textures (`fengtex.py`, `FENG.md` 2.1): 24-byte entries,
/// `u32 hash, u32 file offset, u32 compressed size, ...`.
pub fn packed_textures(bytes: &[u8]) -> Vec<Packed> {
    let mut out = Vec::new();
    walk(bytes, 0, bytes.len(), &mut |id, start, end| {
        if id != 0x3331_0003 {
            return;
        }
        for entry in bytes[start..end].chunks_exact(0x18) {
            let (Some(hash), Some(offset), Some(size)) =
                (u32_at(entry, 0), u32_at(entry, 4), u32_at(entry, 8))
            else {
                continue;
            };
            out.push(Packed {
                hash,
                offset: offset as usize,
                size: size as usize,
            });
        }
    });
    out
}

/// A packed texture decoded: its JDLZ block holds the image chain, its
/// palette, then its `0x7C` info record (the hash at `+0x24`) and `0x20`
/// platform record. `HUFF` blocks are not read.
pub fn packed_texture(bytes: &[u8], packed: &Packed) -> Option<Texture> {
    let block = bytes.get(packed.offset..packed.offset + packed.size)?;
    if !block.starts_with(b"JDLZ") {
        return None;
    }
    let blob = gizmo_nfs::compression::decompress(block).ok()?;
    let key = packed.hash.to_le_bytes();
    let found = blob.windows(4).rposition(|w| w == key)?;
    let info = found.checked_sub(0x24)?;
    let tail = blob.get(info..info + 0x9C)?;
    let width = usize::from(u16_at(tail, 0x44)?);
    let height = usize::from(u16_at(tail, 0x46)?);
    let (alpha_test, blend) = (tail[0x55] != 0, tail[0x56]);
    let format = u32_at(tail, 0x7C + 0x14)?;
    let chain = u32_at(tail, 0x38)? as usize;
    let data = &blob[..info];
    let texels = width * height;
    let rgba = match format {
        0x3154_5844 => gizmo_nfs::texture::dxt::decode_dxt1(data, width, height),
        0x3354_5844 => gizmo_nfs::texture::dxt::decode_dxt3(data, width, height),
        0x3554_5844 => gizmo_nfs::texture::dxt::decode_dxt5(data, width, height),
        0x15 | 0x16 => data
            .get(..texels * 4)?
            .chunks_exact(4)
            .flat_map(|t| [t[2], t[1], t[0], if format == 0x16 { 255 } else { t[3] }])
            .collect(),
        0x29 => {
            let palette = blob.get(chain..chain + 0x400)?;
            data.get(..texels)?
                .iter()
                .flat_map(|&index| {
                    let c = &palette[usize::from(index) * 4..usize::from(index) * 4 + 4];
                    [c[2], c[1], c[0], c[3]]
                })
                .collect()
        }
        _ => return None,
    };
    (rgba.len() == texels * 4).then_some(Texture {
        width: width as u32,
        height: height as u32,
        rgba,
        blend,
        alpha_test,
    })
}

// ---------------------------------------------------------------------------
// What a screen draws
// ---------------------------------------------------------------------------

/// What the code changes on one object before the screen is drawn: the
/// original's code fills text, icons and positions, and runs scripts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Change {
    pub text: Option<String>,
    /// A texture by its pack's hash, in place of the object's own.
    pub texture: Option<u32>,
    pub hidden: Option<bool>,
    /// A script by id and the time into it, ms.
    pub script: Option<(u32, f32)>,
    pub position: Option<[f32; 2]>,
    pub size: Option<[f32; 2]>,
    /// Colour as RGBA, 0..255.
    pub colour: Option<[u8; 4]>,
    pub alpha: Option<u8>,
    /// About the screen's normal, degrees.
    pub rotation: Option<f32>,
    pub uv: Option<[f32; 4]>,
}

/// Changes by object: by its hash, or by its index for one of several
/// sharing a name; and, when `only` is set, only those objects and their
/// children drawn (the rest of a package the code keeps hidden, as the
/// free-roam HUD does with the race's).
#[derive(Clone, Debug, Default)]
pub struct Changes {
    pub by_hash: KeyMap<u32, Change>,
    pub by_index: KeyMap<usize, Change>,
    pub only: Option<std::collections::HashSet<u32>>,
}

impl Changes {
    pub fn object(&mut self, name: &str) -> &mut Change {
        self.by_hash.entry(feng_hash(name)).or_default()
    }

    /// The object's changes, by hash then by index (`quads_reference`'s).
    #[cfg(test)]
    fn of(&self, index: usize, hash: u32) -> impl Iterator<Item = &Change> {
        self.by_hash
            .get(&hash)
            .into_iter()
            .chain(self.by_index.get(&index))
    }

    /// The object's changes, by hash then by index, looked up once.
    fn mine(&self, index: usize, hash: u32) -> [Option<&Change>; 2] {
        if self.by_hash.is_empty() && self.by_index.is_empty() {
            return [None, None];
        }
        [self.by_hash.get(&hash), self.by_index.get(&index)]
    }
}

/// A resource's name less its extension, by which a string finds its font.
fn font_stem(name: &str) -> &str {
    name.rsplit_once('.').map_or(name, |(stem, _)| stem)
}

/// The 38-point font, which only the Latin languages' files carry
/// (`font_conduitmditctt38bi`), and the 21-point one that stands in where
/// it is missing (`0x51BD70`'s pair at `0x7F9184`; `fengrender.py`).
fn font_stand_in() -> (u32, u32) {
    static HASHES: std::sync::OnceLock<(u32, u32)> = std::sync::OnceLock::new();
    *HASHES.get_or_init(|| {
        (
            feng_hash("FONT_CONDUITMDITCTT38BI"),
            feng_hash("CONDUITMDITC_TT21I"),
        )
    })
}

/// The scale `0x536F60` draws a string at (`0x51B0B0`'s last argument,
/// multiplying the object's own size): 1.6 (`0x799360`) for a string whose
/// font is the 38-point one (`+0x24` `0x9583AA1A`,
/// `FONT_CONDUITMDITCTT38BI`) while the language is Korean (id 8) or
/// Chinese (9), whose files carry no such font so that `0x51BD70` finds
/// `0x7F9184`'s stand-in, the 21-point `CONDUITMDITC_TT21I`; 1 for every
/// other string.
pub fn string_scale(font_hash: u32, language: crate::language::Language) -> f32 {
    let (thirty_eight, _) = font_stand_in();
    let id = language.id();
    if font_hash == thirty_eight && (id == 8 || id == 9) {
        1.6
    } else {
        1.0
    }
}

/// The font a package's string is drawn in, as [`quads`] finds it.
pub fn font_of<'a>(
    package: &Package,
    hash: u32,
    fonts: &'a HashMap<u32, Font>,
) -> Option<&'a Font> {
    let object = package.objects.iter().find(|object| object.hash == hash)?;
    let font = *package.font_hashes.get(object.resource?)?;
    let (missing, stand_in) = font_stand_in();
    fonts
        .get(&font)
        .or_else(|| (font == missing).then(|| fonts.get(&stand_in)).flatten())
}

/// One textured quad to draw, in the 640 by 480 canvas (y down, origin top
/// left): corners top left, top right, bottom right, bottom left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quad {
    pub corners: [[f32; 2]; 4],
    pub uv: [f32; 4],
    /// RGBA per corner (equal but on a coloured image).
    pub colours: [[u8; 4]; 4],
    /// The texture's pack hash; `None` for an untextured quad.
    pub texture: Option<u32>,
    /// The object it came from.
    pub object: usize,
    /// A glyph of a string, drawn over at its alpha whatever its texture's
    /// pack says.
    pub glyph: bool,
}

/// The order the original draws two objects of a frame in, each its depth
/// (position z plus its groups') and its place in the package. A frame's
/// objects are listed in the package's order (`0x51A970`), put nearest
/// first by a sort that keeps the order of equals (`0x5114F0`) and drawn
/// from the list's end (`0x50C2C0`): farthest first, the package's last
/// first among equals. The 256 lists they are drawn through take a depth
/// held to 0 to 255 (`0x51B850`) and keep that order, so two objects past
/// 255 still stand by their depths.
fn drawn_before(a: (f32, usize), b: (f32, usize)) -> std::cmp::Ordering {
    b.0.total_cmp(&a.0).then(b.1.cmp(&a.1))
}

/// A screen's quads in the order the original draws them
/// ([`drawn_before`]); invisible objects and their children left out, those
/// at alpha 0 with theirs, and an object whose depth is 0 or less
/// (`0x51A9D0`, how the packages shelve one), its children judged by their
/// own. `strings` gives labels their text; `fonts` are by `feng_hash` of
/// the font's name.
///
/// Each object stands as the package's init and open broadcast leave it
/// ([`Object::rest_words`], [`Package::rest`]), its words and matrix kept
/// from the parse; a script the code runs starts from there through the
/// alpha-0 gate ([`Object::scripted_at`]). The walk's words share one
/// buffer; changes are looked up once an object; a string's layout is kept
/// between frames ([`Font::with_layout`]). What it draws is
/// `quads_reference`'s exactly.
pub fn quads(
    package: &Package,
    changes: &Changes,
    fonts: &HashMap<u32, Font>,
    strings: &crate::language::Strings,
) -> Vec<Quad> {
    quads_with(package, changes, fonts, strings, false)
}

/// [`quads`], with `hide_prompts` the PC's flag-`0x40` hide (`0x51C860`):
/// each such object but [`PROMPTS_KEPT`] invisible
/// unless a change shows it (`0x50CA50`), its subtree with it. The screens
/// the help bar draws under (`help_bar`) ask for it.
pub fn quads_with(
    package: &Package,
    changes: &Changes,
    fonts: &HashMap<u32, Font>,
    strings: &crate::language::Strings,
    hide_prompts: bool,
) -> Vec<Quad> {
    let asked = Asked {
        package,
        changes,
        fonts,
        strings,
        hide_prompts,
        language: crate::language::current(),
    };
    let mut out = Vec::new();
    Walked::default().build(&asked, &mut Vec::new(), &mut out);
    out
}

/// What a screen is drawn from ([`quads_with`]'s inputs).
#[derive(Clone, Copy)]
struct Asked<'a> {
    package: &'a Package,
    changes: &'a Changes,
    fonts: &'a HashMap<u32, Font>,
    strings: &'a crate::language::Strings,
    hide_prompts: bool,
    /// The language shown ([`string_scale`]).
    language: crate::language::Language,
}

/// What an object takes from the one it hangs from.
#[derive(Clone, Copy)]
struct Above {
    matrix: Matrix,
    colour: [u32; 4],
    z: f32,
    /// Under an object of `Changes::only`, or one itself.
    picked: bool,
}

/// What the package's own objects hang from.
const TOP: Above = Above {
    matrix: IDENTITY,
    colour: [255; 4],
    z: 0.0,
    picked: false,
};

/// One object as the walk met it.
#[derive(Clone, Copy)]
struct Visit {
    object: usize,
    /// The visit it was met from, [`NO_VISIT`] at the package's top, and
    /// the first visit past those under it: a subtree's visits stand in a
    /// row.
    parent: usize,
    end: usize,
    /// How it stands, for the objects under it.
    here: Above,
    /// Hidden, or at alpha 0: nothing under it was walked.
    closed: bool,
    /// Its depth when it is drawn, and then its words in the walk's buffer,
    /// start and length.
    depth: Option<f32>,
    words: (usize, usize),
}

const NO_VISIT: usize = usize::MAX;

/// The walk down a package's tree.
struct Walk<'a> {
    asked: &'a Asked<'a>,
    /// `Changes::only`, sorted.
    only: Option<&'a [u32]>,
    wanted: Option<&'a [bool]>,
    /// Where `visits`' first one stands among the screen's.
    base: usize,
    visits: &'a mut Vec<Visit>,
    words: &'a mut Vec<u32>,
}

impl Walk<'_> {
    fn visit(&mut self, index: usize, parent: usize, above: &Above) {
        let Asked {
            package,
            changes,
            hide_prompts,
            ..
        } = *self.asked;
        let object = &package.objects[index];
        let picked = above.picked
            || self
                .only
                .is_some_and(|only| only.binary_search(&object.hash).is_ok());
        // Drawing only some objects, a subtree holding none of them is not
        // walked.
        if !picked
            && self
                .wanted
                .is_some_and(|wanted| !wanted.get(index).copied().unwrap_or(true))
        {
            return;
        }
        let mine = changes.mine(index, object.hash);
        let mine = || mine.iter().flatten().copied();
        // Nothing under a hidden object is drawn, so its subtree is not
        // walked: the HUD's package holds the whole race HUD, hidden in free
        // roam, and walking it cost the gauges about 4 ms a frame (runs 0071
        // to 0078's `pass_cost`).
        let mut invisible = object.flags & FLAG_INVISIBLE != 0
            || (hide_prompts
                && object.flags & FLAG_PROMPT != 0
                && !PROMPTS_KEPT.contains(&object.hash));
        for change in mine() {
            if let Some(hide) = change.hidden {
                invisible = hide;
            }
        }
        let at = self.visits.len();
        let closed = Visit {
            object: index,
            parent,
            end: self.base + at + 1,
            here: Above { picked, ..*above },
            closed: true,
            depth: None,
            words: (0, 0),
        };
        if invisible {
            self.visits.push(closed);
            return;
        }
        let mut scripted = None;
        for change in mine() {
            if let Some((id, t)) = change.script {
                if let Some(script) = object.script(id) {
                    scripted = Some(object.scripted_at(script, t));
                }
            }
        }
        let moved = scripted.is_some()
            || mine().any(|change| {
                change.position.is_some() || change.size.is_some() || change.rotation.is_some()
            });
        let start = self.words.len();
        match &scripted {
            Some(words) => self.words.extend_from_slice(words),
            None => self.words.extend_from_slice(&object.rest_words),
        }
        if self.words.len() - start < 17 {
            self.words.resize(start + 17, 0);
        }
        for change in mine() {
            let words = &mut self.words[start..];
            if let Some([x, y]) = change.position {
                words[7] = x.to_bits();
                words[8] = y.to_bits();
            }
            if let Some([w, h]) = change.size {
                words[14] = w.to_bits();
                words[15] = h.to_bits();
            }
            if let Some([r, g, b, a]) = change.colour {
                words[0] = u32::from(b);
                words[1] = u32::from(g);
                words[2] = u32::from(r);
                words[3] = u32::from(a);
            }
            if let Some(alpha) = change.alpha {
                words[3] = u32::from(alpha);
            }
            if let Some(degrees) = change.rotation {
                let half = degrees.to_radians() * 0.5;
                words[10] = 0f32.to_bits();
                words[11] = 0f32.to_bits();
                words[12] = half.sin().to_bits();
                words[13] = half.cos().to_bits();
            }
            if let Some(uv) = change.uv {
                if self.words.len() - start < 21 {
                    self.words.resize(start + 21, 0);
                }
                for (k, value) in uv.into_iter().enumerate() {
                    self.words[start + 17 + k] = value.to_bits();
                }
            }
        }
        let words = &self.words[start..];
        let colour: [u32; 4] = std::array::from_fn(|k| tint(k, words[k], above.colour[k]));
        // At alpha 0 an object and everything under it draws nothing, as its
        // colour multiplies down the tree (`0x51B0B0`), so the subtree is not
        // walked: the masters, the rows' templates and everything else the
        // package's init leaves hidden. A coloured image keeps its own four
        // colours whatever its parents' alpha, so a package holding one walks
        // on (the loading screens').
        if colour[3] == 0 && !package.coloured_images {
            self.words.truncate(start);
            self.visits.push(closed);
            return;
        }
        // The words a matrix reads (4 to 16) are the rest's unless a script,
        // a position, a size or a rotation changed them.
        let local = if moved {
            local_matrix(words)
        } else {
            object.rest_matrix
        };
        let z = float(words, 9) + above.z;
        let here = Above {
            matrix: multiply(&local, &above.matrix),
            colour,
            z,
            picked,
        };
        let length = words.len();
        let drawn = z > 0.0 && (picked || self.only.is_none());
        if !drawn {
            self.words.truncate(start);
        }
        self.visits.push(Visit {
            here,
            closed: false,
            depth: drawn.then_some(z),
            words: (start, length),
            ..closed
        });
        for &child in &object.children {
            self.visit(child, self.base + at, &here);
        }
        self.visits[at].end = self.base + self.visits.len();
    }
}

/// A drawn object's place in a screen's quads.
#[derive(Clone, Copy)]
struct Piece {
    visit: usize,
    /// Past its last quad; it starts where the one before it ends.
    end: usize,
}

/// The share of a screen's visits past which [`Walked::again`] leaves it to
/// be built whole: with a half of them moved a walk in part took 0.85 of the
/// whole one's time, with all of them 1.07 (ours, on the build's host).
const WHOLE_OVER: (usize, usize) = (3, 4);

/// A screen as walked, kept to walk a part of it again ([`Walked::again`]).
#[derive(Default)]
struct Walked {
    only: Option<Vec<u32>>,
    wanted: Option<Vec<bool>>,
    /// In the package's order.
    visits: Vec<Visit>,
    /// In the order they are drawn.
    pieces: Vec<Piece>,
}

impl Walked {
    /// The whole screen walked, and its quads.
    fn build(&mut self, asked: &Asked, words: &mut Vec<u32>, out: &mut Vec<Quad>) {
        let package = asked.package;
        // The picked objects' hashes as a sorted list (ours, item 62): a few
        // hashes, looked up for every object of a package that holds the
        // whole race HUD, cost more through the set's hasher than the walk
        // itself.
        self.only = asked.changes.only.as_ref().map(|only| {
            let mut list: Vec<u32> = only.iter().copied().collect();
            list.sort_unstable();
            list
        });
        // With `only`, which objects hold a picked one at or under them.
        self.wanted = self.only.as_deref().map(|only| {
            fn mark(package: &Package, only: &[u32], index: usize, wanted: &mut [bool]) -> bool {
                let object = &package.objects[index];
                let mut any = only.binary_search(&object.hash).is_ok();
                for &child in &object.children {
                    any |= mark(package, only, child, wanted);
                }
                wanted[index] = any;
                any
            }
            let mut wanted = vec![false; package.objects.len()];
            for &root in &package.roots {
                mark(package, only, root, &mut wanted);
            }
            wanted
        });
        self.visits.clear();
        words.clear();
        let mut walk = Walk {
            asked,
            only: self.only.as_deref(),
            wanted: self.wanted.as_deref(),
            base: 0,
            visits: &mut self.visits,
            words,
        };
        for &root in &package.roots {
            walk.visit(root, NO_VISIT, &TOP);
        }
        let visits = &self.visits;
        let depth = |piece: &Piece| (visits[piece.visit].depth.unwrap_or(0.0), piece.visit);
        self.pieces.clear();
        self.pieces.extend(
            visits
                .iter()
                .enumerate()
                .filter(|(_, visit)| visit.depth.is_some())
                .map(|(visit, _)| Piece { visit, end: 0 }),
        );
        self.pieces
            .sort_unstable_by(|a, b| drawn_before(depth(a), depth(b)));
        out.clear();
        out.reserve(self.pieces.len());
        for piece in &mut self.pieces {
            draw(asked, &visits[piece.visit], words, out);
            piece.end = out.len();
        }
    }

    /// The objects `moved` names walked again, with what hangs from them,
    /// and their quads put in `quads` in the place of the old ones: the
    /// screen [`Walked::build`] would draw, for an object's quads read
    /// nothing but its own changes and what it hangs from. False, with the
    /// screen to be built whole, when what is drawn or its order changed:
    /// an object shown, hidden, gone to alpha 0 or moved in depth; and when
    /// so much is to be walked that the whole costs no more.
    fn again(
        &mut self,
        asked: &Asked,
        moved: &mut Moved,
        scratch: &mut Scratch,
        quads: &mut std::rc::Rc<Vec<Quad>>,
    ) -> bool {
        scratch.words.clear();
        moved.sort();
        // The visits walked again: each moved object's, down to its last.
        scratch.again.clear();
        scratch.again.resize(self.visits.len(), false);
        let (mut at, mut count) = (0, 0);
        while let Some(visit) = self.visits.get(at) {
            if moved.holds(visit.object, asked.package.objects[visit.object].hash) {
                scratch.again[at..visit.end].fill(true);
                count += visit.end - at;
                at = visit.end;
            } else {
                at += 1;
            }
        }
        if count == 0 {
            return true;
        }
        if count * WHOLE_OVER.1 > self.visits.len() * WHOLE_OVER.0 {
            return false;
        }
        let mut at = 0;
        while let Some(visit) = self.visits.get(at) {
            if !scratch.again[at] {
                at += 1;
                continue;
            }
            let (object, parent, end) = (visit.object, visit.parent, visit.end);
            let above = match parent {
                NO_VISIT => TOP,
                parent => self.visits[parent].here,
            };
            scratch.visits.clear();
            Walk {
                asked,
                only: self.only.as_deref(),
                wanted: self.wanted.as_deref(),
                base: at,
                visits: &mut scratch.visits,
                words: &mut scratch.words,
            }
            .visit(object, parent, &above);
            let old = &mut self.visits[at..end];
            let alike = scratch.visits.len() == old.len()
                && scratch.visits.iter().zip(old.iter()).all(|(new, old)| {
                    (new.object, new.closed, new.depth) == (old.object, old.closed, old.depth)
                });
            if !alike {
                return false;
            }
            old.copy_from_slice(&scratch.visits);
            at = end;
        }
        let quads = std::rc::Rc::make_mut(quads);
        // Where the piece starts, and where it started.
        let (mut start, mut was) = (0, 0);
        for piece in &mut self.pieces {
            let mut length = piece.end - was;
            was = piece.end;
            if scratch.again[piece.visit] {
                scratch.quads.clear();
                draw(
                    asked,
                    &self.visits[piece.visit],
                    &scratch.words,
                    &mut scratch.quads,
                );
                let old = start..start + length;
                length = scratch.quads.len();
                if length == old.len() {
                    quads[old].copy_from_slice(&scratch.quads);
                } else {
                    quads.splice(old, scratch.quads.iter().copied());
                }
            }
            start += length;
            piece.end = start;
        }
        true
    }
}

/// One drawn object's quads, from its words in the walk's buffer.
fn draw(asked: &Asked, visit: &Visit, words: &[u32], out: &mut Vec<Quad>) {
    let Asked {
        package,
        changes,
        fonts,
        strings,
        ..
    } = *asked;
    let canvas = translation(320.0, 240.0, 0.0);
    let object = &package.objects[visit.object];
    let item_words = &words[visit.words.0..visit.words.0 + visit.words.1];
    let m = multiply(&visit.here.matrix, &canvas);
    let rgba = [
        visit.here.colour[2] as u8,
        visit.here.colour[1] as u8,
        visit.here.colour[0] as u8,
        visit.here.colour[3] as u8,
    ];
    let corners = |m: &Matrix| {
        [
            transform(m, -0.5, -0.5),
            transform(m, 0.5, -0.5),
            transform(m, 0.5, 0.5),
            transform(m, -0.5, 0.5),
        ]
    };
    let mine = changes.mine(visit.object, object.hash);
    let mine = || mine.iter().flatten().copied();
    match object.kind {
        kind::IMAGE | kind::COLOURED_IMAGE | kind::MOVIE | kind::MULTI_IMAGE => {
            let mut texture = object
                .resource
                .and_then(|r| package.resources.get(r))
                .and_then(Resource::texture_hash);
            for change in mine() {
                if let Some(hash) = change.texture {
                    texture = Some(hash);
                }
            }
            let uv = if item_words.len() >= 21 {
                [17, 18, 19, 20].map(|k| float(item_words, k))
            } else {
                [0.0, 0.0, 1.0, 1.0]
            };
            let colours = if object.kind == kind::COLOURED_IMAGE && item_words.len() >= 37 {
                std::array::from_fn(|corner| {
                    let at = 21 + 4 * corner;
                    let c = |k: usize| item_words[at + k].min(255) as u8;
                    [c(2), c(1), c(0), c(3)]
                })
            } else {
                [rgba; 4]
            };
            out.push(Quad {
                corners: corners(&m),
                uv,
                colours,
                texture,
                object: visit.object,
                glyph: false,
            });
        }
        kind::STRING => {
            let Some((resource_index, resource)) = object
                .resource
                .and_then(|r| package.resources.get(r).map(|resource| (r, resource)))
            else {
                return;
            };
            let font_hash = package
                .font_hashes
                .get(resource_index)
                .copied()
                .unwrap_or_else(|| feng_hash(font_stem(&resource.name)));
            let font = fonts.get(&font_hash).or_else(|| {
                // The 38-point font's glyphs are not in the install; the
                // 21-point one stands in (`fengrender.py`).
                let (missing, stand_in) = font_stand_in();
                (font_hash == missing)
                    .then(|| fonts.get(&stand_in))
                    .flatten()
            });
            let Some(font) = font else {
                return;
            };
            // Korean's and Chinese's 1.6 on the 38-point font
            // (`0x536F60`, [`string_scale`]).
            let k = string_scale(font_hash, asked.language);
            let m = if k == 1.0 {
                m
            } else {
                multiply(&scale(k, k, k), &m)
            };
            let mut text: &str = if object.flags & FLAG_CODE_TEXT == 0 {
                object
                    .label_hash
                    .and_then(|hash| strings.get(hash))
                    .unwrap_or(&object.text)
            } else {
                &object.text
            };
            for change in mine() {
                if let Some(given) = &change.text {
                    text = given;
                }
            }
            let [tw, th] = font.texture_size.map(|v| v.max(1) as f32);
            let texture = Some(font.texture_hash);
            let rgba = if LEGIBLE_RED.load(std::sync::atomic::Ordering::Relaxed) {
                legible_text(rgba)
            } else {
                rgba
            };
            font.with_layout(
                text,
                object.justification,
                object.leading,
                object.max_width,
                |glyphs| {
                    for &(glyph, x, y) in glyphs {
                        let (gw, gh) = (f32::from(glyph.width.max(4)), f32::from(glyph.height));
                        // `S(gw, gh) T(x + gw/2, y + gh/2) m`, only the
                        // six entries a corner reads, each as `multiply`
                        // sums it (a zero's sign aside).
                        let (tx, ty) = (x + gw * 0.5, y + gh * 0.5);
                        let mut gm = IDENTITY;
                        gm[0] = gw * m[0];
                        gm[1] = gw * m[1];
                        gm[4] = gh * m[4];
                        gm[5] = gh * m[5];
                        gm[12] = tx * m[0] + ty * m[4] + m[12];
                        gm[13] = tx * m[1] + ty * m[5] + m[13];
                        let (gx, gy) = (f32::from(glyph.x), f32::from(glyph.y));
                        out.push(Quad {
                            corners: corners(&gm),
                            uv: [
                                (gx - 1.0) / tw,
                                (gy - 1.0) / th,
                                (f32::from(glyph.width) + 1.0 + gx) / tw,
                                (f32::from(glyph.height) + 1.0 + gy) / th,
                            ],
                            colours: [rgba; 4],
                            texture,
                            object: visit.object,
                            glyph: true,
                        });
                    }
                },
            );
        }
        _ => {}
    }
}

/// The screens built lately, kept so a screen asked for again with the
/// same inputs is not walked again, and one with a few changes moved is
/// walked at those alone (ours, item 62: building the screens cost 1 to
/// 4 ms a frame in runs 0310 to 0316's `pass_cost`, and 1.6 racing in runs
/// 0411 to 0431, where the needle, the speed and the clock move every
/// frame). What [`quads_with`] reads is its inputs, [`LEGIBLE_RED`], the
/// language shown and the strings' layouts it keeps (the same glyphs for the
/// same text): so a screen is kept by its package ([`Serial`]), the strings
/// and fonts it was built with (where they are, and how many), the prompts'
/// hide, [`LEGIBLE_RED`], the language, the objects picked and its changes,
/// each compared in whole. Packages are not changed once parsed; the strings
/// and fonts a caller swaps in place it says so with [`QuadsCache::clear`].
#[derive(Default)]
pub struct QuadsCache {
    kept: Vec<KeptScreen>,
    clock: u64,
    frame: u64,
    /// Screens given back kept, and those walked again in part, since
    /// [`QuadsCache::take_kept`].
    given: u64,
    parts: u64,
    moved: Moved,
    scratch: Scratch,
}

struct KeptScreen {
    key: ScreenKey,
    changes: Changes,
    walked: Walked,
    quads: std::rc::Rc<Vec<Quad>>,
    /// When it was last given, by the cache's clock and its frame.
    used: u64,
    frame: u64,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct ScreenKey {
    package: u64,
    strings: (usize, usize),
    fonts: (usize, usize),
    hide_prompts: bool,
    legible: bool,
    language: crate::language::Language,
}

/// The objects whose changes moved, as [`Changes`] names them.
#[derive(Default)]
struct Moved {
    hashes: Vec<u32>,
    indices: Vec<usize>,
}

impl Moved {
    fn is_empty(&self) -> bool {
        self.hashes.is_empty() && self.indices.is_empty()
    }

    /// For [`Moved::holds`].
    fn sort(&mut self) {
        self.hashes.sort_unstable();
        self.indices.sort_unstable();
    }

    fn holds(&self, index: usize, hash: u32) -> bool {
        self.hashes.binary_search(&hash).is_ok() || self.indices.binary_search(&index).is_ok()
    }

    /// What moved from `was` to `now`; false when they do not name the same
    /// objects.
    fn between(&mut self, was: &Changes, now: &Changes) -> bool {
        fn entries<K: Copy + Eq + std::hash::Hash>(
            was: &KeyMap<K, Change>,
            now: &KeyMap<K, Change>,
            moved: &mut Vec<K>,
        ) -> bool {
            moved.clear();
            if was.len() != now.len() {
                return false;
            }
            // Two maps filled alike are walked alike.
            let mut beside = was.iter();
            for (key, change) in now {
                let old = match beside.next() {
                    Some((beside, old)) if beside == key => old,
                    _ => match was.get(key) {
                        Some(old) => old,
                        None => return false,
                    },
                };
                if !old.is(change) {
                    moved.push(*key);
                }
            }
            true
        }
        entries(&was.by_hash, &now.by_hash, &mut self.hashes)
            && entries(&was.by_index, &now.by_index, &mut self.indices)
    }
}

/// [`Walked::again`]'s buffers, kept between screens.
#[derive(Default)]
struct Scratch {
    /// The visits to be walked again.
    again: Vec<bool>,
    visits: Vec<Visit>,
    words: Vec<u32>,
    quads: Vec<Quad>,
}

impl QuadsCache {
    /// Screens kept: the HUD's, a menu's and its rows' packages at once. A
    /// frame that asks for more finds none of them kept, each let go for the
    /// next.
    const MOST: usize = 16;

    /// A frame begins. A screen given in this one stays as it is until the
    /// next, so two screens of one package drawn in a frame are both kept.
    pub fn next_frame(&mut self) {
        self.frame += 1;
    }

    /// [`quads_with`]'s quads: the kept ones when every input is as it was
    /// for them; those with the moved objects walked again when an earlier
    /// frame's screen differs from this one in some objects' changes; else
    /// built and kept.
    pub fn quads_with(
        &mut self,
        package: &Package,
        changes: &Changes,
        fonts: &HashMap<u32, Font>,
        strings: &crate::language::Strings,
        hide_prompts: bool,
    ) -> std::rc::Rc<Vec<Quad>> {
        self.asked(&Asked {
            package,
            changes,
            fonts,
            strings,
            hide_prompts,
            language: crate::language::current(),
        })
    }

    fn asked(&mut self, asked: &Asked) -> std::rc::Rc<Vec<Quad>> {
        let Asked {
            package,
            changes,
            fonts,
            strings,
            hide_prompts,
            language,
        } = *asked;
        let key = ScreenKey {
            package: package.serial.0,
            strings: (strings as *const _ as usize, strings.len()),
            fonts: (fonts as *const _ as usize, fonts.len()),
            hide_prompts,
            legible: LEGIBLE_RED.load(std::sync::atomic::Ordering::Relaxed),
            language,
        };
        self.clock += 1;
        let (clock, frame) = (self.clock, self.frame);
        // The screen as it stood in an earlier frame, the one longest ago of
        // several: a frame draws its screens in one order.
        let mut earlier: Option<usize> = None;
        for at in 0..self.kept.len() {
            let kept = &mut self.kept[at];
            if kept.key != key
                || !kept.walked.picks(changes)
                || !self.moved.between(&kept.changes, changes)
            {
                continue;
            }
            if self.moved.is_empty() {
                (kept.used, kept.frame) = (clock, frame);
                self.given += 1;
                return kept.quads.clone();
            }
            let used = kept.used;
            if kept.frame != frame && earlier.is_none_or(|earlier| self.kept[earlier].used > used) {
                earlier = Some(at);
            }
        }
        if let Some(at) = earlier {
            let kept = &mut self.kept[at];
            (kept.used, kept.frame) = (clock, frame);
            self.moved.between(&kept.changes, changes);
            for hash in &self.moved.hashes {
                if let (Some(old), Some(new)) = (
                    kept.changes.by_hash.get_mut(hash),
                    changes.by_hash.get(hash),
                ) {
                    old.set(new);
                }
            }
            for index in &self.moved.indices {
                if let (Some(old), Some(new)) = (
                    kept.changes.by_index.get_mut(index),
                    changes.by_index.get(index),
                ) {
                    old.set(new);
                }
            }
            if kept
                .walked
                .again(asked, &mut self.moved, &mut self.scratch, &mut kept.quads)
            {
                self.parts += 1;
            } else {
                kept.walked.build(
                    asked,
                    &mut self.scratch.words,
                    std::rc::Rc::make_mut(&mut kept.quads),
                );
            }
            return kept.quads.clone();
        }
        let oldest = || {
            (0..self.kept.len())
                .min_by_key(|&at| self.kept[at].used)
                .filter(|_| self.kept.len() >= Self::MOST)
        };
        let at = oldest().unwrap_or_else(|| {
            self.kept.push(KeptScreen {
                key,
                changes: Changes::default(),
                walked: Walked::default(),
                quads: Default::default(),
                used: clock,
                frame,
            });
            self.kept.len() - 1
        });
        let kept = &mut self.kept[at];
        kept.key = key;
        kept.changes = changes.clone();
        (kept.used, kept.frame) = (clock, frame);
        kept.walked.build(
            asked,
            &mut self.scratch.words,
            std::rc::Rc::make_mut(&mut kept.quads),
        );
        kept.quads.clone()
    }

    /// Every kept screen let go: the strings or fonts changed in place.
    pub fn clear(&mut self) {
        self.kept.clear();
    }

    /// The screens given back kept and those walked again in part since the
    /// last call, for the run log.
    pub fn take_kept(&mut self) -> (u64, u64) {
        (
            std::mem::take(&mut self.given),
            std::mem::take(&mut self.parts),
        )
    }
}

impl Walked {
    /// Whether the screen was walked for the objects `changes` picks.
    fn picks(&self, changes: &Changes) -> bool {
        match (&self.only, &changes.only) {
            (None, None) => true,
            (Some(kept), Some(only)) => {
                kept.len() == only.len() && only.iter().all(|hash| kept.binary_search(hash).is_ok())
            }
            _ => false,
        }
    }
}

impl Change {
    /// Whether it is `other` to the bit, a zero's sign included.
    fn is(&self, other: &Self) -> bool {
        fn bits<const N: usize>(value: Option<[f32; N]>) -> Option<[u32; N]> {
            value.map(|value| value.map(f32::to_bits))
        }
        self.text == other.text
            && self.texture == other.texture
            && self.hidden == other.hidden
            && self.script.map(|(id, t)| (id, t.to_bits()))
                == other.script.map(|(id, t)| (id, t.to_bits()))
            && bits(self.position) == bits(other.position)
            && bits(self.size) == bits(other.size)
            && self.colour == other.colour
            && self.alpha == other.alpha
            && self.rotation.map(f32::to_bits) == other.rotation.map(f32::to_bits)
            && bits(self.uv) == bits(other.uv)
    }

    /// Made `other`, its text's buffer used again.
    fn set(&mut self, other: &Self) {
        let mut text = self.text.take();
        match (&mut text, &other.text) {
            (Some(kept), Some(new)) => kept.clone_from(new),
            (_, new) => text = new.clone(),
        }
        *self = Self {
            text,
            texture: other.texture,
            hidden: other.hidden,
            script: other.script,
            position: other.position,
            size: other.size,
            colour: other.colour,
            alpha: other.alpha,
            rotation: other.rotation,
            uv: other.uv,
        };
    }
}

/// What [`quads_reference`] draws each object from.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stand {
    /// The package's rest, a script over it through the alpha-0 gate, and
    /// nothing under alpha 0 walked: what [`quads`] draws.
    Rest,
    /// `Init` at its first key, a script over the stored words with every
    /// track, everything walked: what the screens drew before the rest
    /// (the before of a before-and-after).
    Init,
}

/// [`quads`] as it stood before REPORT-cpu 2.5's caches, kept to prove the
/// cached walk draws exactly what it drew; with [`Stand::Init`], as the
/// screens drew before they drew the rest.
#[cfg(test)]
fn quads_reference(
    package: &Package,
    changes: &Changes,
    fonts: &HashMap<u32, Font>,
    strings: &crate::language::Strings,
) -> Vec<Quad> {
    quads_standing(package, changes, fonts, strings, Stand::Rest)
}

#[cfg(test)]
fn quads_standing(
    package: &Package,
    changes: &Changes,
    fonts: &HashMap<u32, Font>,
    strings: &crate::language::Strings,
    stand: Stand,
) -> Vec<Quad> {
    struct Item {
        z: f32,
        order: usize,
        object: usize,
        words: Vec<u32>,
        matrix: Matrix,
        colour: [u32; 4],
    }
    #[allow(clippy::too_many_arguments)]
    fn visit(
        package: &Package,
        changes: &Changes,
        stand: Stand,
        index: usize,
        parent: &Matrix,
        parent_colour: [u32; 4],
        parent_z: f32,
        hidden: bool,
        picked: bool,
        wanted: Option<&[bool]>,
        items: &mut Vec<Item>,
    ) {
        let object = &package.objects[index];
        // Nothing under a hidden object is drawn, so its subtree is not
        // walked: the HUD's package holds the whole race HUD, hidden in free
        // roam, and walking it cost the gauges about 4 ms a frame (runs 0071
        // to 0078's `pass_cost`).
        let mut invisible = object.flags & FLAG_INVISIBLE != 0;
        for change in changes.of(index, object.hash) {
            if let Some(hide) = change.hidden {
                invisible = hide;
            }
        }
        if hidden || invisible {
            return;
        }
        let picked = picked
            || changes
                .only
                .as_ref()
                .is_some_and(|only| only.contains(&object.hash));
        // Drawing only some objects, a subtree holding none of them is not
        // walked either.
        if !picked && wanted.is_some_and(|wanted| !wanted.get(index).copied().unwrap_or(true)) {
            return;
        }
        let mut words = match stand {
            Stand::Rest => object.rest_words.clone(),
            Stand::Init => object.init_state(),
        };
        for change in changes.of(index, object.hash) {
            if let Some((id, t)) = change.script {
                if let Some(script) = object.script(id) {
                    words = match stand {
                        Stand::Rest => {
                            let mut words = object.rest_words.clone();
                            apply(&mut words, script, script.looped(t));
                            words
                        }
                        Stand::Init => object.state_at(script, t),
                    };
                }
            }
        }
        if words.len() < 17 {
            words.resize(17, 0);
        }
        for change in changes.of(index, object.hash) {
            if let Some([x, y]) = change.position {
                words[7] = x.to_bits();
                words[8] = y.to_bits();
            }
            if let Some([w, h]) = change.size {
                words[14] = w.to_bits();
                words[15] = h.to_bits();
            }
            if let Some([r, g, b, a]) = change.colour {
                words[0] = u32::from(b);
                words[1] = u32::from(g);
                words[2] = u32::from(r);
                words[3] = u32::from(a);
            }
            if let Some(alpha) = change.alpha {
                words[3] = u32::from(alpha);
            }
            if let Some(degrees) = change.rotation {
                let half = degrees.to_radians() * 0.5;
                words[10] = 0f32.to_bits();
                words[11] = 0f32.to_bits();
                words[12] = half.sin().to_bits();
                words[13] = half.cos().to_bits();
            }
            if let Some(uv) = change.uv {
                if words.len() < 21 {
                    words.resize(21, 0);
                }
                for (k, value) in uv.into_iter().enumerate() {
                    words[17 + k] = value.to_bits();
                }
            }
        }
        let matrix = multiply(&local_matrix(&words), parent);
        let colour: [u32; 4] = std::array::from_fn(|k| tint(k, words[k], parent_colour[k]));
        if stand == Stand::Rest
            && colour[3] == 0
            && !package
                .objects
                .iter()
                .any(|object| object.kind == kind::COLOURED_IMAGE)
        {
            return;
        }
        let z = float(&words, 9) + parent_z;
        if z > 0.0 && (picked || changes.only.is_none()) {
            items.push(Item {
                z,
                order: items.len(),
                object: index,
                words,
                matrix,
                colour,
            });
        }
        for &child in &object.children {
            visit(
                package, changes, stand, child, &matrix, colour, z, false, picked, wanted, items,
            );
        }
    }
    // With `only`, which objects hold a picked one at or under them.
    let wanted = changes.only.as_ref().map(|only| {
        fn mark(
            package: &Package,
            only: &std::collections::HashSet<u32>,
            index: usize,
            wanted: &mut [bool],
        ) -> bool {
            let object = &package.objects[index];
            let mut any = only.contains(&object.hash);
            for &child in &object.children {
                any |= mark(package, only, child, wanted);
            }
            wanted[index] = any;
            any
        }
        let mut wanted = vec![false; package.objects.len()];
        for &root in &package.roots {
            mark(package, only, root, &mut wanted);
        }
        wanted
    });
    let mut items = Vec::new();
    for &root in &package.roots {
        visit(
            package,
            changes,
            stand,
            root,
            &IDENTITY,
            [255; 4],
            0.0,
            false,
            false,
            wanted.as_deref(),
            &mut items,
        );
    }
    items.sort_by(|a, b| drawn_before((a.z, a.order), (b.z, b.order)));
    let canvas = translation(320.0, 240.0, 0.0);
    let mut out = Vec::new();
    for item in &items {
        let object = &package.objects[item.object];
        let m = multiply(&item.matrix, &canvas);
        let rgba = [
            item.colour[2] as u8,
            item.colour[1] as u8,
            item.colour[0] as u8,
            item.colour[3] as u8,
        ];
        let corners = |m: &Matrix| {
            [
                transform(m, -0.5, -0.5),
                transform(m, 0.5, -0.5),
                transform(m, 0.5, 0.5),
                transform(m, -0.5, 0.5),
            ]
        };
        match object.kind {
            kind::IMAGE | kind::COLOURED_IMAGE | kind::MOVIE | kind::MULTI_IMAGE => {
                let mut texture = object
                    .resource
                    .and_then(|r| package.resources.get(r))
                    .and_then(Resource::texture_hash);
                for change in changes.of(item.object, object.hash) {
                    if let Some(hash) = change.texture {
                        texture = Some(hash);
                    }
                }
                let uv = if item.words.len() >= 21 {
                    [17, 18, 19, 20].map(|k| float(&item.words, k))
                } else {
                    [0.0, 0.0, 1.0, 1.0]
                };
                let colours = if object.kind == kind::COLOURED_IMAGE && item.words.len() >= 37 {
                    std::array::from_fn(|corner| {
                        let at = 21 + 4 * corner;
                        let c = |k: usize| item.words[at + k].min(255) as u8;
                        [c(2), c(1), c(0), c(3)]
                    })
                } else {
                    [rgba; 4]
                };
                out.push(Quad {
                    corners: corners(&m),
                    uv,
                    colours,
                    texture,
                    object: item.object,
                    glyph: false,
                });
            }
            kind::STRING => {
                let Some(resource) = object.resource.and_then(|r| package.resources.get(r)) else {
                    continue;
                };
                let stem = resource
                    .name
                    .rsplit_once('.')
                    .map_or(&*resource.name, |(stem, _)| stem);
                let font = fonts.get(&feng_hash(stem)).or_else(|| {
                    // The 38-point font's glyphs are not in the install; the
                    // 21-point one stands in (`fengrender.py`).
                    (feng_hash(stem) == feng_hash("FONT_CONDUITMDITCTT38BI"))
                        .then(|| fonts.get(&feng_hash("CONDUITMDITC_TT21I")))
                        .flatten()
                });
                let Some(font) = font else {
                    continue;
                };
                let k = string_scale(feng_hash(stem), crate::language::current());
                let m = if k == 1.0 {
                    m
                } else {
                    multiply(&scale(k, k, k), &m)
                };
                let mut text = if object.flags & FLAG_CODE_TEXT == 0 {
                    object
                        .label_hash
                        .and_then(|hash| strings.get(hash))
                        .unwrap_or(&object.text)
                        .to_string()
                } else {
                    object.text.clone()
                };
                for change in changes.of(item.object, object.hash) {
                    if let Some(given) = &change.text {
                        text = given.clone();
                    }
                }
                let [tw, th] = font.texture_size.map(|v| v.max(1) as f32);
                let texture = Some(feng_hash(&font.texture));
                let rgba = if LEGIBLE_RED.load(std::sync::atomic::Ordering::Relaxed) {
                    legible_text(rgba)
                } else {
                    rgba
                };
                for (glyph, x, y) in font.layout(
                    &text,
                    object.justification,
                    object.leading,
                    object.max_width,
                ) {
                    let (gw, gh) = (f32::from(glyph.width.max(4)), f32::from(glyph.height));
                    let gm = multiply(
                        &multiply(
                            &scale(gw, gh, 1.0),
                            &translation(x + gw * 0.5, y + gh * 0.5, 0.0),
                        ),
                        &m,
                    );
                    let (gx, gy) = (f32::from(glyph.x), f32::from(glyph.y));
                    out.push(Quad {
                        corners: corners(&gm),
                        uv: [
                            (gx - 1.0) / tw,
                            (gy - 1.0) / th,
                            (f32::from(glyph.width) + 1.0 + gx) / tw,
                            (f32::from(glyph.height) + 1.0 + gy) / th,
                        ],
                        colours: [rgba; 4],
                        texture,
                        object: item.object,
                        glyph: true,
                    });
                }
            }
            _ => {}
        }
    }
    out
}

/// What drawing the rest changed on a screen, for the screens' tests: each
/// object whose quads differ between [`Stand::Init`] (how the screens drew
/// before) and [`quads`], with `changes` as the screen's code makes them.
#[cfg(test)]
pub(crate) mod rest_check {
    use super::*;

    /// A bundle of the install (`../nfsu2`), unpacked.
    pub(crate) fn bundle(name: &str) -> Option<Vec<u8>> {
        let raw = std::fs::read(format!("../nfsu2/{name}")).ok()?;
        Some(if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        })
    }

    pub(crate) fn package(bundle_name: &str, name: &str) -> Option<Package> {
        let bytes = bundle(bundle_name)?;
        packages(&bytes)
            .into_iter()
            .find(|(each, _)| each.eq_ignore_ascii_case(name))
            .map(|(_, body)| Package::parse(&body))
    }

    /// GLOBALA's fonts and the English strings.
    pub(crate) fn fonts_and_strings() -> Option<(HashMap<u32, Font>, crate::language::Strings)> {
        let globala = bundle("GLOBAL/GLOBALA.BUN")?;
        let english = std::fs::read("../nfsu2/LANGUAGES/English.bin").ok()?;
        Some((fonts(&globala), crate::language::Strings::parse(&english)))
    }

    fn ancestry(package: &Package, index: usize) -> Vec<usize> {
        let parent_of = |child: usize| {
            package
                .objects
                .iter()
                .position(|object| object.children.contains(&child))
        };
        let mut out = vec![index];
        let mut at = index;
        while let Some(parent) = parent_of(at) {
            out.push(parent);
            at = parent;
        }
        out
    }

    /// The differences the rest does not explain, described; `fixes` are
    /// the objects (by hash) whose show the screen's code now runs. A
    /// difference is explained when, for the object or one above it:
    /// - it is no longer drawn: its rest is at alpha 0 (`Init`'s chain or
    ///   the open broadcast hid it, as on the PC) and no change shows it
    ///   (`hidden = Some(false)` on it or above it), nor fills it (a text,
    ///   a texture, a colour or an alpha on the object itself): either
    ///   would be a show the code meant, relying on `Init` to draw it;
    /// - it is drawn and was not: its rest is above alpha 0 where `Init`
    ///   was at 0 (the loading dots, a dialog's "No", the stats page's
    ///   arrow), or its depth above 0 where `Init`'s was not (the post-race
    ///   menu's highlight);
    /// - it is drawn otherwise: its rest words differ from `Init`'s (a
    ///   place, a level or a colour the PC's rest holds).
    pub(crate) fn unexplained(
        package: &Package,
        changes: &Changes,
        fonts: &HashMap<u32, Font>,
        strings: &crate::language::Strings,
        fixes: &[u32],
    ) -> Vec<String> {
        let before = quads_standing(package, changes, fonts, strings, Stand::Init);
        let after = quads(package, changes, fonts, strings);
        let of = |drawn: &[Quad], index: usize| {
            drawn
                .iter()
                .filter(|quad| quad.object == index)
                .copied()
                .collect::<Vec<_>>()
        };
        let mut out = Vec::new();
        for index in 0..package.objects.len() {
            let (was, is) = (of(&before, index), of(&after, index));
            if was == is {
                continue;
            }
            let line = ancestry(package, index);
            let objects = || line.iter().map(|&at| (at, &package.objects[at]));
            if objects().any(|(_, object)| fixes.contains(&object.hash)) {
                continue;
            }
            let shown = objects().any(|(at, object)| {
                changes
                    .of(at, object.hash)
                    .any(|change| change.hidden == Some(false))
            });
            let filled = changes
                .of(index, package.objects[index].hash)
                .any(|change| {
                    change.text.is_some()
                        || change.texture.is_some()
                        || change.colour.is_some()
                        || change.alpha.is_some()
                });
            let hidden_at_rest = objects().any(|(_, object)| object.rest_words[3] == 0);
            let shown_at_rest =
                objects().any(|(_, object)| object.init_words[3] == 0 && object.rest_words[3] != 0);
            let depth = |words: fn(&Object) -> f32| objects().map(|(_, o)| words(o)).sum::<f32>();
            let raised_at_rest = depth(|o| float(&o.init_words, 9)) <= 0.0
                && depth(|o| float(&o.rest_words, 9)) > 0.0;
            let moved_at_rest = objects().any(|(_, object)| object.rest_words != object.init_words);
            // Quads at alpha 0 drew nothing before either.
            let unseen = was
                .iter()
                .all(|quad| quad.colours.iter().all(|colour| colour[3] == 0));
            let explained = if is.is_empty() {
                unseen || (hidden_at_rest && !shown && !filled)
            } else if was.is_empty() {
                shown_at_rest || raised_at_rest
            } else {
                moved_at_rest
            };
            if !explained {
                let object = &package.objects[index];
                out.push(format!(
                    "{} {:08X} guid {:08X}: {} quads before, {} after{}",
                    package.name,
                    object.hash,
                    object.guid,
                    was.len(),
                    is.len(),
                    if shown {
                        ", shown by the code"
                    } else if filled {
                        ", filled by the code"
                    } else {
                        ""
                    }
                ));
            }
        }
        out
    }
}

/// A pause screen's row: its icon and its label.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct IconRow {
    pub icon: u32,
    pub label: String,
}

/// What the pause screens' code sets (`FENG.md` 3.1): the rows' icons in
/// the slots, slid to the selection, the template hidden, the label, the
/// header, the highlight pulsing and the end arrows gone.
pub fn icon_screen(
    package: &Package,
    rows: &[IconRow],
    selected: usize,
    slide: f32,
    header: Option<&str>,
    pulse_ms: f32,
) -> Changes {
    let mut changes = Changes::default();
    let (position, size) = icon_master(package);
    // The row's constructor hides its template once it has read it
    // (`0x5435D0`, `0x54370A`): the front end's `OPTION_MASTER`s have no
    // `Init` chain to hide them, unlike the in-game screens'.
    changes.object("OPTION_MASTER").hidden = Some(true);
    touch_layout::set(package, touch_layout::Rows::Icons { selected });
    // Every `option_n` the package has (the pause screens' ten, the rim
    // screens' twenty and the spinners' thirty).
    // The Quick Race track select's scroller (`0x5435D0` with `ICON_MASTER`
    // and `TRACK_ICON`, the screen's constructor `0x4E2F30`): forty slots of one name,
    // addressed by index, each taking a row of those around the selection.
    let tracks = package.named("TRACK_ICON");
    if package.named("option_1").is_empty() && !tracks.is_empty() {
        changes.object("ICON_MASTER").hidden = Some(true);
        let first = selected
            .saturating_sub(tracks.len() / 2)
            .min(rows.len().saturating_sub(tracks.len()));
        for (k, &object) in tracks.iter().enumerate() {
            let index = first + k;
            let change = changes.by_index.entry(object).or_default();
            match rows.get(index).and_then(|row| {
                Some((row, scroller::slot(index, selected, slide, position, size)?))
            }) {
                Some((row, placed)) => {
                    change.hidden = Some(false);
                    change.texture = Some(row.icon);
                    change.position = Some(placed.centre);
                    change.size = Some(placed.size);
                    change.alpha = Some((placed.alpha * 255.0).round() as u8);
                }
                None => change.hidden = Some(true),
            }
        }
    }
    let slots = (1..=64)
        .take_while(|n| !package.named(&format!("option_{n}")).is_empty())
        .count()
        .max(if tracks.is_empty() { 10 } else { 0 });
    for slot in 0..slots {
        let change = changes.object(&format!("option_{}", slot + 1));
        match rows
            .get(slot)
            .and_then(|row| Some((row, scroller::slot(slot, selected, slide, position, size)?)))
        {
            Some((row, placed)) => {
                change.hidden = Some(false);
                change.texture = Some(row.icon);
                change.position = Some(placed.centre);
                change.size = Some(placed.size);
                change.alpha = Some((placed.alpha * 255.0).round() as u8);
            }
            None => change.hidden = Some(true),
        }
    }
    if let Some(row) = rows.get(selected) {
        changes.object("ICON_TITLE").text = Some(row.label.clone());
    }
    if let Some(header) = header {
        changes.object("HEADER_TEXT").text = Some(header.to_string());
    }
    changes.object("U2_ICON_HIGHLIGHT").script =
        Some((feng_hash("ANIMATE"), pulse_ms.rem_euclid(1000.0)));
    changes.object("SCROLLBAR_ARROW_1").hidden = Some(selected == 0);
    changes.object("SCROLLBAR_ARROW_2").hidden = Some(selected + 1 >= rows.len());
    scroll_tab(&mut changes, package, selected, rows.len());
    // Free roam locks nothing and has no player name (ours), on the screens
    // that carry them; a shop shows its bank over this with `bank_line`.
    for name in ["LOCK_MASTER", "PLAYER_NAME", "PLAYER_CASH"] {
        changes.object(name).hidden = Some(true);
    }
    changes
}

/// A greyed row's alpha in an icon scroller that will not select one
/// (`0x51FD60` with the list's `+0x30` 0: `0x78A584`'s 150 for the row's
/// own `+0x1F`, times the slot's fade).
pub const ICON_GREYED_ALPHA: u8 = 150;

/// Row `slot` of an [`icon_screen`] drawn greyed: its slot's alpha at
/// [`ICON_GREYED_ALPHA`] of the scroller's.
pub fn grey_icon(changes: &mut Changes, slot: usize) {
    let change = changes.object(&format!("option_{}", slot + 1));
    if let Some(alpha) = change.alpha {
        change.alpha = Some((u32::from(alpha) * u32::from(ICON_GREYED_ALPHA) / 255) as u8);
    }
}

/// `ScrollBar_Handle`, the tab along a screen's `SCROLLBAR_BACKING`, at the
/// selection's share of it, across or down as the backing runs (ours: its
/// placement is not traced).
pub fn scroll_tab(changes: &mut Changes, package: &Package, selected: usize, count: usize) {
    let share = if count > 1 {
        selected as f32 / (count - 1) as f32
    } else {
        0.0
    };
    let ([x, y], [w, h]) = master(package, "SCROLLBAR_BACKING", ([3.0, -52.0], [562.0, 8.0]));
    changes.object("ScrollBar_Handle").position = Some(if w >= h {
        [x - w * 0.5 + 8.0 + share * (w - 16.0), y]
    } else {
        [x, y - h * 0.5 + 8.0 + share * (h - 16.0)]
    });
}

/// An icon row's offset with `rows` rows slid past the template: each row the
/// template's width and the spacing (`scroller::target` for a whole row).
pub fn row_offset(package: &Package, rows: f32) -> f32 {
    let (_, size) = icon_master(package);
    -rows * (size[0] + scroller::SPACING)
}

/// The icon row's template, `OPTION_MASTER` (the track select's
/// `ICON_MASTER`): where the selected slot sits and its size.
pub fn icon_master(package: &Package) -> ([f32; 2], [f32; 2]) {
    let master = package
        .named("OPTION_MASTER")
        .first()
        .copied()
        .or_else(|| package.named("ICON_MASTER").first().copied())
        .map(|index| package.objects[index].init_state())
        .unwrap_or_default();
    if master.len() >= 17 {
        (
            [float(&master, 7), float(&master, 8)],
            [float(&master, 14), float(&master, 15)],
        )
    } else {
        ([0.4, -14.3], [118.0, 59.0])
    }
}

/// One row of the options list (`UI_PauseOptions`, `FENG.md` 3.3).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ListRow {
    pub name: String,
    pub value: String,
    /// The value steps left and right: the focused row shows its arrows.
    pub arrows: bool,
    /// A slider's place, 0 to 1: the list's slider, the value left of it.
    pub slider: Option<f32>,
    /// Greyed, as `DISABLE` colours it.
    pub greyed: bool,
    /// Passed over by the cursor and by a tap: a greyed setting
    /// (`pause_menu::Menu::greyed`), as the original's list never selects a
    /// disabled row (`0x538530`). Other greyed rows are still selected and
    /// refuse.
    pub skip: bool,
    /// Not the original's: a row the port adds, or a setting whose default
    /// is not the original's. Its name is drawn in [`list::NOT_ORIGINAL`]
    /// when not focused, where it once carried the word "(ours)" (run
    /// 0269: no such text on the menus).
    pub ours: bool,
    /// The value's colour when not focused (ours): a Developer page's
    /// [`list::NOT_ORIGINAL`] at its default, [`list::CHANGED`] off it;
    /// `None` as the list draws it.
    pub value_colour: Option<[u8; 4]>,
}

/// The options list (`0x552780`, `0x51FF80`, `0x52FDB0`, `0x549850`,
/// `0x530AA0`): rows 36 apart from `TITLE_MASTER`'s top, the title master's
/// height; seven shown; each row's name at the title master's left and its
/// value in `DATA_MASTER`'s box, the arrows at that box's two ends and a
/// slider between them.
pub mod list {
    /// Rows shown at once, `+0x134`.
    pub const VISIBLE: usize = 7;
    /// Row slots in `UI_PauseOptions`; only the first seven carry a slider.
    pub const SLOTS: usize = 11;
    /// A row's name and value sit this far above its top (`0x787ADC`).
    pub const TEXT_RISE: f32 = 3.0;
    /// Between an arrow and the slider (`0x788210`).
    pub const ARROW_GAP: f32 = 9.0;
    /// A slider's value starts this far left of the value's box (`0x785B80`).
    pub const SLIDER_VALUE_LEFT: f32 = 50.0;
    /// The knob's travel is inset this far at each end (`+0xAC`, set by
    /// `0x549850`).
    pub const SLIDER_INSET: f32 = 4.0;
    /// The arrows `0x549850` binds: `U2_MENU_ARROW_WHITE` on both, the left
    /// one turned in the package (a slider built with its flag clear takes
    /// `U2_MENU_MINUS` and `U2_MENU_PLUS` instead).
    pub const ARROW: u32 = 0x9943_D584;
    /// The slider's groove in `U2_temp_sliderBG`, 256 by 32: its alpha spans
    /// columns 46 to 210, which the runtime crops to so the groove fills the
    /// base (ours: the original draws the whole texture).
    pub const GROOVE_UV: [f32; 4] = [46.0 / 256.0, 0.0, 211.0 / 256.0, 1.0];
    /// The groove's middle, down from the row's top: rows 8 to 15 of 32.
    pub const GROOVE_MIDDLE: f32 = 12.0;
    /// A row that is not the original's, its name's colour when not focused
    /// (ours: the original's lists have only white, lime and grey).
    pub const NOT_ORIGINAL: [u8; 4] = [120, 190, 255, 255];
    /// A Developer page's value off its default, when not focused (ours).
    pub const CHANGED: [u8; 4] = [207, 128, 48, 255];
}

/// A template's centre and size, or `fallback` if the package has none.
pub fn master(
    package: &Package,
    name: &str,
    fallback: ([f32; 2], [f32; 2]),
) -> ([f32; 2], [f32; 2]) {
    package
        .named(name)
        .first()
        .map(|&index| package.objects[index].init_state())
        .filter(|words| words.len() >= 17)
        .map_or(fallback, |words| {
            (
                [float(&words, 7), float(&words, 8)],
                [float(&words, 14), float(&words, 15)],
            )
        })
}

/// The middle of a group's children across, relative to the group, by their
/// stored places and sizes; 0 for a group with none.
pub fn children_centre(package: &Package, index: usize) -> f32 {
    let (mut low, mut high) = (f32::MAX, f32::MIN);
    for &child in &package.objects[index].children {
        let words = package.objects[child].init_state();
        if words.len() >= 17 {
            let (x, half) = (float(&words, 7), float(&words, 14) * 0.5);
            low = low.min(x - half);
            high = high.max(x + half);
        }
    }
    if low <= high {
        (low + high) * 0.5
    } else {
        0.0
    }
}

/// What the options list's code sets: the rows in their slots from `first`,
/// the focused one highlighted with its arrows, sliders drawn by their
/// value, the headers, the scrollbar. `fonts` measures a slider's value,
/// which is placed by its left edge.
#[allow(clippy::too_many_arguments)]
pub fn options_list(
    package: &Package,
    fonts: &HashMap<u32, Font>,
    rows: &[ListRow],
    selected: usize,
    first: usize,
    header: Option<&str>,
    page: Option<&str>,
    pulse_ms: f32,
) -> Changes {
    options_list_showing(
        package,
        fonts,
        rows,
        selected,
        first,
        list::VISIBLE,
        header,
        page,
        pulse_ms,
    )
}

/// [`options_list`] showing `visible` rows, for a list in a smaller box (the
/// performance shop's parts, `UI_BuyPerformanceParts`).
#[allow(clippy::too_many_arguments)]
pub fn options_list_showing(
    package: &Package,
    fonts: &HashMap<u32, Font>,
    rows: &[ListRow],
    selected: usize,
    first: usize,
    visible: usize,
    header: Option<&str>,
    page: Option<&str>,
    pulse_ms: f32,
) -> Changes {
    let mut changes = Changes::default();
    let slots = slot_objects(package, "OPTION_NAME_").len().max(list::SLOTS);
    touch_layout::set(
        package,
        touch_layout::Rows::List {
            slots: (1..=slots).collect(),
            first,
            selected,
            steps: rows.iter().map(|row| row.arrows).collect(),
            greyed: rows.iter().map(|row| row.skip).collect(),
        },
    );
    let ([tx, ty], [tw, th]) = master(package, "TITLE_MASTER", ([-150.2, -120.9], [240.0, 36.0]));
    let ([dx, dy], [dw, dh]) = master(package, "DATA_MASTER", ([124.7, -122.9], [231.2, 32.0]));
    let (title_left, title_top) = (tx - tw * 0.5, ty - th * 0.5);
    let (data_left, data_top) = (dx - dw * 0.5, dy - dh * 0.5);
    // The value's font and size, to put a slider's value by its left edge.
    let value_scale = master(package, "OPTION_DATA_1", ([0.0; 2], [0.8, 0.8])).1[0];
    let value_font = package
        .named("OPTION_DATA_1")
        .first()
        .and_then(|&index| package.objects[index].resource)
        .and_then(|r| package.resources.get(r))
        .and_then(|resource| {
            let stem = resource
                .name
                .rsplit_once('.')
                .map_or(&*resource.name, |(stem, _)| stem);
            fonts.get(&feng_hash(stem))
        });
    let highlight = feng_hash("HIGHLIGHT");
    let unhighlight = feng_hash("UNHIGHLIGHT");
    let grey = [155, 155, 155, 255];
    for slot in 0..slots {
        let n = slot + 1;
        let shown = (slot < visible)
            .then(|| rows.get(first + slot).map(|row| (first + slot, row)))
            .flatten();
        let slider_parts = (slot < list::VISIBLE.min(visible)).then(|| {
            [
                format!("SLIDER_BASE_{n}"),
                format!("SLIDER_KNOB_{n}"),
                format!("SLIDER_BEG_{n}"),
                format!("SLIDER_END_{n}"),
                format!("SLIDER_HANDLE_{n}"),
            ]
        });
        let Some((index, row)) = shown else {
            for name in [
                format!("OPTION_NAME_{n}"),
                format!("OPTION_DATA_{n}"),
                format!("LEFT_ARROW_{n}"),
                format!("RIGHT_ARROW_{n}"),
                format!("OPTION_BACKING_{n}"),
            ]
            .into_iter()
            .chain(slider_parts.into_iter().flatten())
            {
                changes.object(&name).hidden = Some(true);
            }
            continue;
        };
        let focused = index == selected;
        let top = title_top + slot as f32 * th;
        let text_top = top - list::TEXT_RISE;
        // The value's box steps with the title (`0x549850`).
        let box_top = data_top + slot as f32 * th;
        // `HIGHLIGHT` pulses the focused row's lime; `UNHIGHLIGHT` leaves the
        // rest white; `DISABLE` greys.
        let script = if focused {
            Some((highlight, pulse_ms.rem_euclid(1200.0)))
        } else {
            Some((unhighlight, 0.0))
        };
        // A row's backing box, where the screen has them (`UI_Options.fng`),
        // centred across the row's content, the name's left to the value
        // box's right (ours: `OPTION_BACKING_` is named by `0x552780`, its
        // placement not traced). The stored x is parked off the screen and
        // steps 10 a row, which drew v77.1's bars askew off the panel.
        let backing_name = format!("OPTION_BACKING_{n}");
        if let Some(&backing_index) = package.named(&backing_name).first() {
            let content_centre = (title_left + data_left + dw) * 0.5;
            let x = content_centre - children_centre(package, backing_index);
            let backing = changes.object(&backing_name);
            backing.hidden = Some(false);
            backing.position = Some([x, ty + slot as f32 * th - 3.0]);
            backing.script = if focused {
                Some((highlight, 0.0))
            } else {
                Some((unhighlight, 0.0))
            };
        }
        let name = changes.object(&format!("OPTION_NAME_{n}"));
        name.hidden = Some(false);
        name.text = Some(row.name.clone());
        name.position = Some([title_left, text_top]);
        name.script = script;
        if row.greyed {
            name.colour = Some(grey);
        } else if row.ours && !focused {
            name.colour = Some(list::NOT_ORIGINAL);
        }
        let value_x = match (row.slider, value_font) {
            (Some(_), Some(font)) => {
                data_left - list::SLIDER_VALUE_LEFT
                    + font.text_width(&row.value) * value_scale * 0.5
            }
            (Some(_), None) => data_left - list::SLIDER_VALUE_LEFT,
            (None, _) => data_left + dw * 0.5,
        };
        let value = changes.object(&format!("OPTION_DATA_{n}"));
        value.hidden = Some(row.value.is_empty());
        value.text = Some(row.value.clone());
        value.position = Some([value_x, box_top - list::TEXT_RISE]);
        value.script = script;
        if row.greyed {
            value.colour = Some(grey);
        } else if let Some(colour) = row.value_colour.filter(|_| !focused) {
            value.colour = Some(colour);
        }
        // The arrows at the value box's ends, 24 across, on the focused row.
        let arrows = row.arrows && focused && !row.greyed;
        for (name, x) in [
            (format!("LEFT_ARROW_{n}"), data_left + 12.0),
            (format!("RIGHT_ARROW_{n}"), data_left + dw - 12.0),
        ] {
            let arrow = changes.object(&name);
            arrow.hidden = Some(!arrows);
            arrow.texture = Some(list::ARROW);
            arrow.position = Some([x, box_top + 12.0]);
            arrow.script = Some((highlight, 180.0));
        }
        let Some([base, knob, beg, end, handle]) = slider_parts else {
            continue;
        };
        match row.slider {
            Some(share) => {
                let base_left = data_left + 24.0 + list::ARROW_GAP;
                let base_width = dw - 2.0 * (24.0 + list::ARROW_GAP);
                let middle = box_top + list::GROOVE_MIDDLE;
                let base_change = changes.object(&base);
                base_change.hidden = Some(false);
                base_change.position = Some([base_left + base_width * 0.5, box_top + 16.0]);
                base_change.size = Some([base_width, 32.0]);
                base_change.uv = Some(list::GROOVE_UV);
                let start = base_left + list::SLIDER_INSET;
                let travel = base_width - 2.0 * list::SLIDER_INSET;
                let at = start + share.clamp(0.0, 1.0) * travel;
                let fill = changes.object(&handle);
                fill.hidden = Some(at - start < 0.5);
                fill.position = Some([(start + at) * 0.5, middle]);
                fill.size = Some([(at - start).max(0.0), 5.8]);
                // The fill's rounded ends: `U2_temp_slider_fill_corner`'s cap
                // is the right 7 of its 16 columns, turned for the end.
                let cap = changes.object(&beg);
                cap.hidden = Some(false);
                cap.position = Some([start - 2.2, middle]);
                let cap = changes.object(&end);
                cap.hidden = Some(false);
                cap.position = Some([at + 2.2, middle]);
                // The tab's dot is at (7.5, 4.5) of its 16 by 16.
                let tab = changes.object(&knob);
                tab.hidden = Some(false);
                tab.position = Some([at + 0.5, middle + 3.5]);
            }
            None => {
                for name in [base, knob, beg, end, handle] {
                    changes.object(&name).hidden = Some(true);
                }
            }
        }
    }
    if let Some(header) = header {
        changes.object("HEADER_TEXT").text = Some(header.to_string());
    }
    if let Some(page) = page {
        changes.object("HEADER_TEXT2").text = Some(page.to_string());
    }
    // The scrollbar's tab and arrows when the rows do not fit (the list
    // base `0x552A42` hides them, `0x538080` shows them for a list that
    // scrolls). Its backing is the open broadcast's `FADEIN`, never hidden:
    // `UI_PauseOptions` (`0x4D93C0`) and `UI_QRModeOptions` (`0x4EF3F0`) are
    // `0x552780` lists.
    let scrolls = rows.len() > visible;
    changes.object("SCROLLBAR_ARROW_1").hidden = Some(!scrolls || selected == 0);
    changes.object("SCROLLBAR_ARROW_2").hidden = Some(!scrolls || selected + 1 >= rows.len());
    scroll_tab(&mut changes, package, selected, rows.len());
    changes.object("ScrollBar_Handle").hidden = Some(!scrolls);
    changes
}

/// One of the shops' readout bars (`0x540C10`, placed by `0x5273A0`): the
/// installed value in green from the groove's left, the preview beyond it in
/// the package's `TOGREATER` colour or back to it in `TOLESSER`'s, the
/// handle at the installed value. The groove runs 46 in from each end of the
/// 256-wide backing (`0x547A00` passes 46), which is where
/// `U2_temp_sliderBG`'s own groove is. Every part keeps its stored height.
pub struct StatBar<'a> {
    pub backing: &'a str,
    pub current: &'a str,
    pub preview: &'a str,
    pub cap: &'a str,
    pub handle: Option<&'a str>,
}

/// The bars' groove inset (`0x547A00`).
pub const BAR_INSET: f32 = 46.0;

pub fn stat_bar(
    changes: &mut Changes,
    package: &Package,
    bar: &StatBar,
    current: f32,
    preview: f32,
) {
    let ([bx, _], [bw, _]) = master(package, bar.backing, ([0.0; 2], [256.0, 32.0]));
    let left = bx - bw * 0.5 + BAR_INSET;
    let width = (bw - 2.0 * BAR_INSET).max(1.0);
    let at = |value: f32| left + value.clamp(0.0, 1.0) * width;
    let (now, then) = (at(current), at(preview));
    let y = |name: &str| master(package, name, ([0.0; 2], [1.0; 2])).0[1];
    let fill = changes.object(bar.current);
    fill.hidden = Some(now - left < 0.5);
    fill.position = Some([(left + now) * 0.5, y(bar.current)]);
    fill.size = Some([
        (now - left).max(0.0),
        master(package, bar.current, ([0.0; 2], [1.0, 5.8])).1[1],
    ]);
    let preview_height = master(package, bar.preview, ([0.0; 2], [1.0, 5.8])).1[1];
    let preview_y = y(bar.preview);
    let change = changes.object(bar.preview);
    change.hidden = Some((then - now).abs() < 0.5);
    change.position = Some([(now + then) * 0.5, preview_y]);
    change.size = Some([(then - now).abs(), preview_height]);
    change.script = Some((
        feng_hash(if then >= now { "TOGREATER" } else { "TOLESSER" }),
        0.0,
    ));
    let cap_y = y(bar.cap);
    changes.object(bar.cap).position = Some([left - 2.2, cap_y]);
    if let Some(handle) = bar.handle {
        let handle_y = y(handle);
        changes.object(handle).position = Some([now + 0.5, handle_y]);
    }
}

/// The package screen's three bars (`0x547A00`), by their names in
/// `UI_ChoosePerformancePackage`.
pub const PACKAGE_BARS: [StatBar<'static>; 3] = [
    StatBar {
        backing: "ACCEL_BACKING",
        current: "ACCEL_CUR",
        preview: "ACCEL_PREVIEW",
        cap: "ACCEL_END_CAP",
        handle: Some("ACCEL_HANDLE"),
    },
    StatBar {
        backing: "TOP_SPEED_BACKING",
        current: "TOP_SPEED_CUR",
        preview: "TOP_SPEED_PREVIEW",
        cap: "TOP_SPEED_END_CAP",
        handle: Some("TOP_SPEED_HANDLE"),
    },
    StatBar {
        backing: "HANDLING_BACKING",
        current: "HANDLING_CUR",
        preview: "HANDLING_PREVIEW",
        cap: "HANDLING_END_CAP",
        handle: Some("HANDLING_HANDLE"),
    },
];

/// The parts screen's two bars (`0x547E30`).
pub const PART_BARS: [StatBar<'static>; 2] = [
    StatBar {
        backing: "TORQUE_BACKING",
        current: "TORQUE_CURRENT_BAR",
        preview: "TORQUE_PREVIEW_BAR",
        cap: "TORQUE_LEFT_CAP",
        handle: None,
    },
    StatBar {
        backing: "HORSEPOWER_BACKING",
        current: "HORSEPOWER_CURRENT_BAR",
        preview: "HORSEPOWER_PREVIEW_BAR",
        cap: "HORSEPOWER_LEFT_CAP",
        handle: None,
    },
];

/// Money as the original prints it, `%$d` (`0x43E950`): the digits grouped
/// in threes by the language's separator (`0x7EB3F1`, which the switch
/// `0x512360` sets: a comma in English, `language::Language::separators`),
/// and no currency sign, so a bank reads "98,765,954".
pub fn money(amount: u32) -> String {
    money_grouped(amount, crate::language::current().separators().0)
}

/// [`money`] with its separator.
pub fn money_grouped(amount: u32, separator: char) -> String {
    let digits = amount.to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3);
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(separator);
        }
        out.push(digit);
    }
    out
}

/// The bottom bar's bank line: `PLAYER_CASH` printed `%$d` from the bank
/// (`0x861E74`, the shops' handlers `0x5501E0` and `0x566490`), in the place
/// it shares with `PLAYER_NAME`, which goes. Its `Init` chains to `HIDE`, so
/// it is shown by its `FADE_IN`, held at its end (ours: on the PC the help
/// bar `UI_PC_Help_Bar` shows the bank, `0x537E60`, and this one's group is
/// hidden by its flag `0x40`; the bank stays here until the help bar is
/// drawn).
pub fn bank_line(changes: &mut Changes, bank: u32) {
    changes.object("PLAYER_NAME").hidden = Some(true);
    let cash = changes.object("PLAYER_CASH");
    cash.hidden = Some(false);
    cash.text = Some(money(bank));
    cash.script = Some((feng_hash("FADE_IN"), BANK_FADE_IN_MS));
}

/// `PLAYER_CASH`'s `FADE_IN` runs 320 ms on every screen that has it.
pub const BANK_FADE_IN_MS: f32 = 320.0;

/// The selected row's padlock as `0x51DF00` sets it: `SHOW` on
/// `LOCK_MASTER` for a locked row, `HIDE` otherwise (`0x51CF70`), both a
/// single key. `LOCK_MASTER`'s `Init` chains to `HIDE`, so without `SHOW`
/// it draws nothing.
pub fn padlock(changes: &mut Changes, locked: bool) {
    let lock = changes.object("LOCK_MASTER");
    lock.hidden = Some(!locked);
    lock.script = Some((feng_hash(if locked { "SHOW" } else { "HIDE" }), 0.0));
}

/// `message` delivered to `package` as `0x541FC0` routes it (`Targ`), as a
/// screen stands once the scripts it sets have run: each object it reaches
/// runs its response's set script (`0x52C7C0`'s command 0), held at its
/// end, into `changes` by the object's hash (ours: static, as the rest;
/// the shipped responses this serves set one script each, unconditioned).
/// A script set after this, by the same hash, replaces it.
pub fn deliver_held(changes: &mut Changes, package: &Package, message: u32) {
    deliver_with(changes, package, message, |script| script.length as f32);
}

/// [`deliver_held`] `ms` after the message: each script it sets that far
/// in, so a fade plays out and then holds at its end.
pub fn deliver_at(changes: &mut Changes, package: &Package, message: u32, ms: f32) {
    deliver_with(changes, package, message, |_| ms.max(0.0));
}

fn deliver_with(
    changes: &mut Changes,
    package: &Package,
    message: u32,
    at: impl Fn(&Script) -> f32,
) {
    let Some(guids) = package.targets.get(&message) else {
        return;
    };
    for guid in guids {
        let Some(object) = package.objects.iter().find(|object| object.guid == *guid) else {
            continue;
        };
        let Some(script) = object
            .responses
            .iter()
            .find(|response| response.message == message)
            .and_then(|response| {
                response
                    .commands
                    .iter()
                    .rev()
                    .find(|command| command.id == COMMAND_SET_SCRIPT)
            })
            .and_then(|command| object.script(command.param))
        else {
            continue;
        };
        changes.by_hash.entry(object.hash).or_default().script = Some((script.id, at(script)));
    }
}

/// One part of a package's contents: its name, its price or `None` for one
/// fitted or owned already (what the original leaves out of the total), and
/// whether it is on the car and whether it was bought. The original's row
/// (`0x53B7B0`, and the parts list's `0x53B870`) writes in the price's place
/// "Installed" (`INSTALLED`) for a part on the car, "Owned" (`OWNED`) for
/// one bought and off it, else its price, and runs its `Purchased` script
/// on the price alone for the first two: (207, 128, 48), orange, whose
/// event shows the dot beside it in the same orange. The name keeps its
/// white.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PackagePart {
    pub name: String,
    pub price: Option<u32>,
    pub installed: bool,
    pub owned: bool,
}

impl PackagePart {
    /// Whether the original marks it bought: installed or owned.
    pub fn purchased(&self) -> bool {
        self.installed || self.owned || self.price.is_none()
    }

    /// The text in its price's place, given the words for "Installed" and
    /// "Owned" (the language file's `INSTALLED` and `OWNED`).
    pub fn price_text(&self, installed: &str, owned: &str) -> String {
        if self.installed {
            installed.to_string()
        } else if self.owned || self.price.is_none() {
            owned.to_string()
        } else {
            money(self.price.unwrap_or(0))
        }
    }
}

/// What the package screen shows (`UI_ChoosePerformancePackage`, rows by
/// `0x556E60`): the rows as icons, and for a package row its contents, the
/// discount and the total; the three bars installed against highlighted.
#[derive(Clone, Debug, Default)]
pub struct PackageScreen {
    /// The category's label (`0x50F1E0` of `0x838994`, set on `HEADER_TEXT`
    /// as a label by `0x495460` in `0x5620D0`): `None` where a file lacks
    /// it, the package's own text left as the original leaves it.
    pub header: Option<String>,
    pub rows: Vec<IconRow>,
    pub selected: usize,
    pub slide: f32,
    /// The highlighted package's parts, when a package is highlighted.
    pub contents: Option<Vec<PackagePart>>,
    /// The discount's label and amount ("10% Discount:", or not applicable).
    pub discount: (String, String),
    pub total: String,
    /// ACCELERATION, TOP SPEED, HANDLING: installed and previewed.
    pub bars: [(f32, f32); 3],
    /// The words for a part installed and a part owned (`INSTALLED`,
    /// `OWNED`).
    pub words: (String, String),
}

/// The package screen's objects the code fills by hash.
pub mod package_screen {
    pub const ROW_LABEL: u32 = 0x0666_176B;
    pub const CONTENTS: u32 = 0x3D3F_9F04;
    pub const DISCOUNT: u32 = 0xBE86_93E1;
    pub const DISCOUNT_LABEL: u32 = 0x06E0_C9A8;
    pub const TOTAL: u32 = 0x0380_B632;
    /// "Total Cost:".
    pub const TOTAL_LABEL: u32 = 0x89CA_4FDB;
}

/// The prices of a shop's screen hidden: a browser's part's, a paint's
/// (`0x55D195`), the cart's total (`0x545460`) and the package screen's
/// total and discount with their labels (`0x5624DD`): what a list that sells
/// nothing shows.
pub fn hide_prices(changes: &mut Changes) {
    for hash in [
        browser::PART_PRICE,
        browser::TOTAL_GROUP,
        paint_screen::PRICE,
        package_screen::TOTAL_LABEL,
        package_screen::DISCOUNT,
        package_screen::DISCOUNT_LABEL,
    ] {
        changes.by_hash.entry(hash).or_default().hidden = Some(true);
    }
}

pub fn package_screen(package: &Package, view: &PackageScreen, pulse_ms: f32) -> Changes {
    let mut changes = icon_screen(
        package,
        &view.rows,
        view.selected,
        view.slide,
        view.header.as_deref(),
        pulse_ms,
    );
    if let Some(row) = view.rows.get(view.selected) {
        changes
            .by_hash
            .entry(package_screen::ROW_LABEL)
            .or_default()
            .text = Some(row.label.clone());
    }
    changes.object("LOCK_MASTER").hidden = Some(true);
    // Free roam has no player name (ours); the bank is `bank_line`'s.
    changes.object("PLAYER_NAME").hidden = Some(true);
    changes.object("PLAYER_CASH").hidden = Some(true);
    match &view.contents {
        Some(parts) => {
            changes
                .by_hash
                .entry(package_screen::CONTENTS)
                .or_default()
                .hidden = Some(false);
            for slot in 0..4 {
                let n = slot + 1;
                let name_key = format!("PartName_{n}");
                let price_key = format!("PartPrice_{n}");
                match parts.get(slot) {
                    Some(part) => {
                        // `0x53B7B0`: the name as its `Init` leaves it; the
                        // price `Purchased` for a part installed or owned,
                        // else `Init`; the price's `Purchased` sends its
                        // event to the dot, every dot `Hide` first
                        // (`0x547B60`).
                        let purchased = part.purchased();
                        let name = changes.object(&name_key);
                        name.hidden = Some(false);
                        name.text = Some(part.name.clone());
                        let price = changes.object(&price_key);
                        price.hidden = Some(false);
                        price.text = Some(part.price_text(&view.words.0, &view.words.1));
                        price.script = purchased.then_some((feng_hash("PURCHASED"), 20.0));
                        let dot = changes.object(&format!("PURCHASED_ICON_{n}"));
                        dot.hidden = Some(!purchased);
                        dot.script = purchased.then_some((feng_hash("PURCHASED"), 0.0));
                    }
                    None => {
                        changes.object(&name_key).hidden = Some(true);
                        changes.object(&price_key).hidden = Some(true);
                        changes.object(&format!("PURCHASED_ICON_{n}")).hidden = Some(true);
                    }
                }
            }
            changes
                .by_hash
                .entry(package_screen::DISCOUNT_LABEL)
                .or_default()
                .text = Some(view.discount.0.clone());
            changes
                .by_hash
                .entry(package_screen::DISCOUNT)
                .or_default()
                .text = Some(view.discount.1.clone());
            changes
                .by_hash
                .entry(package_screen::TOTAL)
                .or_default()
                .text = Some(view.total.clone());
        }
        None => {
            changes
                .by_hash
                .entry(package_screen::CONTENTS)
                .or_default()
                .hidden = Some(true);
        }
    }
    for (bar, (current, preview)) in PACKAGE_BARS.iter().zip(view.bars) {
        stat_bar(&mut changes, package, bar, current, preview);
    }
    changes
}

/// The in-game World Map's objects the code fills (`UI_InGame_WorldMap.fng`,
/// item 71): by hash where the code finds them by name, by package GUID
/// where they have none.
pub mod world_map_screen {
    /// The image the track's map goes on (`0x4E0440`, `0x537A60`).
    pub const IMAGE: u32 = 0x90FE_80F3;
    /// The cursor's group and its two rings (`Minimap_GPS_Selector`,
    /// `PULSE`, 1.6 s).
    pub const RINGS: u32 = 933_337;
    pub const RING_A: u32 = 932_573;
    pub const RING_B: u32 = 933_270;
    pub const PULSE_MS: f32 = 1_600.0;
    /// The region's label `0x4CBDA0` writes (`0x42FAAD5A`, by GUID), and
    /// the package's other "Full Map" over it, which no code writes:
    /// hidden (ours). The triggers' glyphs by the arrows either side.
    pub const REGION: u32 = 944_283;
    pub const STALE_REGION: u32 = 927_982;
    pub const LTRIGGER: u32 = 927_980;
    pub const RTRIGGER: u32 = 927_981;
    /// The buttons' words: BUTTON1's, SELECT's (the original's Accept, on
    /// the legend's row) and CANCEL's texts; then, on a second line of the
    /// port's own, two of the glyphs' strings, which the port draws no
    /// glyph on (ours). CANCEL's glyph is not drawn.
    pub const TEXTS: [u32; 5] = [920_028, 927_716, 927_854, 920_029, 927_715];
    pub const CANCEL_GLYPH: u32 = 927_855;
    /// Each text in its glyph's column, the two lines about the package's
    /// one at 200 (ours): the last text ran off the frame. SELECT's stand
    /// left of its glyph's -20 and CANCEL's of its 202, for the longer
    /// languages' words and Korean's wider letters.
    pub const TEXT_PLACES: [[f32; 2]; 5] = [
        [-276.0, 191.0],
        [-110.0, 191.0],
        [186.0, 191.0],
        [-276.0, 206.0],
        [-110.0, 206.0],
    ];
    /// The texts' scale and colour, which the glyphs' strings take.
    pub const TEXT_SCALE: f32 = 0.7;
    pub const TEXT_COLOUR: [u8; 4] = [192, 192, 192, 255];
    /// A category left out: the sponsor's cross where its tick is, in the
    /// colour of the object `0xC11804C2` (the row's `+0x1C`, `0x4B0D50`; the
    /// tick's of `0xDD9EF5FF`, `+0x18`), and the icon at this alpha
    /// (`0x496920`).
    pub const TICK_COLOUR: [u8; 4] = [48, 207, 48, 255];
    pub const CROSS_COLOUR: [u8; 4] = [114, 16, 29, 255];
    pub const FADED_ALPHA: u8 = 60;
    /// The legend's rows (`DATA_A_1` to `DATA_D_14`, `ICON_BACKING_n`).
    pub const LEGEND_ROWS: usize = 14;
}

/// The minimap's filter note in `HUD_SingleRace.fng`: a green light and the
/// package's own "Filter" on a backing beside the disc. The minimap's
/// feature holds it (`+0x20`, `0x4F75BE`) and `0x4DA640` shows it whenever
/// the disc draws with a category crossed out on the World Map
/// (`0x500400`, a filter byte at 0), in a career outside a race
/// (`0x500B60`). It has its `Init` alone.
pub const MAP_FILTER_GROUP: u32 = 0xD80C_97E1;

/// The changes that draw [`MAP_FILTER_GROUP`] alone of its package.
pub fn map_filter_note() -> Changes {
    let mut changes = Changes {
        only: Some([MAP_FILTER_GROUP].into_iter().collect()),
        ..Changes::default()
    };
    changes.by_hash.entry(MAP_FILTER_GROUP).or_default().hidden = Some(false);
    changes
}

/// One legend row as the screen shows it (`0x4EE320`, `0x496A40`).
#[derive(Clone, Debug, PartialEq)]
pub struct LegendLine {
    /// The category's icon on `DATA_B`, by its pack hash, and its tint.
    pub icon: u32,
    pub tint: [u8; 3],
    pub label: String,
    /// The cross on `DATA_D`: the last key met in the row a sponsor's race.
    pub sponsor: bool,
    /// Its category left out of the maps (`+0x24`), and its icon faded for
    /// it: not on the row just stepped to, whose highlight brings the icon
    /// back whole (`0x496C50`).
    pub hidden: bool,
    pub faded: bool,
}

/// What the World Map shows.
#[derive(Clone, Debug, PartialEq)]
pub struct WorldMapScreen {
    /// The map's texture and the window's texture coordinates on the image
    /// (`0x4B09E0`'s properties 5 and 6).
    pub map_texture: u32,
    pub uv: [f32; 4],
    pub legend: Vec<LegendLine>,
    pub selected_row: Option<usize>,
    /// Where the cursor's rings stand, on the canvas from its centre.
    pub rings: [f32; 2],
    /// The region's label; none once the window has left the region.
    pub region: Option<String>,
    /// The triggers' and the buttons' words (ours: the runtime draws no
    /// glyphs): L and R, then as [`world_map_screen::TEXTS`].
    pub triggers: [String; 2],
    pub buttons: [String; 5],
    /// The menu bits each button's words press by touch
    /// (`pad_bindings::MenuAction::button`), 0 for none: the words name the
    /// buttons bound now, the key stays the action's.
    pub keys: [u32; 5],
    /// What a tap on a legend row presses on it, as the PC's click takes
    /// the row and flips it at once (`0x4CBE70`).
    pub row_key: u32,
}

/// The World Map's screen: the legend's rows filled in the order met, the
/// rest hidden (`0x4EE320`), each its tick in the original's green or, its
/// category left out, the cross, its category's icon and label and a
/// sponsor's cross (`0x496920`, `0x496A40`), the row picked highlighted and
/// a row left out disabled (`0x496B20`); the map through the window;
/// the cursor's rings pulsing, the second half a period behind the first
/// (ours); the region's label.
pub fn world_map_screen(package: &Package, view: &WorldMapScreen, pulse_ms: f32) -> Changes {
    // The legend's rows, a tap making one current (`world_map::step_legend`
    // from none stepping up from past the last), and the buttons' words,
    // each pressing its key (`fe_touch`).
    touch_layout::set(
        package,
        touch_layout::Rows::Slots {
            stems: ["DATA_A_", "DATA_B_", "DATA_C_", "DATA_D_", "ICON_BACKING_"]
                .map(str::to_string)
                .to_vec(),
            first: 0,
            count: view.legend.len(),
            selected: view.selected_row.unwrap_or(view.legend.len()),
            key: view.row_key,
        },
    );
    touch_layout::set(
        package,
        touch_layout::Rows::Keys {
            keys: ids::TEXTS
                .iter()
                .zip(view.keys)
                .map(|(&guid, bits)| (guid, bits))
                .filter(|&(_, bits)| bits != 0)
                .collect(),
        },
    );
    use world_map_screen as ids;
    let mut changes = Changes::default();
    {
        let image = changes.by_hash.entry(ids::IMAGE).or_default();
        image.texture = Some(view.map_texture);
        image.uv = Some(view.uv);
    }
    // `Button_Highlight` and `Button_Disable`, as the row's label answers
    // them, the first passed on to its icon and its backing (`MsgR`).
    let highlight = feng_hash("HIGHLIGHT");
    let disabled = feng_hash("DISABLED");
    const ICON_PULSE_MS: f32 = 1_200.0;
    for k in 0..ids::LEGEND_ROWS {
        let n = k + 1;
        let names = [
            format!("DATA_A_{n}"),
            format!("DATA_B_{n}"),
            format!("DATA_C_{n}"),
            format!("DATA_D_{n}"),
            format!("ICON_BACKING_{n}"),
        ];
        let Some(line) = view.legend.get(k) else {
            for name in &names {
                changes.object(name).hidden = Some(true);
            }
            continue;
        };
        let [r, g, b] = line.tint;
        let alpha = if line.faded { ids::FADED_ALPHA } else { 255 };
        let tick = changes.object(&names[0]);
        if line.hidden {
            tick.texture = Some(feng_hash("MINIMAP_ICON_CROSS"));
            tick.colour = Some(ids::CROSS_COLOUR);
        } else {
            tick.texture = Some(feng_hash("MINIMAP_ICON_TICK"));
            tick.colour = Some(ids::TICK_COLOUR);
        }
        let icon = changes.object(&names[1]);
        icon.texture = Some(line.icon);
        icon.colour = Some([r, g, b, alpha]);
        if view.selected_row == Some(k) {
            icon.script = Some((highlight, pulse_ms.rem_euclid(ICON_PULSE_MS)));
        }
        changes.object(&names[2]).text = Some(line.label.clone());
        let cross = changes.object(&names[3]);
        if line.sponsor {
            cross.texture = Some(feng_hash("MINIMAP_ICON_CROSS"));
            cross.colour = Some([r, g, b, alpha]);
        } else {
            cross.hidden = Some(true);
        }
        if view.selected_row == Some(k) {
            changes.object(&names[2]).script = Some((highlight, 1_000.0));
            changes.object(&names[4]).script = Some((highlight, 1_000.0));
        } else if line.hidden {
            changes.object(&names[2]).script = Some((disabled, 0.0));
        }
    }
    let pulse = |offset: f32| (pulse_ms + offset).rem_euclid(ids::PULSE_MS);
    for (index, object) in package.objects.iter().enumerate() {
        let change = match object.guid {
            ids::RINGS => Change {
                position: Some(view.rings),
                ..Default::default()
            },
            ids::RING_A => Change {
                script: Some((feng_hash("PULSE"), pulse(0.0))),
                ..Default::default()
            },
            ids::RING_B => Change {
                script: Some((feng_hash("PULSE"), pulse(ids::PULSE_MS * 0.5))),
                ..Default::default()
            },
            ids::STALE_REGION => Change {
                hidden: Some(true),
                ..Default::default()
            },
            ids::REGION => match &view.region {
                Some(text) => Change {
                    text: Some(text.clone()),
                    ..Default::default()
                },
                None => Change {
                    hidden: Some(true),
                    ..Default::default()
                },
            },
            ids::LTRIGGER => Change {
                text: Some(view.triggers[0].clone()),
                ..Default::default()
            },
            ids::RTRIGGER => Change {
                text: Some(view.triggers[1].clone()),
                ..Default::default()
            },
            ids::CANCEL_GLYPH => Change {
                hidden: Some(true),
                ..Default::default()
            },
            guid => match ids::TEXTS.iter().position(|&each| each == guid) {
                Some(slot) => Change {
                    text: Some(view.buttons[slot].clone()),
                    hidden: Some(view.buttons[slot].is_empty()),
                    position: Some(ids::TEXT_PLACES[slot]),
                    size: Some([ids::TEXT_SCALE; 2]),
                    colour: Some(ids::TEXT_COLOUR),
                    ..Default::default()
                },
                None => continue,
            },
        };
        changes.by_index.insert(index, change);
    }
    changes
}

/// An object's place on the canvas (origin at the centre): its Init position
/// through its parents' positions. Their scale and turn are not applied,
/// which suits the groups the shops' code places things under (at 1 and
/// unturned).
pub fn canvas_position(package: &Package, index: usize) -> [f32; 2] {
    let parent_of = |child: usize| {
        package
            .objects
            .iter()
            .position(|object| object.children.contains(&child))
    };
    let mut at = [0.0f32; 2];
    let mut next = Some(index);
    while let Some(object) = next {
        let words = package.objects[object].init_state();
        if words.len() >= 9 {
            at[0] += float(&words, 7);
            at[1] += float(&words, 8);
        }
        next = parent_of(object);
    }
    at
}

/// What the paint screen shows (`UI_Paint`, SHOPS2.md 6.1): the paint types
/// as the icon row, the type's paints as the swatch grid (`PAINT_SWATCH_1` to
/// `_60`, three rows of twenty, each tinted with its paint), the highlight
/// on the selected one, its name and price, and the cart's total.
#[derive(Clone, Debug, Default)]
pub struct PaintScreen {
    pub types: Vec<IconRow>,
    pub selected_type: usize,
    pub slide: f32,
    pub swatches: Vec<[u8; 3]>,
    pub selected: usize,
    pub name: String,
    pub price: String,
    pub total: String,
    /// The swatches have the cursor: the grid and its highlight show.
    /// Choosing an area in the icon row they do not: `0x55CC50` runs
    /// `FadeIn` on the grid on entering, `0x55CE90` `FadeOut` on leaving,
    /// and its `Init` chains to `HIDE`.
    pub focused: bool,
    /// A dialog is up over the screen: `0x53BD20` runs `Dim` on the open
    /// grid (alpha 0), and `UnDim` brings it back once the dialog closes
    /// (`0x563410`).
    pub dimmed: bool,
    /// A vinyl's colours (`0x8389A0` = 1, the colour slots 77 to 92): the
    /// screen's refresh hides the paint's name bar
    /// ([`paint_screen::NAME_BAR`]), so `name` is not drawn.
    pub vinyl_colours: bool,
}

/// The paint screen's objects the code fills by hash.
pub mod paint_screen {
    /// `paint_group`, the swatches' grid (`0x55CC50`, `0x563410`).
    pub const GRID: u32 = 0xDB28_5767;
    /// Its `FadeIn`, 180 ms.
    pub const GRID_FADE_IN_MS: f32 = 180.0;
    pub const SWATCHES: usize = 60;
    /// The swatches a row: `+0x178` of the screen, 0x14 (`0x56AF..`).
    pub const COLUMNS: usize = 20;
    pub const PRICE: u32 = 0x0013_C45E;
    pub const TOTAL: u32 = 0x2F5E_7DA3;
    /// `#031A9C0A`, the bar under the grid holding `Paint_text` (the
    /// paint's name line), its box and the trigger glyphs. The screen's
    /// refresh (`0x5484E0`, its `vt+0x10`, run on entering the swatches
    /// and at each type) sets `Paint_text`'s label to the type's
    /// `<BRAND>_PAINT` and, on a vinyl's colours (`0x8389A0` = 1), hides
    /// this bar (`0x4954E0` at `0x548579`, recursing into the group,
    /// `0x50CA00`); nothing shows it again, so the original draws no name
    /// there. The label it would set, `VINYL_PAINT` (the colour slots'
    /// brand, `0x50F5B0`), is in no language file either.
    pub const NAME_BAR: u32 = 0x031A_9C0A;
}

pub fn paint_screen(package: &Package, view: &PaintScreen, pulse_ms: f32) -> Changes {
    let mut changes = icon_screen(
        package,
        &view.types,
        view.selected_type,
        view.slide,
        None,
        pulse_ms,
    );
    // The swatches have the cursor: the grid is what a tap reaches, and it
    // alone (a type's icon would walk the grid).
    if view.focused {
        touch_layout::take(package);
        touch_layout::set(
            package,
            touch_layout::Rows::Grid {
                selected: view.selected,
                columns: paint_screen::COLUMNS,
            },
        );
    }
    // The grid as `0x55CC50` opens it, its `FadeIn` held at its end, or
    // dimmed under a dialog (`0x53BD20`); closed, as its `Init` and
    // `0x55CE90`'s `FadeOut` leave it, hidden.
    if view.focused {
        changes
            .by_hash
            .entry(paint_screen::GRID)
            .or_default()
            .script = Some(if view.dimmed {
            (feng_hash("DIM"), 0.0)
        } else {
            (feng_hash("FADEIN"), paint_screen::GRID_FADE_IN_MS)
        });
    }
    for slot in 0..paint_screen::SWATCHES {
        let change = changes.object(&format!("PAINT_SWATCH_{}", slot + 1));
        match view.swatches.get(slot) {
            Some(&[r, g, b]) => {
                change.hidden = Some(false);
                change.colour = Some([r, g, b, 255]);
            }
            None => change.hidden = Some(true),
        }
    }
    let highlight = package
        .named(&format!("PAINT_SWATCH_{}", view.selected + 1))
        .first()
        .map(|&index| canvas_position(package, index));
    let change = changes.object("U2_PAINT_HIGHLIGHT");
    change.hidden = Some(!view.focused || highlight.is_none() || view.swatches.is_empty());
    change.position = highlight;
    // The swatch lock (`#23A43844`, `U2_OL_LockIcon`): free roam locks
    // nothing (ours).
    changes.by_hash.entry(0x23A4_3844).or_default().hidden = Some(true);
    if view.vinyl_colours {
        changes
            .by_hash
            .entry(paint_screen::NAME_BAR)
            .or_default()
            .hidden = Some(true);
    } else {
        changes.object("PAINT_TEXT").text = Some(view.name.clone());
    }
    changes.by_hash.entry(paint_screen::PRICE).or_default().text = Some(view.price.clone());
    changes.by_hash.entry(paint_screen::TOTAL).or_default().text = Some(view.total.clone());
    changes
}

/// The individual parts' screen (`UI_BuyPerformanceParts`): the category's
/// parts as a list of name and price, and the torque and power bars with
/// their figures, installed against highlighted.
pub mod parts_screen {
    /// Rows its box shows (ours: the box holds four of its 26-unit rows).
    pub const VISIBLE: usize = 4;
    pub const TORQUE_FIGURE: u32 = 0x1853_1358;
    pub const POWER_FIGURE: u32 = 0x6BB3_2446;
}

/// `purchased` marks the rows installed or owned: a row not focused runs
/// `Purchased` on its value, (207, 128, 48), orange (`0x53B870`); the
/// focused row's `Highlight` leaves it white (`0x52DB40`), as the PC draws
/// the highlighted "Installed" white among orange ones.
#[allow(clippy::too_many_arguments)]
pub fn parts_screen(
    package: &Package,
    fonts: &HashMap<u32, Font>,
    rows: &[ListRow],
    purchased: &[bool],
    selected: usize,
    first: usize,
    bars: [(f32, f32); 2],
    figures: [&str; 2],
    pulse_ms: f32,
) -> Changes {
    let mut changes = options_list_showing(
        package,
        fonts,
        rows,
        selected,
        first,
        parts_screen::VISIBLE,
        None,
        None,
        pulse_ms,
    );
    for slot in 0..parts_screen::VISIBLE {
        let index = first + slot;
        if index != selected && purchased.get(index).copied().unwrap_or(false) {
            changes.object(&format!("OPTION_DATA_{}", slot + 1)).script =
                Some((feng_hash("PURCHASED"), 0.0));
        }
    }
    for (bar, (current, preview)) in PART_BARS.iter().zip(bars) {
        stat_bar(&mut changes, package, bar, current, preview);
    }
    changes
        .by_hash
        .entry(parts_screen::TORQUE_FIGURE)
        .or_default()
        .text = Some(figures[0].to_string());
    changes
        .by_hash
        .entry(parts_screen::POWER_FIGURE)
        .or_default()
        .text = Some(figures[1].to_string());
    changes
}

/// One row of the brand screen: the part's name, the brand it shows with its
/// logo, and whether LEFT and RIGHT change it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BrandScreenRow {
    pub name: String,
    pub brand: String,
    /// The logo's texture hash (`DECAL_ICON_<NAME>`).
    pub icon: u32,
    pub arrows: bool,
}

/// The brand screen (`UI_PerformanceBrandSelect.fng`, `0x550330`, its rows
/// `0x521E30`).
pub mod brand_screen {
    /// Rows its box shows: `option_backing_1` to `_4`, and a package has at
    /// most four parts.
    pub const VISIBLE: usize = 4;
    /// "Change Brand" and its LEFT glyph, hidden on a row with one brand
    /// (`0x55C930`).
    pub const CHANGE_BRAND: u32 = 0xB34A_6C2B;
    /// "Change Selection" and its UP glyph, hidden with one row
    /// (`0x550330`).
    pub const CHANGE_SELECTION: u32 = 0x6D01_7BC5;
    /// The arrows either side of the logo, from its centre (ours, measured
    /// on the PC's screen: the row's placement `0x52DCC0` is not followed
    /// to the unit).
    pub const ARROW_SPREAD: f32 = 98.0;
    /// The brand's name under the logo, its top below the row's (ours, as
    /// [`ARROW_SPREAD`]).
    pub const BRAND_TEXT_DROP: f32 = 48.0;
}

/// What the brand screen shows: each row's part name at the title master's
/// left, its top half the logo's height down the row (`0x52DCC0`); the logo
/// in the data master's column at the row's top; the brand's name under the
/// logo; the arrows beside the logo on the focused row when it has a choice;
/// the backings where the package puts them.
pub fn brand_screen(
    package: &Package,
    fonts: &HashMap<u32, Font>,
    rows: &[BrandScreenRow],
    selected: usize,
    pulse_ms: f32,
) -> Changes {
    let list_rows = rows
        .iter()
        .map(|row| ListRow {
            name: row.name.clone(),
            value: row.brand.clone(),
            arrows: row.arrows,
            slider: None,
            ours: false,
            greyed: false,
            value_colour: None,
            skip: false,
        })
        .collect::<Vec<_>>();
    let first = selected.saturating_sub(brand_screen::VISIBLE - 1);
    let mut changes = options_list_showing(
        package,
        fonts,
        &list_rows,
        selected,
        first,
        brand_screen::VISIBLE,
        None,
        None,
        pulse_ms,
    );
    let ([tx, ty], [tw, th]) = master(package, "TITLE_MASTER", ([-152.0, -103.0], [240.0, 76.0]));
    let ([dx, _], _) = master(package, "DATA_MASTER", ([145.8, -130.0], [160.5, 24.0]));
    let (title_left, title_top) = (tx - tw * 0.5, ty - th * 0.5);
    for slot in 0..brand_screen::VISIBLE {
        let n = slot + 1;
        let image_name = format!("OPTION_IMAGE_{n}");
        let (_, [iw, ih]) = master(package, &image_name, ([0.0; 2], [89.6, 44.8]));
        let Some(row) = rows.get(first + slot) else {
            changes.object(&image_name).hidden = Some(true);
            continue;
        };
        let top = title_top + slot as f32 * th;
        let middle = top + ih * 0.5;
        changes.object(&format!("OPTION_NAME_{n}")).position =
            Some([title_left, middle - list::TEXT_RISE]);
        let image = changes.object(&image_name);
        image.hidden = Some(false);
        image.texture = Some(row.icon);
        image.position = Some([dx, middle]);
        image.size = Some([iw, ih]);
        changes.object(&format!("OPTION_DATA_{n}")).position =
            Some([dx, top + brand_screen::BRAND_TEXT_DROP - list::TEXT_RISE]);
        for (name, x) in [
            (format!("LEFT_ARROW_{n}"), dx - brand_screen::ARROW_SPREAD),
            (format!("RIGHT_ARROW_{n}"), dx + brand_screen::ARROW_SPREAD),
        ] {
            changes.object(&name).position = Some([x, middle + 12.0]);
        }
        // The backings stay where the package stands them, a row each.
        let backing_name = format!("OPTION_BACKING_{n}");
        let ([bx, by], _) = master(package, &backing_name, ([0.0; 2], [1.0; 2]));
        changes.object(&backing_name).position = Some([bx, by]);
    }
    changes
        .by_hash
        .entry(brand_screen::CHANGE_BRAND)
        .or_default()
        .hidden = Some(!rows.get(selected).is_some_and(|row| row.arrows));
    changes
        .by_hash
        .entry(brand_screen::CHANGE_SELECTION)
        .or_default()
        .hidden = Some(rows.len() <= 1);
    changes
}

/// The objects a scroller fills: every one named `name`, in package order,
/// as the shops' `CATEGORY_ICON` and `PARTS_ICON`; or `name1`, `name2` ...
/// where each slot has its own.
pub fn slot_objects(package: &Package, name: &str) -> Vec<usize> {
    let same = package.named(name);
    if !same.is_empty() {
        return same;
    }
    (1..)
        .map_while(|n| package.named(&format!("{name}{n}")).first().copied())
        .collect()
}

/// A row of icons along a shop's top panel, as the pause screens' (the same
/// `0x5435D0` family; `+0x60`, the spacing, is 40 on the parts browser's
/// category row as on the pause row): the template `master` hidden, its slots
/// filled from `rows`, slid to `selected`, the end arrows gone at the ends.
pub fn icon_row(
    changes: &mut Changes,
    package: &Package,
    master_name: &str,
    slots: &str,
    rows: &[IconRow],
    selected: usize,
    slide: f32,
) {
    let (position, size) = master(package, master_name, ([0.0, -150.0], [118.0, 59.0]));
    changes.object(master_name).hidden = Some(true);
    for (slot, &object) in slot_objects(package, slots).iter().enumerate() {
        let change = changes.by_index.entry(object).or_default();
        match rows
            .get(slot)
            .and_then(|row| Some((row, scroller::slot(slot, selected, slide, position, size)?)))
        {
            Some((row, placed)) => {
                change.hidden = Some(false);
                change.texture = Some(row.icon);
                change.position = Some(placed.centre);
                change.size = Some(placed.size);
                change.alpha = Some((placed.alpha * 255.0).round() as u8);
            }
            None => change.hidden = Some(true),
        }
    }
    changes.object("SCROLLBAR_ARROW_1").hidden = Some(selected == 0);
    changes.object("SCROLLBAR_ARROW_2").hidden = Some(selected + 1 >= rows.len());
}

/// A vertical column of mini icons (`0x5435D0`'s second scroller in the
/// parts browser, `MINI_MASTER` and its `PARTS_ICON` slots): slots `height +
/// 20` apart (`+0x60` = 20), the highlighted one at the template, where the
/// highlight frame stays; the rest slide past it.
pub mod column {
    /// Between two slots, `+0x60` (`0x55E820` sets 20).
    pub const SPACING: f32 = 20.0;
    /// A slot farther than this from the template is hidden and one near it
    /// fades (ours: the column's box holds about this much each side).
    pub const HALF_WINDOW: f32 = 100.0;

    /// Where the column rests with `selected` at the template.
    pub fn target(selected: usize, height: f32) -> f32 {
        -(selected as f32) * (height + SPACING)
    }
}

/// Fills a mini-icon column of `count` slots.
pub fn mini_column(
    changes: &mut Changes,
    package: &Package,
    count: usize,
    selected: usize,
    slide: f32,
) {
    let ([x, y], size) = master(package, "MINI_MASTER", ([-269.0, 48.0], [16.0, 16.0]));
    changes.object("MINI_MASTER").hidden = Some(true);
    let pitch = size[1] + column::SPACING;
    for (slot, &object) in slot_objects(package, "PARTS_ICON").iter().enumerate() {
        let change = changes.by_index.entry(object).or_default();
        let at = y + slide + slot as f32 * pitch;
        let off = (at - y).abs();
        if slot >= count || off > column::HALF_WINDOW {
            change.hidden = Some(true);
            continue;
        }
        change.hidden = Some(false);
        change.position = Some([x, at]);
        let fade = ((column::HALF_WINDOW - off) / pitch).clamp(0.0, 1.0);
        change.alpha = Some((fade * if slot == selected { 255.0 } else { 180.0 }).round() as u8);
    }
    // The side scrollbar's handle at the highlight's share of its backing
    // (ours: its placement is not traced).
    let (backing, backing_size) = master(
        package,
        "SideScrollBar_Backing",
        ([-290.0, 49.0], [8.0, 250.0]),
    );
    let share = if count > 1 {
        selected as f32 / (count - 1) as f32
    } else {
        0.0
    };
    changes.object("SideScrollBar_Handle").position = Some([
        backing[0],
        backing[1] - backing_size[1] * 0.5 + 8.0 + share * (backing_size[1] - 16.0),
    ]);
}

/// The parts, rims and spinner browsers' side column
/// (`UI_GenericParts_Browser`, `UI_Rims_Browser`, `UI_ChooseSpinner`):
/// the box `#4A1316E9` (its name unrecovered) holding the
/// part's name and price and the icons' highlight, its bar
/// `SideScrollBar_Backing` (`#884FBA76`), the bar's handle and arrows and
/// the icons' backing. `Init` chains each to `HIDE`, and the screen's first
/// tick hides them again (`0x567590..0x5675B3`, `+0x1D1` from the
/// constructor `0x55E820`), so a browser opens without it. Into a list the
/// Event Handler runs `ASSLESS` (`0x55EDD0`; the rims' and spinners' sizes,
/// `0x55FB00` and `0x5614B0`), which sends [`SideColumn::SHOW`], and each of
/// them runs its own `ASSLESS`, alpha 0 to its own over 100 ms (the
/// spinners' at once, their scripts 0 ms long); back out of the list its
/// `ASS` (`0x55EF80(1)`, `0x55FCE0(1)`) sends [`SideColumn::HIDE`], the
/// reverse. An install or a purchase that takes
/// the screen out of the list (`0x55EF80(0)`, `0x55FCE0(0)`) runs
/// `MENUFADE` instead, to which none of them answers: the column stays as
/// it stands.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SideColumn {
    /// The screen's package, by its name's hash (ours: a new screen starts
    /// from the rest, as the original builds one).
    pub screen: u32,
    /// The last of the two messages and the ms since it; `None` as the
    /// package rests.
    pub last: Option<(u32, f32)>,
    /// In a list (`+0x1D9`; the rims' and spinners' `+0x214`), as last
    /// stepped.
    pub in_list: bool,
    /// An install or a purchase is taking the screen out of its list.
    pub installed: bool,
}

impl SideColumn {
    /// `ASSLESS`'s message (the Event Handler's event at 0 ms).
    pub const SHOW: u32 = 0x9F21_82F0;
    /// `ASS`'s message.
    pub const HIDE: u32 = 0xA301_B4A2;

    /// A frame of `package`'s screen, `dt_ms` after the last, in a list or
    /// not: into one runs `ASSLESS`, out of one `ASS`, unless an install
    /// took it out. Another screen starts over from its rest; so does the
    /// caller (`SideColumn::default()`) when no browser was drawn.
    pub fn step(&mut self, package: &Package, in_list: bool, dt_ms: f32) {
        let screen = feng_hash(&package.name);
        if screen != self.screen {
            *self = SideColumn {
                screen,
                ..SideColumn::default()
            };
        }
        if let Some((_, since)) = self.last.as_mut() {
            *since += dt_ms;
        }
        if in_list && !self.in_list {
            self.last = Some((Self::SHOW, 0.0));
        } else if !in_list && self.in_list && !self.installed {
            self.last = Some((Self::HIDE, 0.0));
        }
        self.in_list = in_list;
        if !in_list {
            self.installed = false;
        }
    }

    /// An install or a purchase out of the list (`0x55EF80(0)`,
    /// `0x55FCE0(0)`): the step that leaves the list runs nothing.
    pub fn install(&mut self) {
        self.installed = true;
    }

    /// The column as the last message leaves it: each object it reaches
    /// running its script that far in (the package's rest before either).
    pub fn changes(&self, changes: &mut Changes, package: &Package) {
        if let Some((message, since)) = self.last {
            deliver_at(changes, package, message, since);
        }
    }
}

/// What the parts browser shows (`UI_GenericParts_Browser`, `0x55E820`):
/// the shop's categories along the top, and in a category its parts down
/// the left, the highlighted part's name and price under the car.
#[derive(Clone, Debug, Default)]
pub struct PartsBrowser {
    pub header: String,
    pub categories: Vec<IconRow>,
    pub category: usize,
    pub category_slide: f32,
    /// In a category: how many parts, the highlighted one, the column's slide.
    pub parts: Option<(usize, usize, f32)>,
    pub name: String,
    pub price: String,
    pub total: String,
    /// One icon on every row of the parts column: the vinyls' generic
    /// `GENERIC_ICON_PARTS` (`0x53A4B0`, no thumbnails); `None` keeps the
    /// template's.
    pub mini_icon: Option<u32>,
    /// The side column's show and hide.
    pub column: SideColumn,
}

/// The parts browser's objects the code fills: the category label, the part's
/// name and price and the total (hashes, their names unrecovered).
pub mod browser {
    pub const CATEGORY_LABEL: u32 = 0x6C9E_933E;
    pub const PART_NAME: u32 = 0xD28B_9316;
    pub const PART_PRICE: u32 = 0x0380_B632;
    pub const TOTAL: u32 = 0x2F5E_7DA3;
    /// The group of "Total Cost", its boxes and [`TOTAL`], the graphics
    /// screens' too: the cart's, shown in the career and on this screen only
    /// among the vinyls (`0x54FB07`, `0x5453B0` against `0x545460`).
    pub const TOTAL_GROUP: u32 = 0x9FF8_4A88;
}

pub fn parts_browser(package: &Package, view: &PartsBrowser, pulse_ms: f32) -> Changes {
    let mut changes = Changes::default();
    touch_layout::set(
        package,
        touch_layout::Rows::Browser {
            category: view.category,
            part: view.parts.map(|(_, selected, _)| selected),
        },
    );
    // First, so the scripts the rows run over it win (the highlight's
    // `ANIMATE`).
    view.column.changes(&mut changes, package);
    changes.object("HEADER_TEXT").text = Some(view.header.clone());
    icon_row(
        &mut changes,
        package,
        "CATEGORY_MASTER",
        "CATEGORY_ICON",
        &view.categories,
        view.category,
        view.category_slide,
    );
    changes.object("LOCK_MASTER").hidden = Some(true);
    if let Some(row) = view.categories.get(view.category) {
        changes
            .by_hash
            .entry(browser::CATEGORY_LABEL)
            .or_default()
            .text = Some(row.label.clone());
    }
    changes.object("U2_ICON_HIGHLIGHT").script =
        Some((feng_hash("ANIMATE"), pulse_ms.rem_euclid(1000.0)));
    // The icons' highlight is the box's child, which no code names (no
    // `#DA3C4771` in the executable): it pulses wherever the box stands.
    changes.object("U2_MINI_ICON_HIGHLIGHT").script =
        Some((feng_hash("ANIMATE"), pulse_ms.rem_euclid(1000.0)));
    // The row's own scrollbar tab (`ScrollBar_Handle`) along its backing.
    let (backing, backing_size) =
        master(package, "SCROLLBAR_BACKING", ([0.0, -188.0], [564.0, 8.0]));
    let share = if view.categories.len() > 1 {
        view.category as f32 / (view.categories.len() - 1) as f32
    } else {
        0.0
    };
    changes.object("ScrollBar_Handle").position = Some([
        backing[0] - backing_size[0] * 0.5 + 8.0 + share * (backing_size[0] - 16.0),
        backing[1],
    ]);
    match view.parts {
        Some((count, selected, slide)) => {
            mini_column(&mut changes, package, count, selected, slide);
            if let Some(icon) = view.mini_icon {
                for &object in &slot_objects(package, "PARTS_ICON") {
                    changes.by_index.entry(object).or_default().texture = Some(icon);
                }
            }
        }
        // The list's own icons go with it. The column's six objects, the box
        // with its highlight, the bar's backing, handle and arrows and the
        // icons' backing, are the column's alone: the first tick's `HIDE`
        // (`0x567590..0x56760A`), `ASSLESS` and `ASS` are the only code that
        // reaches them, so out of the list they fade with `ASS` or, after an
        // install (`MENUFADE`), stay as they stand.
        None => {
            changes.object("MINI_MASTER").hidden = Some(true);
            for &object in &slot_objects(package, "PARTS_ICON") {
                changes.by_index.entry(object).or_default().hidden = Some(true);
            }
        }
    }
    changes.by_hash.entry(browser::PART_NAME).or_default().text = Some(view.name.clone());
    changes.by_hash.entry(browser::PART_PRICE).or_default().text = Some(view.price.clone());
    changes.by_hash.entry(browser::TOTAL).or_default().text = Some(view.total.clone());
    changes
}

/// The free-roam HUD's gauges (`FENG.md` 4.2 to 4.4): the tachometer with
/// the speed and gear, the turbo gauge on a car with a turbo, and the
/// nitrous arc on a car with nitrous, out of `HUD_SingleRace`.
pub mod hud {
    use super::{feng_hash, Changes};

    /// The tachometer's group and the nitrous mask, the objects the free-roam
    /// HUD draws of the package (the minimap is the runtime's own).
    pub const TACH_GROUP: u32 = 0x5164_D4EA;
    /// The dial's sweep at its top, degrees (`0x798510`).
    pub const DIAL_DEGREES: f32 = 235.0;

    /// `0x60FE10`: the dial by the engine's limiter and redline, as its
    /// `fcomp`s read them (`limiter >= 9000 && redline >= 8500` first).
    pub fn dial_case(limiter: f32, redline: f32) -> usize {
        if limiter >= 9000.0 && redline >= 8500.0 {
            return if redline >= 9000.0 { 0 } else { 1 };
        }
        if limiter < 8000.0 || redline < 7500.0 {
            if limiter < 7000.0 || redline < 6500.0 {
                if redline < 6000.0 {
                    7
                } else {
                    6
                }
            } else if redline < 7000.0 {
                5
            } else {
                4
            }
        } else if redline < 8000.0 {
            3
        } else {
            2
        }
    }

    /// A case's dial top, rpm (`0x798514..0x798520`).
    pub fn dial_top(case: usize) -> f32 {
        [
            10_500.0, 10_500.0, 9_500.0, 9_500.0, 8_500.0, 8_500.0, 7_500.0, 7_500.0,
        ][case.min(7)]
    }

    /// A case's redline mark (`"3RDPERSON_" "REDLINE_%d"`).
    pub fn redline_texture(case: usize) -> String {
        let rpm = [9000, 8500, 8000, 7500, 7000, 6500, 6000, 5500][case.min(7)];
        format!("3RDPERSON_REDLINE_{rpm}")
    }

    /// The needle's turn, degrees clockwise from straight down (`0x4C68D0`):
    /// `rpm / dial top x 235`, stopping at the limiter.
    pub fn needle_degrees(rpm: f32, limiter: f32, dial_top: f32) -> f32 {
        let share = (rpm / limiter.max(1.0)).clamp(0.0, 1.0);
        share * limiter / dial_top.max(1.0) * DIAL_DEGREES
    }

    /// `0x4AA160`: a needle at `value` (-1 to 1, not held) from `start` to
    /// `end` degrees, `start + (end - start)(value + 1) / 2`; past 360 it
    /// comes one turn back, and below 0 the code takes `360 - angle`, not a
    /// turn on (`tools/research-races/RACES.md` R3, `r3_gauge_vectors.py`).
    pub fn sweep_degrees(value: f32, start: f32, end: f32) -> f32 {
        let mut angle = (value + 1.0) * 0.5 * (end - start) + start;
        if angle > 360.0 {
            angle -= 360.0;
        }
        if angle < 0.0 {
            angle = 360.0 - angle;
        }
        angle
    }

    /// The boost gauge's ends (`0x4C6B80`): 104 -/+ 118 on the free-roam
    /// and race HUDs, 127 +/- 31 on the drag's.
    pub const TURBO_SWEEP: (f32, f32) = (-14.0, 222.0);
    pub const DRAG_TURBO_SWEEP: (f32, f32) = (158.0, 96.0);

    /// The boost gauge's dial, degrees: 374 at full vacuum (-1, the code's
    /// `360 - angle`), 104 at none, 222 at full boost (+1).
    pub fn turbo_degrees(boost: f32) -> f32 {
        sweep_degrees(boost, TURBO_SWEEP.0, TURBO_SWEEP.1)
    }

    /// The gear's colour on the free-roam and race HUD (`0x4C6AA6..0x4C6AC1`):
    /// `0xFFFF8040` while `car+0x448` is 0, the clutch not in, and
    /// `0xFFC3C3C3` while it is. `car+0x448` is the gearbox's state 3,
    /// written each physics update (`0x5A5925..0x5A592B`: `T+0x44 == 3`).
    pub const GEAR_COLOURS: [[u8; 4]; 2] = [[255, 128, 64, 255], [195, 195, 195, 255]];

    /// The clock the HUD's looping scripts run on, ms: the run's own, held
    /// to the common length of every loop a gauge has (600, 800, 1200 and
    /// 1600). The original ticks every object from the HUD's load, shown or
    /// not (`0x54D190`; showing one, `0x50CA50`, starts nothing), so a
    /// loop's place owes nothing to when it shows.
    pub fn loop_clock(run: std::time::Duration) -> f32 {
        (run.as_millis() % 4800) as f32
    }

    /// The drag HUD's gear while the clutch is not in (`0x4C73A3`,
    /// `0xFFFF8000`); in, the colour the package gave it, as the
    /// element read it at its construction (`0x4F6973`, `+0x98`).
    pub const DRAG_GEAR_OPEN: [u8; 4] = [255, 128, 0, 255];

    /// The nitrous mask's turn, degrees (`0x4C7B20`): `-28 - (152 - 152 r)`
    /// for a fill `r` up to a full bottle, and the same of the excess past
    /// one, not held, on a bottle over full.
    pub fn nitrous_mask_degrees(fill: f32) -> f32 {
        let r = if fill > 1.0 { fill - 1.0 } else { fill };
        -28.0 - (152.0 - r * 152.0)
    }

    /// `0x7FBF60`: the shift light's window, rpm, by the car's class (0 the
    /// quickest, `0x5B4DC0`) and the gearbox's index (0 reverse, 1 neutral,
    /// 2 first). `0x594F00` scales it by the gearbox's `+0xE4`, which is 1
    /// outside a drag (`0x5AF9D0`), and the HUD is its only reader.
    pub const SHIFT_WINDOW: [[f32; 9]; 4] = [
        [0.0, 560.0, 360.0, 175.0, 160.0, 140.0, 140.0, 0.0, 0.0],
        [0.0, 600.0, 400.0, 230.0, 220.0, 160.0, 160.0, 0.0, 0.0],
        [0.0, 850.0, 550.0, 300.0, 250.0, 200.0, 180.0, 0.0, 0.0],
        [0.0, 1100.0, 750.0, 400.0, 325.0, 290.0, 230.0, 0.0, 0.0],
    ];

    /// `0x4C6AE8..0x4C6B45`: the shift light (`Shift_light`, the tach's
    /// `+0x78`) shows while the engine is past its gear's change-up point
    /// (`0x5ECD30`, the gearbox's `+0x84` table) less 0.95 (`0x7FBF5C`) of
    /// the gear's window.
    pub fn shift_light(rpm: f32, shift_rpm: f32, class: u8, gear_index: usize) -> bool {
        let window = SHIFT_WINDOW[usize::from(class.min(3))]
            .get(gear_index)
            .copied()
            .unwrap_or(0.0);
        rpm > shift_rpm - 0.949_999_99 * window
    }

    /// `0x7EACB0`: `0x43C570`'s arctangent in 32nds of its 16-bit circle by
    /// 256ths of the smaller component over the larger.
    pub const ATAN_TABLE: [u8; 256] = [
        0, 1, 3, 4, 5, 7, 8, 9, 10, 12, 13, 14, 15, 17, 18, 19, 20, 22, 23, 24, 26, 27, 28, 29, 31,
        32, 33, 34, 36, 37, 38, 39, 41, 42, 43, 44, 46, 47, 48, 49, 51, 52, 53, 54, 56, 57, 58, 59,
        61, 62, 63, 64, 65, 67, 68, 69, 70, 72, 73, 74, 75, 76, 78, 79, 80, 81, 82, 84, 85, 86, 87,
        88, 89, 91, 92, 93, 94, 95, 96, 98, 99, 100, 101, 102, 103, 105, 106, 107, 108, 109, 110,
        111, 113, 114, 115, 116, 117, 118, 119, 120, 121, 123, 124, 125, 126, 127, 128, 129, 130,
        131, 132, 133, 134, 136, 137, 138, 139, 140, 141, 142, 143, 144, 145, 146, 147, 148, 149,
        150, 151, 152, 153, 154, 155, 156, 157, 158, 159, 160, 161, 162, 163, 164, 165, 166, 167,
        168, 169, 170, 171, 172, 173, 174, 175, 176, 176, 177, 178, 179, 180, 181, 182, 183, 184,
        185, 186, 187, 187, 188, 189, 190, 191, 192, 193, 194, 195, 195, 196, 197, 198, 199, 200,
        201, 201, 202, 203, 204, 205, 206, 206, 207, 208, 209, 210, 210, 211, 212, 213, 214, 214,
        215, 216, 217, 218, 218, 219, 220, 221, 222, 222, 223, 224, 225, 225, 226, 227, 228, 228,
        229, 230, 231, 231, 232, 233, 233, 234, 235, 236, 236, 237, 238, 238, 239, 240, 241, 241,
        242, 243, 243, 244, 245, 245, 246, 247, 247, 248, 249, 249, 250, 251, 251, 252, 253, 253,
        254, 255, 255,
    ];

    /// `0x43C570`: the 16-bit heading of `(x, y)` from +x toward +y, by
    /// [`ATAN_TABLE`] on `trunc(256 small / large)`; equal components give
    /// 8192, none gives 0.
    pub fn heading_u16(x: f32, y: f32) -> u16 {
        let quadrant = u8::from(x < 0.0) ^ if y < 0.0 { 3 } else { 0 };
        let (x, y) = (x.abs(), y.abs());
        let angle: u16 = if x > y {
            u16::from(ATAN_TABLE[((y / x * -256.0) as i32).unsigned_abs().min(255) as usize]) << 5
        } else if y > x {
            0x4000
                - (u16::from(
                    ATAN_TABLE[((x / y * -256.0) as i32).unsigned_abs().min(255) as usize],
                ) << 5)
        } else if y == 0.0 {
            0
        } else {
            0x2000
        };
        match quadrant {
            0 => angle,
            3 => angle.wrapping_neg(),
            1 => 0x8000u16.wrapping_sub(angle),
            _ => angle.wrapping_add(0x8000),
        }
    }

    /// The drift HUD's angle, degrees 0 to 90 (`0x59FA10`, `0x4DA590`,
    /// `0x4AB390`): the car's heading less its travel's ([`heading_u16`] of
    /// the velocity), in the 16-bit circle's steps (`0x784240`) and folded
    /// to a half turn either way, at least 1 m/s; none in reverse (gear
    /// index 0) or backing up.
    pub fn drift_angle(heading: u16, velocity: [f32; 2], speed: f32, gear_index: usize) -> f32 {
        if speed < 1.0 || gear_index == 0 {
            return 0.0;
        }
        let turn = heading.wrapping_sub(heading_u16(velocity[0], velocity[1]));
        let mut radians = f32::from(turn) * 9.587_380_2e-5;
        if radians > std::f32::consts::PI {
            radians -= 2.0 * std::f32::consts::PI;
        }
        (radians * 57.295_776).abs().min(90.0)
    }

    /// `0x59FA10`: the drift's angle, radians, signed: the heading less the
    /// travel's in the 16-bit circle's steps, folded to a half turn either
    /// way, positive with the nose to the left of the travel; none under
    /// 1 m/s along the car (`+0x42C`), backing up included.
    pub fn drift_radians(heading: u16, velocity: [f32; 2], forward: f32) -> f32 {
        if forward < 1.0 {
            return 0.0;
        }
        let turn = heading.wrapping_sub(heading_u16(velocity[0], velocity[1]));
        let radians = f32::from(turn) * 9.587_380_2e-5;
        if radians > std::f32::consts::PI {
            radians - 2.0 * std::f32::consts::PI
        } else {
            radians
        }
    }

    /// The gear's character (`0x7F66A4`): R, N, 1 to 7 for the gearbox's
    /// index 0, 1, 2 to 8.
    pub fn gear_label(gear_index: usize) -> char {
        match gear_index {
            0 => 'R',
            1 => 'N',
            n => char::from_digit((n - 1).min(9) as u32, 10).unwrap_or('?'),
        }
    }

    /// What drives the gauges this frame.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Gauges {
        pub rpm: f32,
        pub limiter: f32,
        pub redline: f32,
        /// Metres a second.
        pub speed: f32,
        pub kmh: bool,
        /// The gearbox's index: 0 reverse, 1 neutral, 2 first.
        pub gear: usize,
        /// `car+0x448`: the gearbox in its state 3, the clutch in
        /// (`car_driveline::DriveTrain::clutch_in`); the gear is drawn grey
        /// while it is, orange while it is not ([`GEAR_COLOURS`]).
        pub clutch_in: bool,
        /// The boost, -1 to 1, on a car with a turbo.
        pub turbo: Option<f32>,
        /// The bottle's fill, on a car with nitrous.
        pub nitrous: Option<f32>,
        /// The Car Specialties shop's custom gauges, 0 stock (`HUDINDEX`).
        pub hud_index: u8,
        /// Its three colours (car slots `0xA4` to `0xA6`, FENG.md 4.6): the
        /// faces', the needles' and the numbers'; `None` leaves the art's own.
        pub tints: [Option<[u8; 3]>; 3],
        /// The gear's change-up point, rpm, and the car's class, for the
        /// shift light ([`shift_light`]); `None` leaves it off.
        pub shift: Option<(f32, u8)>,
        /// The drift angle shown, degrees 0 to 90, on the drift HUD
        /// ([`drift_angle`]); `None` elsewhere.
        pub drift_angle: Option<f32>,
        /// [`loop_clock`].
        pub clock: f32,
    }

    /// `PULSE`, the loop the shift light's and the drift's points' `Init`
    /// goes on to.
    const PULSE: u32 = 0x0382_6A28;

    /// The HUD's changes: the stock (or custom) faces, the dial and redline
    /// by the engine, the needles turned, the speed and gear written, the
    /// turbo gauge and nitrous arc shown only on a car with them.
    pub fn changes(g: &Gauges, strings: &crate::language::Strings) -> Changes {
        let mut changes = Changes::default();
        changes.only = Some([TACH_GROUP, feng_hash("NOS_MASK")].into_iter().collect());
        let n = g.hud_index;
        let custom = |name: &str| feng_hash(&format!("{name}_CUSTOM_{n:02}"));
        let case = dial_case(g.limiter, g.redline);
        let top = dial_top(case);
        changes.object("TACH_FILL").texture = Some(custom("TACH_FILL"));
        let needle = changes.object("3RDPERSONNEEDLE");
        needle.texture = Some(custom("3RDPERSON_RPMDIAL"));
        needle.rotation = Some(needle_degrees(g.rpm, g.limiter, top));
        changes.object("3RDPERSONTACHRPMNUMBERS").texture =
            Some(custom(&format!("3RDPERSON_{}LINES", top as u32)));
        changes.object("REDLINE").texture = Some(feng_hash(&redline_texture(case)));
        let speed = g.speed.abs() * if g.kmh { 3.6 } else { 2.237 };
        changes.object("3RDPERSONSPEED").text = Some(format!("{:>3}", speed as i32));
        changes.object("3RDPERSONSPEEDUNITS").text = strings
            .get(if g.kmh { 0x8569_A25F } else { 0x8569_AB44 })
            .map(str::to_string)
            .or_else(|| Some(if g.kmh { "KM/H" } else { "MPH" }.to_string()));
        let gear = changes.object("3RDPERSONGEAR");
        gear.text = Some(gear_label(g.gear).to_string());
        gear.colour = Some(GEAR_COLOURS[usize::from(g.clutch_in)]);
        let lit = g
            .shift
            .is_some_and(|(point, class)| shift_light(g.rpm, point, class, g.gear));
        let light = changes.object("SHIFT_LIGHT");
        light.hidden = Some(!lit);
        // Its `Init` goes on to `Pulse`: on and off in the race's package,
        // 1200 ms round, near steady in the drift's and Street X's (`tint`).
        light.script = lit.then_some((PULSE, g.clock));
        // The custom gauges' colours (`0x4F5100`, `0x5ED9B0`): the tach and
        // turbo faces, both needles, the rpm numbers and the turbo lines.
        for (tint, names) in g.tints.iter().zip([
            ["TACH_FILL", "3RDPERSON_TURBOFILL"],
            ["3RDPERSONNEEDLE", "3RDPERSON_TURBODIAL"],
            ["3RDPERSONTACHRPMNUMBERS", "3RDPERSON_TURBOLINES"],
        ]) {
            if let Some([r, gr, b]) = *tint {
                for name in names {
                    changes.object(name).colour = Some([r, gr, b, 255]);
                }
            }
        }
        // A texture no bundle holds, not drawn in the game.
        changes.object("3RDPERSON_TURBOLIGHT").hidden = Some(true);
        match g.turbo {
            Some(boost) => {
                changes.object("3RDPERSON_TURBOFILL").texture = Some(custom("3RDPERSON_TURBOFILL"));
                changes.object("3RDPERSON_TURBOLINES").texture =
                    Some(custom("3RDPERSON_TURBOLINES"));
                let dial = changes.object("3RDPERSON_TURBODIAL");
                dial.texture = Some(custom("3RDPERSON_TURBODIAL"));
                dial.rotation = Some(turbo_degrees(boost));
            }
            None => {
                for name in [
                    "3RDPERSON_TURBOFILL",
                    "3RDPERSON_TURBOLINES",
                    "3RDPERSON_TURBODIAL",
                    "3RDPERSON_TURBORED_1",
                    "3RDPERSON_TURBORED_2",
                    "DRIFT_ANGLE_BACKING2",
                ] {
                    changes.object(name).hidden = Some(true);
                }
            }
        }
        match g.nitrous {
            None => {
                for name in ["NOS_LINE", "NOS_GAMEBREAKER", "NOS_MASK", "NOS_FILL"] {
                    changes.object(name).hidden = Some(true);
                }
            }
            // `0x4C7B20`: at empty or below both go (`0x4C7B4E`: the fill
            // against 0.0, equal included); up to a full bottle the line is
            // hidden and the fill turns in `96005A7D`; past full the line
            // shows and the excess turns in `9600B4FA`. No script runs on
            // any of the four: nothing flashes at empty or full.
            Some(fill) if fill <= 0.0 => {
                changes.object("NOS_LINE").hidden = Some(true);
                changes.object("NOS_GAMEBREAKER").hidden = Some(true);
            }
            Some(fill) => {
                changes.object("NOS_LINE").hidden = Some(fill <= 1.0);
                changes.object("NOS_GAMEBREAKER").colour = Some(if fill <= 1.0 {
                    [0, 90, 125, 150]
                } else {
                    [0, 180, 250, 150]
                });
                changes.object("NOS_MASK").rotation = Some(nitrous_mask_degrees(fill));
            }
        }
        // The drift HUD's angle (`0x4DA590`, `0x4AB390`), placed as its
        // feature starts (`0x4F6C00`): on a car with a turbo (`0x457B00`)
        // `Turbo` moves the number and its degree sign left of the turbo's
        // dial, over `Drift_Angle_Backing1`; without one `NoTurbo` stands
        // them where the dial would be, over `Drift_Angle_Backing3`, and
        // the other backing is never shown.
        if let Some(degrees) = g.drift_angle {
            let turbo = g.turbo.is_some();
            let place = feng_hash(if turbo { "TURBO" } else { "NOTURBO" });
            let angle = changes.object("ANGLE_INDICATOR_DATA");
            angle.text = Some(format!("{}", degrees as i32));
            angle.script = Some((place, 0.0));
            changes.object("ANGLE_DEGREES").script = Some((place, 0.0));
            if turbo {
                changes.object("DRIFT_ANGLE_BACKING3").hidden = Some(true);
            } else {
                changes.object("DRIFT_ANGLE_BACKING1").hidden = Some(true);
                if let Some(only) = changes.only.as_mut() {
                    only.insert(feng_hash("DRIFT_ANGLE_BACKING3"));
                }
            }
        }
        changes
    }

    /// A drift's angle hidden while the mask lacks its feature
    /// (`hud_mask::DRIFT`, `0x4F6C00`; a race's countdown): the number, its
    /// degree sign and `Drift_Angle_Backing1`, which stand in the
    /// tachometer's group. `Drift_Angle_Backing2` is the gauges' (`0x4F5100`)
    /// and stays with a turbo; `Drift_Angle_Backing3` is drawn only with the
    /// angle, on a car without one.
    pub fn hide_drift_angle(changes: &mut Changes) {
        for name in [
            "ANGLE_INDICATOR_DATA",
            "ANGLE_DEGREES",
            "DRIFT_ANGLE_BACKING1",
        ] {
            changes.object(name).hidden = Some(true);
        }
    }

    /// `0x594F20` with its flag clear: how well a change up now would land,
    /// by the revs short of the change-up point against the gear's window
    /// (`0x594F00`): `1 - short / (0.95 w)` up to the point, held at 0
    /// below; past it 1 within `0.05 w`, then -1; 0 with no window.
    pub fn shift_quality(rpm: f32, shift_rpm: f32, window: f32) -> f32 {
        if window <= 0.0 {
            return 0.0;
        }
        let short = shift_rpm - rpm;
        if short >= 0.0 {
            (1.0 - short / (0.949_999_99 * window)).max(0.0)
        } else if -short < (1.0 - 0.949_999_99) * window {
            1.0
        } else {
            -1.0
        }
    }

    /// The drag HUD's shift light (`0x4C77BC..`): green past 0.5 of
    /// [`shift_quality`], red at -1, blue below with the needle warming.
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub enum Pulse {
        Green,
        Red,
        /// The share of half the window the revs are past its start.
        Blue(f32),
    }

    impl Pulse {
        /// The light's script.
        pub fn script(self) -> u32 {
            feng_hash(match self {
                Pulse::Green => "PULSEGREEN",
                Pulse::Red => "PULSERED",
                Pulse::Blue(_) => "PULSEBLUE",
            })
        }
    }

    /// Which pulse the drag's light runs, if any: out below the window
    /// (`max(window, 500)` short of the point) with no quality, and while a
    /// change runs; blue only in a forward gear.
    pub fn drag_pulse(
        rpm: f32,
        shift_rpm: f32,
        window: f32,
        shifting: bool,
        gear_index: usize,
    ) -> Option<Pulse> {
        let quality = shift_quality(rpm, shift_rpm, window);
        let wide = window.max(500.0);
        let start = shift_rpm - wide;
        if (quality == 0.0 && rpm < start) || shifting {
            None
        } else if quality == -1.0 {
            Some(Pulse::Red)
        } else if quality > 0.5 {
            Some(Pulse::Green)
        } else if gear_index != 0 {
            Some(Pulse::Blue((rpm - start) / (wide * 0.5)))
        } else {
            None
        }
    }

    /// `0x4AB0B0` and `0x4A9E30`: each of A, R, G, B taken `t` of the way
    /// from `from` to `to`, held to 0..255 and truncated.
    pub fn colour_toward(from: [u8; 4], to: [u8; 4], t: f32) -> [u8; 4] {
        std::array::from_fn(|k| {
            let (a, b) = (f32::from(from[k]), f32::from(to[k]));
            (a + (b - a) * t).clamp(0.0, 255.0) as u8
        })
    }

    /// `0x4AB210` on one screen: the drag needle from the car record's
    /// first end to its second (`CarTypeInfo + 0x7FC`, `+0x800`: -43 and
    /// 43 on every car) over the revs to the limiter; ends the wrong way
    /// round go the long way.
    pub fn drag_needle_degrees(rpm: f32, limiter: f32, ends: (f32, f32)) -> f32 {
        let share = (rpm / limiter.max(1.0)).clamp(0.0, 1.0);
        let (start, end) = ends;
        let span = if start < end {
            end - start
        } else {
            360.0 - start + end
        };
        let mut angle = start + share * span;
        if angle > 360.0 {
            angle -= 360.0;
        }
        if angle < -360.0 {
            angle += 360.0;
        }
        angle
    }

    /// `0x5ED9B0` with the drag flag: the drag dial's numbers and red lines
    /// by the case `0x60FE10` picks, `DRAG_RPM_<n>_LINES` and
    /// `DRAG_RPM_REDLINES_<rpm>`.
    pub fn drag_dial_textures(case: usize) -> (String, String) {
        let lines = [10000, 10000, 9000, 9000, 8000, 8000, 7000, 7000][case.min(7)];
        let red = [9000, 8500, 8000, 7500, 7000, 6500, 6000, 5500][case.min(7)];
        (
            format!("DRAG_RPM_{lines}_LINES"),
            format!("DRAG_RPM_REDLINES_{red}"),
        )
    }

    /// Every texture [`drag_dial_textures`] can name, all of them
    /// `InGameDrag.bun`'s; the package's own list names one of each.
    pub fn drag_textures() -> impl Iterator<Item = String> {
        (0..8).flat_map(|case| {
            let (lines, red) = drag_dial_textures(case);
            [lines, red]
        })
    }

    /// `0x4C66F0`: an image shown from the bottom of its texture, `height`
    /// pixels tall, `top` of it at none and all but `bottom` at full (`t`
    /// held to 0..1 by `0x4A9D60`): the texture's top coordinate and the
    /// height drawn.
    pub fn vertical_crop(t: f32, height: f32, top: f32, bottom: f32) -> (f32, f32) {
        let empty = (height - top) / height;
        let full = bottom / height;
        let v = empty + (full - empty) * t.clamp(0.0, 1.0);
        (v, (1.0 - v) * height)
    }

    /// The drag nitrous's crop on one screen (`0x4C7B20`): 45 pixels at
    /// none, nine past the texture's top at full.
    pub const DRAG_NITROUS_CROP: (f32, f32) = (45.0, -9.0);

    /// The heat bar's crop on one screen (`0x4C7AA0`): 105 pixels at none,
    /// all but 5 at full; 25 and 25 on a split screen.
    pub const DRAG_HEAT_CROP: (f32, f32) = (105.0, 5.0);

    /// What drives the drag HUD (`HUD_Drag`, `0x4C7090`).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct DragGauges {
        pub rpm: f32,
        pub limiter: f32,
        pub redline: f32,
        /// Metres a second along the car (`car + 0x430`).
        pub speed: f32,
        pub kmh: bool,
        pub gear: usize,
        /// `car+0x448`, the clutch in ([`Gauges::clutch_in`]).
        pub clutch_in: bool,
        /// The needle's ends ([`drag_needle_degrees`]).
        pub needle: (f32, f32),
        pub turbo: Option<f32>,
        pub nitrous: Option<f32>,
        /// The light ([`drag_pulse`]) and how long it has run, ms.
        pub pulse: Option<(Pulse, f32)>,
        /// The nitrous fill's texture height, pixels.
        pub nitrous_height: f32,
        /// The place and the racers, and the race's time: the place
        /// feature (`0x4F4AC0`, `0x200`), whose list holds
        /// `RacePositionNumber`, `RacePositionNth`, `NumberRacers`,
        /// `RaceTime`, `PositionBacking` and, in a drag,
        /// `Drag_Position_Backing_01` and `_02`. `None` when the mask lacks
        /// `0x200` (`0x5F33B0`: Options > Race Position off, or one racer
        /// in all, a test run's), which hides them all (`0x4C6690`) and
        /// stops their update (`0x4EBB10`); `Drag_Position_Backing_03` is
        /// the tachometer's (`0x4F6500`) and stays.
        pub position: Option<(u32, u32)>,
        pub race_time: Option<f32>,
        /// The heat bar's fill, 0 to 1 (`0x5ECCD0`), and `DRAG_HEAT_FILL`'s
        /// height, pixels.
        pub heat: f32,
        pub heat_height: f32,
        /// A shift message (`0x4C7090`): its text's key, a label
        /// (`0x50C900`, a file lacking it leaves the package's own), and
        /// ms into `ZoomIn`.
        pub message: Option<(u32, f32)>,
        /// The red line's `Blink`, ms since it began (`0x4C72E0`): the last
        /// change's quality under 0, no "OverRev" up and the revs past the
        /// red line; `None` leaves it still.
        pub redline_blink: Option<f32>,
        /// [`loop_clock`].
        pub clock: f32,
    }

    /// `HUD_Drag`'s turbo dial, its lines and its two red marks. Hidden in
    /// the package, as `RPM_Redline` is; the drag's HUD alone is built
    /// without the hiding of everything (`0x52CFC0`), and its features show
    /// their own objects (`0x4F6500`, `0x4F5A70`, by `0x4C6690`), these with
    /// a turbo (`0x4C6B80`).
    const DRAG_TURBO: [&str; 4] = [
        "3RDPERSON_TURBOLINES",
        "3RDPERSON_TURBORED_1",
        "3RDPERSON_TURBORED_2",
        "3RDPERSON_TURBODIAL",
    ];

    /// The drag HUD's objects by side: the tachometer to the screen's left,
    /// the speed, turbo, nitrous and place to its right, the light at the
    /// centre.
    pub fn drag_groups(g: &DragGauges) -> [(Vec<u32>, super::canvas::Anchor); 3] {
        let mut right = vec![0x7863_4AAE, feng_hash("DRAG_POSITION_BACKING_03")];
        right.extend(drag_place(g));
        if g.turbo.is_some() {
            right.push(0x84CC_A1C0);
        }
        if g.nitrous.is_some() {
            right.push(feng_hash("NOS"));
        }
        [
            (
                vec![TACH_GROUP, feng_hash("HEAT_BAR")],
                super::canvas::Anchor::Left,
            ),
            (right, super::canvas::Anchor::Right),
            (
                vec![feng_hash("SHIFT_LIGHT"), feng_hash("SHIFTMESSAGE")],
                super::canvas::Anchor::Centre,
            ),
        ]
    }

    /// The place and the race's time, which Options > Gauges leaves.
    pub fn drag_place(g: &DragGauges) -> Vec<u32> {
        match g.position {
            Some(_) => ["GROUP", "POSITIONBACKING", "RACETIME"]
                .map(feng_hash)
                .to_vec(),
            None => Vec::new(),
        }
    }

    /// The drag HUD's changes (`0x4C7090`, `0x4C6B80`, `0x4C7B20`,
    /// `0x4EBB10`): the needle on its ends and the dial and red lines by
    /// the engine, the speed and gear, the turbo needle on the drag's ends,
    /// the nitrous cropped, the light's pulse with the needle's colour, the
    /// place, the heat bar (`0x4C7AA0`) and the shift messages (`0x4C7090`,
    /// `drag_rules`). The stats box is not drawn.
    pub fn drag_changes(
        g: &DragGauges,
        package: &super::Package,
        strings: &crate::language::Strings,
    ) -> Changes {
        let mut changes = Changes::default();
        let init = |name: &str| {
            let hash = feng_hash(name);
            package
                .objects
                .iter()
                .find(|object| object.hash == hash)
                .map(|object| object.init_state())
        };
        let colour_of = |words: &[u32]| -> [u8; 4] {
            let c = |k: usize| words.get(k).copied().unwrap_or(255).min(255) as u8;
            [c(2), c(1), c(0), c(3)]
        };
        let float = |words: &[u32], k: usize| f32::from_bits(words.get(k).copied().unwrap_or(0));
        let case = dial_case(g.limiter, g.redline);
        let (lines, red) = drag_dial_textures(case);
        changes.object("3RDPERSONTACHRPMNUMBERS").texture = Some(feng_hash(&lines));
        let redline = changes.object("RPM_REDLINE");
        redline.texture = Some(feng_hash(&red));
        redline.hidden = Some(false);
        redline.script = g.redline_blink.map(|ms| (feng_hash("BLINK"), ms));
        let needle_colour = init("3RDPERSONNEEDLE").map_or([255; 4], |words| colour_of(&words));
        let needle = changes.object("3RDPERSONNEEDLE");
        needle.rotation = Some(drag_needle_degrees(g.rpm, g.limiter, g.needle));
        // The needle takes the light's colour on one screen.
        needle.colour = Some(match g.pulse {
            None => needle_colour,
            Some((Pulse::Red, _)) => [128, 0, 0, 255],
            Some((Pulse::Green, _)) => [0, 255, 0, 255],
            Some((Pulse::Blue(t), _)) => {
                let [r, gr, b, a] = needle_colour;
                let [na, nr, ng, nb] = colour_toward([a, r, gr, b], [255, 0, 128, 192], t);
                [nr, ng, nb, na]
            }
        });
        let light = changes.object("SHIFT_LIGHT");
        match g.pulse {
            Some((pulse, ms)) => light.script = Some((pulse.script(), ms)),
            None => light.hidden = Some(true),
        }
        let speed = (g.speed * if g.kmh { 3.6 } else { 2.237 }) as i32;
        changes.object("3RDPERSONSPEED").text = Some(format!("{speed:3}"));
        changes.object("3RDPERSONSPEEDUNITS").text = strings
            .get(if g.kmh { 0x8569_A25F } else { 0x8569_AB44 })
            .map(str::to_string)
            .or_else(|| Some(if g.kmh { "KM/H" } else { "MPH" }.to_string()));
        let gear = changes.object("3RDPERSONGEAR");
        gear.text = Some(gear_label(g.gear).to_string());
        if !g.clutch_in {
            gear.colour = Some(DRAG_GEAR_OPEN);
        }
        if let Some(boost) = g.turbo {
            for name in DRAG_TURBO {
                changes.object(name).hidden = Some(false);
            }
            changes.object("3RDPERSON_TURBODIAL").rotation =
                Some(sweep_degrees(boost, DRAG_TURBO_SWEEP.0, DRAG_TURBO_SWEEP.1));
        }
        // `0x4C66F0`: an image shown from its texture's bottom, its bottom
        // edge kept.
        let crop = |changes: &mut Changes,
                    name: &str,
                    t: f32,
                    texture_height: f32,
                    (top, bottom): (f32, f32)| {
            let Some(words) = init(name) else {
                return;
            };
            let (v, shown) = vertical_crop(t, texture_height.max(1.0), top, bottom);
            let (height, y) = (float(&words, 15), float(&words, 8));
            let image = changes.object(name);
            image.uv = Some([float(&words, 17), v, float(&words, 19), float(&words, 20)]);
            image.size = Some([float(&words, 14), shown]);
            image.position = Some([float(&words, 7), y + (height - shown) * 0.5]);
        };
        if let Some(fill) = g.nitrous {
            let height = g.nitrous_height;
            // At empty or below, both hidden (`0x4C7B4E`), as on the
            // free-roam HUD.
            if fill <= 0.0 {
                changes.object("NOS_LINE").hidden = Some(true);
                changes.object("NOS_GAMEBREAKER").hidden = Some(true);
            } else if fill <= 1.0 {
                crop(&mut changes, "NOS_LINE", fill, height, DRAG_NITROUS_CROP);
                changes.object("NOS_GAMEBREAKER").hidden = Some(true);
            } else {
                crop(&mut changes, "NOS_LINE", 1.0, height, DRAG_NITROUS_CROP);
                crop(
                    &mut changes,
                    "NOS_GAMEBREAKER",
                    fill - 1.0,
                    height,
                    DRAG_NITROUS_CROP,
                );
                // Its `Init` is a loop, pulsing past a full bottle.
                changes.object("NOS_GAMEBREAKER").script = Some((super::SCRIPT_INIT, g.clock));
            }
        }
        crop(
            &mut changes,
            "HEAT_BAR",
            g.heat,
            g.heat_height,
            DRAG_HEAT_CROP,
        );
        let message = changes.object("SHIFTMESSAGE");
        match g.message {
            Some((key, ms)) => {
                message.text = strings.get(key).map(str::to_string);
                message.script = Some((feng_hash("ZOOMIN"), ms));
            }
            None => message.hidden = Some(true),
        }
        if let Some((place, racers)) = g.position {
            changes.object("RACEPOSITIONNUMBER").text = Some(format!("{place}"));
            changes.object("RACEPOSITIONNTH").text = strings
                .get(crate::race_hud::ordinal_key(place))
                .map(str::to_string);
            changes.object("NUMBERRACERS").text = Some(format!("/{racers}"));
            changes.object("RACETIME").text = Some(crate::race_hud::time_text(
                crate::race_hud::ticks(g.race_time.unwrap_or(0.0)),
                0,
            ));
        }
        changes
    }

    /// What drives a drift test run's points (`0x4C85D0`, `0x4DA590`,
    /// `drift_score::Hud`): seconds for the scripts' clocks.
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct DriftScore {
        pub best: i32,
        pub total: i32,
        pub total_lit: Option<f32>,
        pub multiplier: i32,
        pub multiplier_lit: Option<f32>,
        /// `None` at the most multiplier.
        pub need: Option<i32>,
        pub need_colour: [u8; 4],
        /// `LosingMult` (true) or `TooSlowToGain`, and seconds since.
        pub warning: Option<(bool, f32)>,
        /// A grade's text and seconds since.
        pub comment: Option<(u32, f32)>,
        pub points: Option<i32>,
        /// The points' and title's colour when the code sets one: a drift
        /// lost to a hit, the style feature's `+0x68` (`drift_score::LOST`,
        /// `0x4AB780`).
        pub points_colour: Option<[u8; 4]>,
        /// [`loop_clock`].
        pub clock: f32,
    }

    /// `HUD_Drift`'s points by side: the multiplier, the total and the best
    /// to the left (`hud_mask::SCORES`, `0x4F7AD0`), the warning to the
    /// right, the comment and the running points at the centre
    /// (`hud_mask::DRIFT`, `0x4F6C00`). The black piece behind the top of
    /// the "Best:" box (`0xBF26517F`, no name in the executable) is in no
    /// feature's list, so the build's hiding (`0x52CFC0`) stands and it is
    /// never drawn.
    pub fn drift_score_groups() -> [(Vec<u32>, super::canvas::Anchor); 3] {
        [
            (
                vec![0x7BE4_4FAA, 0x1AC7_32CD, 0xF90B_0AC6],
                super::canvas::Anchor::Left,
            ),
            (vec![feng_hash("SLOWMESSAGE")], super::canvas::Anchor::Right),
            (
                vec![
                    feng_hash("COMMENT_DATA"),
                    feng_hash("SP_DRIFT_POINT"),
                    feng_hash("SP_DRIFT_TITLE"),
                ],
                super::canvas::Anchor::Centre,
            ),
        ]
    }

    /// "Gain %dX with:" and "MAX", the drift's next multiplier's line.
    pub const DRIFT_GAIN: u32 = 0xE03E_F7A4;
    pub const DRIFT_MAX: u32 = 0xCC62_C8BE;

    /// `0x4C85D0`'s and `0x4DA590`'s writes: `BestDrift` and the total `%$d`,
    /// the total's and the multiplier's `Highlight`, `X%$d`, the need or
    /// `----` with "Gain %dX with:" or MAX and its colour, `SlowMessage`'s
    /// script, a grade's comment, the running points.
    pub fn drift_score_changes(
        d: &DriftScore,
        package: &super::Package,
        strings: &crate::language::Strings,
    ) -> Changes {
        let mut changes = Changes::default();
        let looped = |name: &str, script: &str, seconds: f32| {
            let length = package
                .objects
                .iter()
                .find(|object| object.hash == feng_hash(name))
                .and_then(|object| object.script(feng_hash(script)))
                .map_or(0, |script| script.length);
            let ms = seconds * 1000.0;
            if length > 0 {
                ms % length as f32
            } else {
                ms
            }
        };
        let highlight = feng_hash("HIGHLIGHT");
        changes.object("BESTDRIFT").text = Some(super::money(d.best.max(0) as u32));
        changes.object("SP_DRIFT_TOTAL").text = Some(super::money(d.total.max(0) as u32));
        if let Some(seconds) = d.total_lit {
            for name in ["SP_DRIFT_TOTAL", "STYLE_TOTALDRIFT_TITLE"] {
                changes.object(name).script = Some((highlight, seconds * 1000.0));
            }
        }
        let m = d.multiplier.max(1);
        let multiplier = changes.object("DRIFT_MULTIPLIER_TEXT");
        multiplier.text = Some(format!("X{}", super::money(m as u32)));
        if let Some(seconds) = d.multiplier_lit {
            multiplier.script = Some((highlight, seconds * 1000.0));
        }
        // The next multiplier's line as `0x4FFA50` copies it (the default
        // string where a file lacks it), printed with the next (`0x4C8743`);
        // at the most, `MAX` as a label (`0x4C88B4`, `0x50C900`), the
        // package's own text where a file lacks it.
        let (need, next) = match d.need {
            Some(need) => (
                super::money(need.max(0) as u32),
                Some(
                    strings
                        .resolve(DRIFT_GAIN)
                        .replacen("%d", &(m + 1).to_string(), 1),
                ),
            ),
            None => (
                "----".to_string(),
                strings.get(DRIFT_MAX).map(str::to_string),
            ),
        };
        let data = changes.object("SPEEDTRAP_SPEED_DATA");
        data.text = Some(need);
        data.colour = Some(d.need_colour);
        if next.is_some() {
            changes.object("NEXTSPEEED_TRAP_INDICATOR").text = next;
        }
        let slow = changes.object("SLOWMESSAGE");
        match d.warning {
            Some((losing, seconds)) => {
                let script = if losing {
                    "LOSINGMULT"
                } else {
                    "TOOSLOWTOGAIN"
                };
                slow.script = Some((feng_hash(script), looped("SLOWMESSAGE", script, seconds)));
            }
            None => slow.hidden = Some(true),
        }
        let comment = changes.object("COMMENT_DATA");
        match d.comment.and_then(|(hash, _)| strings.get(hash)) {
            Some(text) => comment.text = Some(text.to_string()),
            None => comment.hidden = Some(true),
        }
        match d.points {
            Some(points) => {
                let number = changes.object("SP_DRIFT_POINT");
                number.text = Some(super::money(points.max(0) as u32));
                // Its `Init` goes on to `Pulse`, the number swelling.
                number.script = Some((PULSE, d.clock));
                if let Some(colour) = d.points_colour {
                    for name in ["SP_DRIFT_POINT", "SP_DRIFT_TITLE"] {
                        changes.object(name).colour = Some(colour);
                    }
                }
            }
            None => {
                changes.object("SP_DRIFT_POINT").hidden = Some(true);
                changes.object("SP_DRIFT_TITLE").hidden = Some(true);
            }
        }
        changes
    }

    /// Every texture the gauges can ask for with a custom set `n`.
    pub fn textures(n: u8) -> Vec<String> {
        let mut out = vec![
            format!("TACH_FILL_CUSTOM_{n:02}"),
            format!("3RDPERSON_RPMDIAL_CUSTOM_{n:02}"),
            format!("3RDPERSON_TURBOFILL_CUSTOM_{n:02}"),
            format!("3RDPERSON_TURBOLINES_CUSTOM_{n:02}"),
            format!("3RDPERSON_TURBODIAL_CUSTOM_{n:02}"),
        ];
        for top in [7500, 8500, 9500, 10500] {
            out.push(format!("3RDPERSON_{top}LINES_CUSTOM_{n:02}"));
        }
        for case in 0..8 {
            out.push(redline_texture(case));
        }
        out
    }
}

/// The rows the last row drawer laid out for its package
/// ([`icon_screen`], [`options_list`], the profile list), which
/// `fe_touch::capture` pairs with that package's quads once they are built:
/// a front touch's tap needs to know which slot holds which row (ours).
pub mod touch_layout {
    use std::cell::RefCell;

    #[derive(Clone, Debug, PartialEq)]
    pub enum Rows {
        /// Slot `option_n` holds row `n - 1`, across.
        Icons { selected: usize },
        /// `slots`, each `OPTION_NAME_n`'s `n` top to bottom, hold rows
        /// from `first`, down; `steps[row]` a row whose value steps by its
        /// arrows; `greyed[row]` one the cursor passes over (none past its
        /// end).
        List {
            slots: Vec<usize>,
            first: usize,
            selected: usize,
            steps: Vec<bool>,
            greyed: Vec<bool>,
        },
        /// The parts browser (`super::parts_browser`): its categories'
        /// `CATEGORY_ICON` slots across, or inside a category its parts'
        /// `PARTS_ICON` slots down, slot `k` row `k`.
        Browser {
            category: usize,
            part: Option<usize>,
        },
        /// The paint grid's `PAINT_SWATCH_n`, swatch `n - 1`, `columns` a
        /// row (`super::paint_screen`).
        Grid { selected: usize, columns: usize },
        /// A question's buttons, each by its objects' hashes, `focus` the
        /// current one, stepped across or down.
        Buttons {
            focus: usize,
            across: bool,
            buttons: Vec<Vec<u32>>,
        },
        /// A list of slots named `stems` with `n` after, top to bottom from
        /// row `first`, `count` rows, down; a slot a row where its first
        /// stem's object drew; `key` the menu bits a tap presses on the row
        /// it walks to.
        Slots {
            stems: Vec<String>,
            first: usize,
            count: usize,
            selected: usize,
            key: u32,
        },
        /// A row of slots named `stem` with `n` after, slot `n` row
        /// `n - 1`, across: a tap on the selected row presses it, on
        /// another walks to it; `arrows` the objects, by hash, that step it
        /// (`crate::custom_hud`'s colours).
        Strip {
            stem: &'static str,
            selected: usize,
            arrows: [u32; 2],
        },
        /// Text objects by GUID naming a key ("X GPS or Teleport"), each
        /// pressing it: `(guid, the menus' bits)`.
        Keys { keys: Vec<(u32, u32)> },
        /// Buttons each a few objects by package index with everything
        /// under them, `focus` the current one, stepped across or down:
        /// the camera screen's tabs, whose boxes' pieces share their
        /// names.
        Objects {
            focus: usize,
            across: bool,
            buttons: Vec<Vec<usize>>,
        },
        /// A column of slots all named `name`, slot `k` row `k`, down: a
        /// tap on the selected row presses it, on another walks to it
        /// (the crib's World Map, `crate::career_crib_map`); `steps` the
        /// objects, by hash, that step it up and down, `pages` those that
        /// step its pages left and right.
        Column {
            name: String,
            selected: usize,
            steps: [u32; 2],
            pages: [u32; 2],
        },
    }

    /// Layouts waiting for their package's quads: a screen drawn in layers
    /// lays out each before any is drawn (the SMS screen's), a few at most.
    const PENDING: usize = 8;

    thread_local! {
        static LAST: RefCell<Vec<(String, Rows)>> = const { RefCell::new(Vec::new()) };
    }

    /// `package`'s rows as just laid out, in place of any of the same kind
    /// laid out for it before.
    pub fn set(package: &super::Package, rows: Rows) {
        LAST.with(|last| {
            let mut last = last.borrow_mut();
            last.retain(|(name, each)| {
                *name != package.name
                    || std::mem::discriminant(each) != std::mem::discriminant(&rows)
            });
            if last.len() >= PENDING {
                last.remove(0);
            }
            last.push((package.name.clone(), rows));
        });
    }

    /// `package`'s rows under a list another screen draws over them: no tap
    /// is theirs. The list has the buttons, and a tap on an icon behind it
    /// walked nothing and accepted the list's own row.
    pub fn cover(package: &super::Package) {
        take(package);
    }

    /// The rows laid out for `package`, taken; none when nothing was laid
    /// out for it.
    pub fn take(package: &super::Package) -> Vec<Rows> {
        LAST.with(|last| {
            let mut last = last.borrow_mut();
            let mut taken = Vec::new();
            last.retain(|(name, rows)| {
                if *name == package.name {
                    taken.push(rows.clone());
                    false
                } else {
                    true
                }
            });
            taken
        })
    }
}

/// Where the 640 by 480 canvas lands on a wider screen. The original
/// stretches it to the whole back buffer (`0x5C5020`), which turns every dial
/// into an ellipse on a wide screen; the port's call (2026-09-27) is an even
/// scale, the height's, the canvas centred, and a group anchored to a side of
/// the screen (the HUD's tachometer) moved out to that edge (`FENG.md` 6.2
/// item 7).
pub mod canvas {
    /// Which edge a group keeps to.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    pub enum Anchor {
        Centre,
        Left,
        Right,
    }

    /// The canvas's scale on a screen: its height's.
    pub fn scale(screen: [f32; 2]) -> f32 {
        screen[1] / 480.0
    }

    /// The bar either side of the centred canvas.
    pub fn margin(screen: [f32; 2]) -> f32 {
        ((screen[0] - 640.0 * scale(screen)) * 0.5).max(0.0)
    }

    /// A canvas point (origin top left) on the screen.
    pub fn to_screen(point: [f32; 2], screen: [f32; 2], anchor: Anchor) -> [f32; 2] {
        let (s, m) = (scale(screen), margin(screen));
        let shift = match anchor {
            Anchor::Centre => m,
            Anchor::Left => 0.0,
            Anchor::Right => 2.0 * m,
        };
        [point[0] * s + shift, point[1] * s]
    }

    /// Whether a quad shows on the original's screen, which is the canvas,
    /// 640 by 480: one wholly outside it is never seen there, though the
    /// Vita's wider screen would show it in the bars either side.
    /// `UI_ReplayControl.fng`'s first object, a 6 by 16 piece of the
    /// panel's frame parked at x 333 of the centre, stood as a white mark
    /// at the replay's right edge (run 0278's screenshots).
    pub fn on_canvas(corners: &[[f32; 2]; 4]) -> bool {
        let (mut left, mut right) = (f32::INFINITY, f32::NEG_INFINITY);
        let (mut top, mut bottom) = (f32::INFINITY, f32::NEG_INFINITY);
        for &[x, y] in corners {
            left = left.min(x);
            right = right.max(x);
            top = top.min(y);
            bottom = bottom.max(y);
        }
        right > 0.0 && left < 640.0 && bottom > 0.0 && top < 480.0
    }

    /// The loading screen on the widescreen art (ours, 2026-10-03):
    /// the quad of `art`, `PC_LOAD`, which covers the canvas, stretched to
    /// the whole screen and drawn from all of `wide`. LOADING and its dots
    /// stand near the canvas's middle and stay on the centred canvas.
    pub fn widen_loading(quads: &mut [super::Quad], screen: [f32; 2], art: u32, wide: u32) {
        let margin = margin(screen) / scale(screen);
        for quad in quads.iter_mut().filter(|quad| quad.texture == Some(art)) {
            quad.texture = Some(wide);
            quad.uv = [0.0, 0.0, 1.0, 1.0];
            for corner in quad.corners.iter_mut() {
                corner[0] = if corner[0] <= 320.0 {
                    -margin
                } else {
                    640.0 + margin
                };
                corner[1] = if corner[1] <= 240.0 { 0.0 } else { 480.0 };
            }
        }
    }
}

/// The pause screens' icon row (`FENG.md` 3.1: `0x543C10`, `0x543A90`,
/// `0x52F8C0`, `0x50D9C0`, `0x50CB00`, `0x50D8D0`): slots `width + 40`
/// apart, the selected one at the template's place, the others at 0.8 of
/// its size; a slot outside 240 of the template's x is hidden and one near
/// that edge fades; the row slides to the selection over 0.3 s.
pub mod scroller {
    /// The spacing between slots, `+0x24`.
    pub const SPACING: f32 = 40.0;
    /// The window each side of the template's x (`0x43F00000` is 480).
    pub const HALF_WINDOW: f32 = 240.0;
    /// A slot not selected is drawn at this share of the size (`0x7850EC`).
    pub const SMALL: f32 = 0.8;
    /// The slide's time, `+0xB4`.
    pub const SLIDE_SECONDS: f32 = 0.3;

    /// One slot as drawn: its centre, size and alpha (0 to 1).
    #[derive(Clone, Copy, Debug, PartialEq)]
    pub struct Slot {
        pub centre: [f32; 2],
        pub size: [f32; 2],
        pub alpha: f32,
    }

    /// Slot `index` of a row slid by `offset`, with the template at
    /// `master` and `size`; `None` outside the window.
    pub fn slot(
        index: usize,
        selected: usize,
        offset: f32,
        master: [f32; 2],
        size: [f32; 2],
    ) -> Option<Slot> {
        slot_within(index, selected, offset, master, size, HALF_WINDOW)
    }

    /// [`slot`] in a window of `half_window` each side of the template's x
    /// (`+0xCC` halved, `0x50D9C0`, `0x50D8D0`): the sponsors' rows set
    /// theirs to 120 (`crate::sponsor_pages::LOGO_HALF_WINDOW`).
    pub fn slot_within(
        index: usize,
        selected: usize,
        offset: f32,
        master: [f32; 2],
        size: [f32; 2],
        half_window: f32,
    ) -> Option<Slot> {
        let x = offset + index as f32 * (size[0] + SPACING) + master[0];
        let (left, right) = (master[0] - half_window, master[0] + half_window);
        if x < left || x > right {
            return None;
        }
        let ramp = SMALL * size[0];
        let alpha = ((x - left) / ramp).min((right - x) / ramp).clamp(0.0, 1.0);
        let scale = if index == selected { 1.0 } else { SMALL };
        Some(Slot {
            centre: [x, master[1]],
            size: [size[0] * scale, size[1] * scale],
            alpha,
        })
    }

    /// Where the row rests with `selected` at the template: `-x(selected)`.
    pub fn target(selected: usize, size: [f32; 2]) -> f32 {
        -(selected as f32) * (size[0] + SPACING)
    }

    /// The row's slide: from where it was when the selection changed to the
    /// target, eased over [`SLIDE_SECONDS`] with no speed at either end (the
    /// original carries the speed it had into a new slide, `0x574E30`;
    /// starting each from rest is ours).
    #[derive(Clone, Copy, Debug, Default, PartialEq)]
    pub struct Slide {
        pub from: f32,
        pub to: f32,
        pub elapsed: f32,
    }

    impl Slide {
        /// The row put at `to` with no slide: a row built, or built again
        /// in place, with a slot selected (`0x538A30`: the target into the
        /// place, `+0x98` into `+0x90`, and the slide's flag 0).
        pub fn placed(to: f32) -> Slide {
            Slide {
                from: to,
                to,
                elapsed: SLIDE_SECONDS,
            }
        }

        pub fn at(&self) -> f32 {
            let u = (self.elapsed / SLIDE_SECONDS).clamp(0.0, 1.0);
            self.from + (self.to - self.from) * u * u * (3.0 - 2.0 * u)
        }

        /// A new target: the slide restarts from where the row is now.
        pub fn retarget(&mut self, to: f32) {
            if to != self.to {
                self.from = self.at();
                self.to = to;
                self.elapsed = 0.0;
            }
        }

        pub fn step(&mut self, seconds: f32) {
            self.elapsed += seconds.max(0.0);
        }
    }
}

#[cfg(test)]
mod tests {
    /// `GLOBAL/DYNTEX.BIN` holds the two gauge rings the HUDs ask for
    /// (N18, N34): `3RDPERSON_9500LINES` (`0x3897E447`, Region F's) and
    /// `3RDPERSON_10500LINES`, both 128 square.
    #[test]
    fn dyntex_holds_the_gauge_rings() {
        let Ok(bytes) = std::fs::read("../nfsu2/GLOBAL/DYNTEX.BIN") else {
            return;
        };
        let table = packed_textures(&bytes);
        for name in ["3RDPERSON_9500LINES", "3RDPERSON_10500LINES"] {
            let hash = feng_hash(name);
            let entry = table.iter().find(|e| e.hash == hash).expect(name);
            let texture = packed_texture(&bytes, entry).expect(name);
            assert_eq!((texture.width, texture.height), (128, 128), "{name}");
        }
        assert_eq!(feng_hash("3RDPERSON_9500LINES"), 0x3897_E447);
    }

    /// The loading screen on the widescreen art: `PC_Loading.fng`'s art
    /// quad covers the canvas and, widened, the whole 960 x 544 screen,
    /// drawn from all of the wide texture; the dots stay where they were.
    #[test]
    fn the_loading_screen_widens_to_the_screen() {
        let Ok(globalb) = std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN") else {
            return;
        };
        let Some(package) = packages(&globalb)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("PC_Loading.fng"))
            .map(|(_, body)| Package::parse(&body))
        else {
            return;
        };
        let art = feng_hash("PC_LOAD");
        let mut quads = quads(
            &package,
            &Changes::default(),
            &HashMap::new(),
            &crate::language::Strings::default(),
        );
        let dots = quads
            .iter()
            .filter(|quad| quad.texture != Some(art))
            .map(|quad| quad.corners)
            .collect::<Vec<_>>();
        let before = quads
            .iter()
            .find(|quad| quad.texture == Some(art))
            .expect("the art's quad")
            .corners;
        let xs = before.map(|corner| corner[0]);
        assert!(
            xs.iter().any(|x| *x <= 1.0) && xs.iter().any(|x| *x >= 639.0),
            "{before:?}"
        );
        let screen = [960.0, 544.0];
        let wide = feng_hash("PC_LOAD_WIDE");
        canvas::widen_loading(&mut quads, screen, art, wide);
        let quad = quads
            .iter()
            .find(|quad| quad.texture == Some(wide))
            .expect("the wide quad");
        for corner in quad.corners {
            let at = canvas::to_screen(corner, screen, canvas::Anchor::Centre);
            assert!(
                (at[0].abs() < 0.01 || (at[0] - 960.0).abs() < 0.01)
                    && (at[1].abs() < 0.01 || (at[1] - 544.0).abs() < 0.01),
                "{at:?}"
            );
        }
        let after = quads
            .iter()
            .filter(|quad| quad.texture != Some(wide))
            .map(|quad| quad.corners)
            .collect::<Vec<_>>();
        assert_eq!(dots, after);
    }

    use super::*;

    /// REPORT-cpu 2.5's caches change nothing drawn: every package of the
    /// front end and the in-game bundles, with no changes and with changes
    /// of every kind by hash and by index (scripts, positions, sizes,
    /// rotations, colours, alphas, UVs, textures, text that wraps, hidden
    /// and shown, an `only` set), gives `quads_reference`'s quads exactly,
    /// twice over so the second reads the kept layouts.
    #[test]
    fn the_cached_walk_draws_what_the_full_walk_drew() {
        let (Some(globala), Ok(english)) = (
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let fonts = fonts(&globala);
        let mut checked = (0usize, 0usize);
        let mut kept = QuadsCache::default();
        for name in [
            "FRONTEND/FrontB.lzc",
            "GLOBAL/InGameCommon.bun",
            "GLOBAL/InGameFreeRoam.bun",
            "GLOBAL/InGameRace.bun",
            "GLOBAL/InGameDrift.bun",
            "GLOBAL/InGameDrag.bun",
            "GLOBAL/GLOBALB.BUN",
        ] {
            let Some(bytes) = bundle(name) else {
                continue;
            };
            for (package_name, body) in packages(&bytes) {
                let package = Package::parse(&body);
                let mut changed = Changes::default();
                for (index, object) in package.objects.iter().enumerate() {
                    let k = index as u32;
                    let change = if index % 2 == 0 {
                        changed.by_hash.entry(object.hash).or_default()
                    } else {
                        changed.by_index.entry(index).or_default()
                    };
                    if let (0, Some(script)) = (index % 5, object.scripts.get(index % 3)) {
                        change.script = Some((script.id, 37.0 * (index % 7) as f32));
                    }
                    if index % 7 == 1 {
                        change.position = Some([k as f32 * 1.5 - 80.0, 12.25]);
                    }
                    if index % 23 == 6 {
                        change.size = Some([40.0, 18.5]);
                    }
                    if index % 19 == 5 {
                        change.rotation = Some(k as f32 * 7.0);
                    }
                    if index % 3 == 0 {
                        change.colour = Some([200, (k % 255) as u8, 30, 180]);
                    }
                    if index % 29 == 8 {
                        change.alpha = Some(77);
                    }
                    if index % 17 == 4 {
                        change.uv = Some([0.1, 0.2, 0.7, 0.9]);
                    }
                    if index % 31 == 9 {
                        change.texture = Some(0x1234_5678);
                    }
                    if index % 11 == 2 {
                        change.text = Some(format!(
                            "LAP {k} OF 3^$skip$ a line that wraps over its width {k}"
                        ));
                    }
                    if index % 13 == 3 {
                        change.hidden = Some(index % 2 == 0);
                    }
                }
                let mut only = changed.clone();
                only.only = Some(
                    package
                        .objects
                        .iter()
                        .step_by(9)
                        .map(|object| object.hash)
                        .collect(),
                );
                for changes in [&Changes::default(), &changed, &only] {
                    let reference = quads_reference(&package, changes, &fonts, &strings);
                    for _ in 0..2 {
                        assert!(
                            quads(&package, changes, &fonts, &strings) == reference,
                            "{name} {package_name}"
                        );
                        // Kept, and given back while every input is the same.
                        assert!(
                            *kept.quads_with(&package, changes, &fonts, &strings, false)
                                == reference,
                            "{name} {package_name} kept"
                        );
                    }
                    checked.1 += reference.len();
                }
                // A change the walk draws differently is not the kept screen.
                if let Some((&hash, _)) = changed.by_hash.iter().next() {
                    let mut moved = changed.clone();
                    moved.by_hash.get_mut(&hash).unwrap().position = Some([3.5, -7.25]);
                    assert!(
                        *kept.quads_with(&package, &moved, &fonts, &strings, false)
                            == quads_reference(&package, &moved, &fonts, &strings),
                        "{name} {package_name} moved"
                    );
                }
                // The same changes held in another order are the same.
                let mut reordered = Changes::default();
                let mut entries: Vec<_> = changed.by_hash.iter().collect();
                entries.reverse();
                for (&hash, change) in entries {
                    reordered.by_hash.insert(hash, change.clone());
                }
                reordered.by_index = changed.by_index.clone();
                let given = kept.given;
                kept.quads_with(&package, &reordered, &fonts, &strings, false);
                assert_eq!(kept.given, given + 1, "{name} {package_name} reordered");
                checked.0 += 1;
            }
        }
        assert!(checked.0 > 50, "{checked:?}");
    }

    /// A name's hash is the string hash of its capitals, whatever its case.
    #[test]
    fn a_name_hashes_as_its_capitals_do() {
        for name in ["", "3rdPersonSpeed", "HUD_SingleRace.fng", "Größe {}~", "A"] {
            let capitals = crate::car_materials::bstring_hash(&name.to_ascii_uppercase());
            assert_eq!(feng_hash(name), capitals, "{name}");
            assert_eq!(feng_hash(&name.to_ascii_lowercase()), capitals, "{name}");
        }
    }

    /// The kept screens walked again in part give what a full build gives,
    /// to the bit: every package of the bundles over forty frames, a few of
    /// its objects' changes moved in each (ours, item 62). The moves are
    /// the ones a screen makes and the ones that change what is drawn: a
    /// text longer and shorter, an object hidden and shown, alpha 0, a
    /// script's time, a level's depth, a texture.
    #[test]
    fn a_screen_walked_again_in_part_is_the_one_built_whole() {
        let (Some(globala), Ok(english)) = (
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let fonts = fonts(&globala);
        // A plain generator, the same on every run.
        let mut state = 0x2545_F491u32;
        let mut roll = move |below: usize| {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            state as usize % below.max(1)
        };
        let bits = |quads: &[Quad]| -> Vec<u32> {
            quads
                .iter()
                .flat_map(|quad| {
                    quad.corners
                        .iter()
                        .flatten()
                        .chain(&quad.uv)
                        .map(|v| v.to_bits())
                        .collect::<Vec<_>>()
                })
                .collect()
        };
        let mut kept = QuadsCache::default();
        let (mut parts, mut frames, mut wholes) = (0, 0, 0);
        for name in [
            "FRONTEND/FrontB.lzc",
            "GLOBAL/InGameCommon.bun",
            "GLOBAL/InGameFreeRoam.bun",
            "GLOBAL/InGameRace.bun",
            "GLOBAL/InGameDrift.bun",
            "GLOBAL/InGameDrag.bun",
            "GLOBAL/GLOBALB.BUN",
        ] {
            let Some(bytes) = bundle(name) else {
                continue;
            };
            for (package_name, body) in packages(&bytes) {
                let package = Package::parse(&body);
                let count = package.objects.len();
                if count == 0 {
                    continue;
                }
                let mut changes = Changes::default();
                for index in 0..count {
                    match index % 3 {
                        0 => {
                            let hash = package.objects[index].hash;
                            changes.by_hash.entry(hash).or_default();
                        }
                        1 => {
                            changes.by_index.entry(index).or_default().hidden = Some(roll(4) == 0);
                        }
                        _ => {}
                    }
                }
                if roll(2) == 0 {
                    changes.only = Some(
                        (0..1 + count / 6)
                            .map(|_| package.objects[roll(count)].hash)
                            .collect(),
                    );
                }
                for frame in 0..40 {
                    // Now and then more than is walked in part.
                    let moves = if frame % 8 == 7 { count * 4 } else { roll(4) };
                    for _ in 0..moves {
                        let index = roll(count);
                        let object = &package.objects[index];
                        let change = match index % 3 {
                            0 => changes.by_hash.get_mut(&object.hash),
                            _ => changes.by_index.get_mut(&index),
                        };
                        let Some(change) = change else {
                            continue;
                        };
                        let value = roll(1000) as f32 * 0.37 - 150.0;
                        match roll(12) {
                            0..=2 => change.text = Some(format!("{}", roll(2000))),
                            3 => change.rotation = Some(value),
                            4 => change.position = Some([value, -value * 0.5]),
                            5 => change.size = Some([value, 21.5]),
                            6 => change.colour = Some([9, roll(256) as u8, 77, 140]),
                            7 => change.alpha = Some([0, 60, 255][roll(3)]),
                            8 => change.hidden = Some(roll(3) == 0),
                            9 => change.uv = Some([0.0, 0.25, value, 1.0]),
                            10 => change.texture = Some(roll(9) as u32),
                            _ => {
                                change.script = object
                                    .scripts
                                    .get(roll(object.scripts.len()))
                                    .map(|script| (script.id, roll(1500) as f32))
                            }
                        }
                    }
                    kept.next_frame();
                    let hide_prompts = package_name.len() % 2 == 0;
                    let given = kept.quads_with(&package, &changes, &fonts, &strings, hide_prompts);
                    let whole = quads_with(&package, &changes, &fonts, &strings, hide_prompts);
                    assert!(*given == whole, "{name} {package_name} frame {frame}");
                    assert_eq!(bits(&given), bits(&whole), "{name} {package_name}");
                    if !hide_prompts {
                        assert!(
                            whole == quads_reference(&package, &changes, &fonts, &strings),
                            "{name} {package_name} frame {frame} whole"
                        );
                    }
                    frames += 1;
                }
                let (given, again) = kept.take_kept();
                parts += again;
                // Built whole again, the first aside.
                wholes += 40 - 1 - given - again;
            }
        }
        // Most frames were neither given back nor built whole.
        assert!(frames > 2000 && parts * 3 > frames, "{parts} of {frames}");
        assert!(wholes > 0);
    }

    /// Two screens of one package in a frame are both kept, whichever of
    /// their changes move: neither is walked over the other.
    #[test]
    fn two_screens_of_a_package_in_a_frame_are_both_kept() {
        let (Some(globala), Some(bytes)) = (
            bundle("GLOBAL/GLOBALA.BUN"),
            bundle("GLOBAL/InGameFreeRoam.bun"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::default();
        let fonts = fonts(&globala);
        let (_, body) = packages(&bytes)
            .into_iter()
            .find(|(name, _)| name.eq_ignore_ascii_case("HUD_SingleRace.fng"))
            .unwrap();
        let package = Package::parse(&body);
        let screen = |speed: &str| {
            let mut changes = Changes::default();
            changes.only = Some([hud::TACH_GROUP].into());
            changes.object("3RDPERSONSPEED").text = Some(speed.to_string());
            changes
        };
        let mut kept = QuadsCache::default();
        let mut ask = |kept: &mut QuadsCache, speed: &str| {
            let changes = screen(speed);
            let given = kept.quads_with(&package, &changes, &fonts, &strings, false);
            assert!(
                *given == quads(&package, &changes, &fonts, &strings),
                "{speed}"
            );
        };
        for frame in 0..5 {
            kept.next_frame();
            ask(&mut kept, "100");
            ask(&mut kept, &format!("{}", 7 + frame));
            ask(&mut kept, "  3");
            let expected = if frame == 0 { (0, 0) } else { (2, 1) };
            assert_eq!(kept.take_kept(), expected, "frame {frame}");
        }
        // The same package read again where it stood is another one.
        let again = Package::parse(&body);
        assert!(again == package);
        let changes = screen("100");
        kept.next_frame();
        kept.quads_with(&again, &changes, &fonts, &strings, false);
        assert_eq!(kept.take_kept(), (0, 0));
    }

    /// As many screens a frame as are kept all come back kept.
    #[test]
    fn a_frame_s_screens_are_all_kept() {
        let Some(bytes) = bundle("GLOBAL/InGameFreeRoam.bun") else {
            return;
        };
        let (fonts, strings) = (HashMap::new(), crate::language::Strings::default());
        let (_, body) = &packages(&bytes)[0];
        let package = Package::parse(body);
        let mut kept = QuadsCache::default();
        for frame in 0..4 {
            kept.next_frame();
            for screen in 0..QuadsCache::MOST {
                let mut changes = Changes::default();
                changes.by_index.entry(screen).or_default();
                kept.quads_with(&package, &changes, &fonts, &strings, false);
            }
            let expected = if frame == 0 {
                0
            } else {
                QuadsCache::MOST as u64
            };
            assert_eq!(kept.take_kept(), (expected, 0));
            assert_eq!(kept.kept.len(), QuadsCache::MOST);
        }
    }

    /// A screen kept in one language is not given back in another: the
    /// 38-point strings are drawn larger in Korean ([`string_scale`]).
    #[test]
    fn a_kept_screen_is_its_language_s() {
        use crate::language::Language;
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let Some(bytes) = bundle("GLOBAL/InGameRace.bun") else {
            return;
        };
        let changes = Changes::default();
        let mut kept = QuadsCache::default();
        let mut differ = 0;
        for (name, body) in packages(&bytes) {
            let package = Package::parse(&body);
            let asked = |language| Asked {
                package: &package,
                changes: &changes,
                fonts: &fonts,
                strings: &strings,
                hide_prompts: false,
                language,
            };
            let english = kept.asked(&asked(Language::English));
            let korean = kept.asked(&asked(Language::Korean));
            let mut whole = Vec::new();
            Walked::default().build(&asked(Language::Korean), &mut Vec::new(), &mut whole);
            assert!(*korean == whole, "{name}");
            differ += usize::from(*english != whole);
        }
        assert!(differ > 0);
    }

    /// Every package of the in-game bundles and the front end built, then
    /// given back kept, timed (ours): `cargo +nightly test --release --bin
    /// pcdrive screens_kept_timed -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn screens_kept_timed() {
        let (Some(globala), Ok(english)) = (
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let fonts = fonts(&globala);
        let mut all = Vec::new();
        for name in [
            "FRONTEND/FrontB.lzc",
            "GLOBAL/InGameCommon.bun",
            "GLOBAL/InGameFreeRoam.bun",
            "GLOBAL/InGameRace.bun",
            "GLOBAL/GLOBALB.BUN",
        ] {
            if let Some(bytes) = bundle(name) {
                all.extend(
                    packages(&bytes)
                        .into_iter()
                        .map(|(_, body)| Package::parse(&body)),
                );
            }
        }
        let changes = Changes::default();
        let mut kept = QuadsCache::default();
        let (mut built, mut given) = (std::time::Duration::ZERO, std::time::Duration::ZERO);
        let rounds = 20;
        for _ in 0..rounds {
            for package in &all {
                let started = std::time::Instant::now();
                let fresh = quads(package, &changes, &fonts, &strings);
                built += started.elapsed();
                // One kept screen a package: the cache holds twelve, so
                // each is built once and then given back.
                let mut one = QuadsCache::default();
                one.quads_with(package, &changes, &fonts, &strings, false);
                let started = std::time::Instant::now();
                let back = one.quads_with(package, &changes, &fonts, &strings, false);
                given += started.elapsed();
                assert!(*back == fresh);
                kept.quads_with(package, &changes, &fonts, &strings, false);
            }
        }
        let count = (all.len() * rounds) as f64;
        println!(
            "{} packages: built {:.1} us, given back kept {:.1} us a screen",
            all.len(),
            built.as_secs_f64() * 1e6 / count,
            given.as_secs_f64() * 1e6 / count
        );
    }

    /// The package list's bought part, `PURCHASED`'s (100, 0, 0), reads as
    /// a red; the prices' orange and white stay as they are.
    #[test]
    fn dark_red_text_is_lifted_and_nothing_else() {
        assert_eq!(legible_text([100, 0, 0, 255]), [230, 60, 55, 255]);
        assert_eq!(legible_text([114, 16, 29, 200]), [230, 60, 55, 200]);
        assert_eq!(legible_text([207, 128, 48, 255]), [207, 128, 48, 255]);
        assert_eq!(legible_text([255, 255, 255, 255]), [255, 255, 255, 255]);
        assert_eq!(legible_text([30, 0, 0, 255]), [30, 0, 0, 255]);
        assert_eq!(legible_text([255, 0, 0, 255]), [255, 0, 0, 255]);
    }

    /// The research's filled pause screen: Explore selected at (0.4, -14.3)
    /// full size, Options beside it at 158.4, 94.4 by 47.2 at 0.87 alpha,
    /// Replay at 316.4 outside the window.
    #[test]
    fn the_icon_row_lays_out_as_the_originals() {
        let (master, size) = ([0.4, -14.3], [118.0, 59.0]);
        let first = scroller::slot(0, 0, 0.0, master, size).expect("the selected");
        assert_eq!(first.size, [118.0, 59.0]);
        assert!((first.alpha - 1.0).abs() < 1e-6);
        let second = scroller::slot(1, 0, 0.0, master, size).expect("the next");
        assert!((second.centre[0] - 158.4).abs() < 1e-3);
        assert!((second.size[0] - 94.4).abs() < 1e-3 && (second.size[1] - 47.2).abs() < 1e-3);
        assert!((second.alpha - 0.868).abs() < 0.002, "{}", second.alpha);
        assert!(scroller::slot(2, 0, 0.0, master, size).is_none());
        // Slid to the second: it sits at the template.
        let offset = scroller::target(1, size);
        let now = scroller::slot(1, 1, offset, master, size).unwrap();
        assert!((now.centre[0] - master[0]).abs() < 1e-4);
        let mut slide = scroller::Slide::default();
        slide.retarget(offset);
        slide.step(0.15);
        assert!(
            (slide.at() - offset * 0.5).abs() < 1e-3,
            "half way at half time"
        );
        slide.step(1.0);
        assert!((slide.at() - offset).abs() < 1e-6);
        // A row built in place stands there at once, and slides on from it.
        let mut placed = scroller::Slide::placed(offset);
        assert_eq!(placed.at(), offset);
        placed.retarget(0.0);
        assert_eq!(placed.at(), offset);
        placed.step(1.0);
        assert_eq!(placed.at(), 0.0);
    }

    /// The gauges as `0x60FE10` and `0x4C68D0` read them: the stock 240SX
    /// (7,000 / 6,500) takes case 5, the 8500 dial and `REDLINE_6500`
    /// (FENG.md 4.2 says the 7500 dial; the `fcomp`s say otherwise); a
    /// needle at 4,000 rpm on it turns 110.6 degrees; a turbo at no boost
    /// sits at 104; a half bottle turns the mask to -104.
    #[test]
    fn the_gauges_read_as_the_code() {
        assert_eq!(hud::dial_case(7000.0, 6500.0), 5);
        assert_eq!(hud::dial_top(5), 8500.0);
        assert_eq!(hud::redline_texture(5), "3RDPERSON_REDLINE_6500");
        assert_eq!(hud::dial_case(9000.0, 8500.0), 1);
        assert_eq!(hud::dial_case(9000.0, 9000.0), 0);
        assert_eq!(hud::dial_case(6000.0, 5500.0), 7);
        assert_eq!(hud::dial_case(8500.0, 8000.0), 2);
        assert!((hud::needle_degrees(4000.0, 7000.0, 8500.0) - 110.588).abs() < 0.01);
        assert!(
            (hud::needle_degrees(9000.0, 7000.0, 8500.0) - 7000.0 / 8500.0 * 235.0).abs() < 1e-3
        );
        assert!((hud::turbo_degrees(0.0) - 104.0).abs() < 1e-4);
        assert!((hud::nitrous_mask_degrees(0.5) + 104.0).abs() < 1e-4);
        assert_eq!(hud::gear_label(0), 'R');
        assert_eq!(hud::gear_label(1), 'N');
        assert_eq!(hud::gear_label(4), '3');
        // The shift light: a quickest car's first gear lights 342 rpm short
        // of its change-up point, the slowest's 712.5; nothing in top.
        assert!(hud::shift_light(6_300.0, 6_600.0, 0, 2));
        assert!(!hud::shift_light(6_250.0, 6_600.0, 0, 2));
        assert!(hud::shift_light(5_900.0, 6_600.0, 3, 2));
        assert!(!hud::shift_light(5_880.0, 6_600.0, 3, 2));
        assert!(!hud::shift_light(7_000.0, 7_000.0, 3, 7));
    }

    /// `r3_gauge_vectors.py`: the boost needle's ends and its turn past
    /// them (`0x4AA160`), the nitrous arc full at a full bottle and the
    /// excess past it (`0x4C7B20`).
    #[test]
    fn the_needles_and_arc_follow_the_codes_vectors() {
        for (value, ordinary, drag) in [
            (-2.0, 492.0, 189.0),
            (-1.0, 374.0, 158.0),
            (0.0, 104.0, 127.0),
            (1.0, 222.0, 96.0),
            (2.0, 340.0, 65.0),
        ] {
            assert_eq!(hud::turbo_degrees(value), ordinary, "{value}");
            let (start, end) = hud::DRAG_TURBO_SWEEP;
            assert_eq!(hud::sweep_degrees(value, start, end), drag, "{value}");
        }
        assert!((hud::nitrous_mask_degrees(1.0) + 28.0).abs() < 1e-4, "full");
        assert!(
            (hud::nitrous_mask_degrees(0.0) + 180.0).abs() < 1e-4,
            "empty"
        );
        assert!(
            (hud::nitrous_mask_degrees(1.5) + 104.0).abs() < 1e-4,
            "half over"
        );
        let strings = crate::language::Strings::default();
        let gauges = |fill| hud::Gauges {
            rpm: 3000.0,
            limiter: 7000.0,
            redline: 6500.0,
            speed: 10.0,
            kmh: true,
            gear: 2,
            clutch_in: true,
            turbo: None,
            nitrous: Some(fill),
            hud_index: 0,
            tints: [None; 3],
            shift: None,
            drift_angle: None,
            clock: 0.0,
        };
        let full = hud::changes(&gauges(1.0), &strings);
        assert_eq!(full.by_hash[&feng_hash("NOS_LINE")].hidden, Some(true));
        assert_eq!(
            full.by_hash[&feng_hash("NOS_GAMEBREAKER")].colour,
            Some([0, 90, 125, 150])
        );
        let over = hud::changes(&gauges(1.5), &strings);
        assert_eq!(over.by_hash[&feng_hash("NOS_LINE")].hidden, Some(false));
        // An empty bottle hides the arc and the line (`0x4C7B4E`).
        let empty = hud::changes(&gauges(0.0), &strings);
        for name in ["NOS_LINE", "NOS_GAMEBREAKER"] {
            assert_eq!(empty.by_hash[&feng_hash(name)].hidden, Some(true), "{name}");
        }
        // The gear (`0x4C6AA6`): grey with the clutch in, orange out.
        assert_eq!(
            full.by_hash[&feng_hash("3RDPERSONGEAR")].colour,
            Some([195, 195, 195, 255])
        );
        let open = hud::changes(
            &hud::Gauges {
                clutch_in: false,
                ..gauges(1.0)
            },
            &strings,
        );
        assert_eq!(
            open.by_hash[&feng_hash("3RDPERSONGEAR")].colour,
            Some([255, 128, 64, 255])
        );
    }

    /// `r3_hud_formulas.py`'s drag tach (`0x4AB210`), shift quality and
    /// colour (`0x594F20`, `0x4AB0B0`) and crop (`0x4C66F0`) vectors.
    #[test]
    fn the_drag_gauges_follow_the_codes_vectors() {
        for (rpm, ends, angle) in [
            (0.0, (210.0, 150.0), 210.0),
            (4000.0, (210.0, 150.0), 360.0),
            (8000.0, (210.0, 150.0), 150.0),
            (10000.0, (210.0, 150.0), 150.0),
            (4000.0, (0.0, 0.0), 180.0),
            (-100.0, (0.0, 180.0), 0.0),
            (0.0, (-43.0, 43.0), -43.0),
            (4000.0, (-43.0, 43.0), 0.0),
        ] {
            assert_eq!(
                hud::drag_needle_degrees(rpm, 8000.0, ends),
                angle,
                "{rpm} {ends:?}"
            );
        }
        assert_eq!(
            hud::drag_dial_textures(5),
            (
                "DRAG_RPM_8000_LINES".to_string(),
                "DRAG_RPM_REDLINES_6500".to_string()
            )
        );
        assert_eq!(hud::drag_dial_textures(0).0, "DRAG_RPM_10000_LINES");
        // A 400 rpm window under a 6,400 change: none at its start, half at
        // its middle, full at the point and 20 over, an over-rev past that.
        assert_eq!(hud::shift_quality(6020.0, 6400.0, 400.0), 0.0);
        assert!((hud::shift_quality(6210.0, 6400.0, 400.0) - 0.5).abs() < 1e-4);
        assert_eq!(hud::shift_quality(6400.0, 6400.0, 400.0), 1.0);
        assert_eq!(hud::shift_quality(6419.0, 6400.0, 400.0), 1.0);
        assert_eq!(hud::shift_quality(6421.0, 6400.0, 400.0), -1.0);
        assert_eq!(hud::shift_quality(6400.0, 6400.0, 0.0), 0.0);
        assert_eq!(hud::drag_pulse(5000.0, 6400.0, 400.0, false, 2), None);
        assert!(matches!(
            hud::drag_pulse(6100.0, 6400.0, 400.0, false, 2),
            Some(hud::Pulse::Blue(_))
        ));
        assert_eq!(
            hud::drag_pulse(6300.0, 6400.0, 400.0, false, 2),
            Some(hud::Pulse::Green)
        );
        assert_eq!(
            hud::drag_pulse(6500.0, 6400.0, 400.0, false, 2),
            Some(hud::Pulse::Red)
        );
        assert_eq!(hud::drag_pulse(6300.0, 6400.0, 400.0, true, 2), None);
        for (t, argb) in [
            (-1.0, [255, 255, 255, 208]),
            (0.0, [255, 200, 200, 200]),
            (0.5, [255, 100, 164, 196]),
            (1.0, [255, 0, 128, 192]),
            (2.0, [255, 0, 56, 184]),
        ] {
            assert_eq!(
                hud::colour_toward([255, 200, 200, 200], [255, 0, 128, 192], t),
                argb,
                "{t}"
            );
        }
        for (t, top, shown) in [
            (0.0, 0.902_343_75, 25.0),
            (0.5, 0.5, 128.0),
            (1.0, 0.097_656_25, 231.0),
            (-1.0, 0.902_343_75, 25.0),
        ] {
            let (v, height) = hud::vertical_crop(t, 256.0, 25.0, 25.0);
            assert!(
                (v - top).abs() < 1e-6 && (height - shown).abs() < 1e-3,
                "{t}"
            );
        }
        let (top, bottom) = hud::DRAG_NITROUS_CROP;
        assert_eq!(hud::vertical_crop(0.0, 256.0, top, bottom).1, 45.0);
        assert!((hud::vertical_crop(1.0, 256.0, top, bottom).1 - 265.0).abs() < 1e-3);
    }

    /// The drag HUD on its own package: the numbers and red lines by the
    /// engine, the needle on the record's ends, the light's pulse and the
    /// needle's colour, the nitrous cropped from its bottom, and every group
    /// it draws in the package.
    #[test]
    fn the_drag_hud_fills_its_package() {
        let Some(package) = package("GLOBAL/InGameDrag.bun", "HUD_Drag.fng") else {
            return;
        };
        let strings = crate::language::Strings::default();
        let gauges = hud::DragGauges {
            rpm: 6500.0,
            limiter: 7000.0,
            redline: 6500.0,
            speed: 20.0,
            kmh: true,
            gear: 3,
            clutch_in: true,
            needle: (-43.0, 43.0),
            turbo: Some(0.0),
            nitrous: Some(0.5),
            pulse: Some((hud::Pulse::Green, 100.0)),
            nitrous_height: 256.0,
            position: Some((1, 2)),
            race_time: Some(12.5),
            heat: 0.5,
            heat_height: 256.0,
            message: Some((0x0598_B065, 300.0)),
            redline_blink: None,
            clock: 0.0,
        };
        let changes = hud::drag_changes(&gauges, &package, &strings);
        let change = |name: &str| changes.by_hash[&feng_hash(name)].clone();
        assert_eq!(
            change("3RDPERSONTACHRPMNUMBERS").texture,
            Some(feng_hash("DRAG_RPM_8000_LINES"))
        );
        assert_eq!(
            change("RPM_REDLINE").texture,
            Some(feng_hash("DRAG_RPM_REDLINES_6500"))
        );
        let needle = change("3RDPERSONNEEDLE");
        assert!((needle.rotation.unwrap() - (6500.0 / 7000.0 * 86.0 - 43.0)).abs() < 1e-3);
        assert_eq!(needle.colour, Some([0, 255, 0, 255]));
        assert_eq!(
            change("SHIFT_LIGHT").script,
            Some((feng_hash("PULSEGREEN"), 100.0))
        );
        assert_eq!(change("3RDPERSONSPEED").text.as_deref(), Some(" 72"));
        assert_eq!(change("3RDPERSONGEAR").text.as_deref(), Some("2"));
        // The clutch in, the package's own colour (`0x4C738A`, `+0x98`);
        // out, `0xFFFF8000` (`0x4C73A3`).
        assert_eq!(change("3RDPERSONGEAR").colour, None);
        let open = hud::drag_changes(
            &hud::DragGauges {
                clutch_in: false,
                ..gauges
            },
            &package,
            &strings,
        );
        assert_eq!(
            open.by_hash[&feng_hash("3RDPERSONGEAR")].colour,
            Some([255, 128, 0, 255])
        );
        assert_eq!(change("3RDPERSON_TURBODIAL").rotation, Some(127.0));
        // Half a bottle: 155 of 256 pixels shown, its bottom kept.
        let line = change("NOS_LINE");
        assert_eq!(line.size, Some([128.0, 155.0]));
        assert_eq!(line.position, Some([8.0, -1.0 + (256.0 - 155.0) * 0.5]));
        assert_eq!(change("NOS_GAMEBREAKER").hidden, Some(true));
        // Half hot: `r3_hud_formula_vectors`' mode 1, 178 pixels tall at
        // 210 (from the bar's 171 and 256).
        let heat = change("HEAT_BAR");
        assert_eq!(heat.size, Some([128.0, 178.0]));
        assert_eq!(heat.position, Some([-254.0, 171.0 + (256.0 - 178.0) * 0.5]));
        // A label: no strings here, so the package's own text stays.
        let message = change("SHIFTMESSAGE");
        assert_eq!(message.text, None);
        assert_eq!(message.script, Some((feng_hash("ZOOMIN"), 300.0)));
        for (objects, _) in hud::drag_groups(&gauges) {
            for hash in objects {
                assert!(
                    package.objects.iter().any(|object| object.hash == hash),
                    "{hash:08X} not in HUD_Drag"
                );
            }
        }
        // The place feature off (Race Position off, or a run alone): no
        // place, racers, race time or their backing; the tachometer's
        // `Drag_Position_Backing_03` stays.
        let alone = hud::DragGauges {
            position: None,
            ..gauges
        };
        let right = &hud::drag_groups(&alone)[1].0;
        for name in ["GROUP", "POSITIONBACKING", "RACETIME"] {
            assert!(!right.contains(&feng_hash(name)), "{name}");
        }
        assert!(right.contains(&feng_hash("DRAG_POSITION_BACKING_03")));
        let changes = hud::drag_changes(&alone, &package, &strings);
        assert!(!changes.by_hash.contains_key(&feng_hash("RACETIME")));
        let placed = &hud::drag_groups(&gauges)[1].0;
        assert!(placed.contains(&feng_hash("RACETIME")) && placed.contains(&feng_hash("GROUP")));
        // `Drag_Position_Backing_01` and `_02` are `PositionBacking`'s.
        let backing = package
            .objects
            .iter()
            .find(|object| object.hash == feng_hash("POSITIONBACKING"))
            .unwrap()
            .guid;
        for name in ["DRAG_POSITION_BACKING_01", "DRAG_POSITION_BACKING_02"] {
            let object = package
                .objects
                .iter()
                .find(|object| object.hash == feng_hash(name))
                .unwrap();
            assert_eq!(object.parent, Some(backing), "{name}");
        }
    }

    /// The drag's pieces the package hides and its features show: the red
    /// line on every car, blinking past it after a poor change, the turbo's
    /// dial, lines and red marks with a turbo; the excess over a full
    /// bottle pulses.
    #[test]
    fn the_drags_red_line_and_turbo_are_drawn() {
        let Some(package) = package("GLOBAL/InGameDrag.bun", "HUD_Drag.fng") else {
            return;
        };
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let gauges = hud::DragGauges {
            rpm: 6_800.0,
            limiter: 7_000.0,
            redline: 6_500.0,
            speed: 20.0,
            kmh: true,
            gear: 3,
            clutch_in: false,
            needle: (-43.0, 43.0),
            turbo: Some(0.0),
            nitrous: Some(1.5),
            pulse: None,
            nitrous_height: 256.0,
            position: None,
            race_time: None,
            heat: 0.5,
            heat_height: 256.0,
            message: None,
            redline_blink: None,
            clock: 300.0,
        };
        let of = |gauges: &hud::DragGauges, name: &str| {
            let changes = hud::drag_changes(gauges, &package, &strings);
            let mut found = Vec::new();
            for (objects, _) in hud::drag_groups(gauges) {
                let part = Changes {
                    only: Some(objects.into_iter().collect()),
                    ..changes.clone()
                };
                let object = package.named(name)[0];
                found.extend(
                    quads(&package, &part, &fonts, &strings)
                        .into_iter()
                        .filter(|quad| quad.object == object),
                );
            }
            found
        };
        let turbo = [
            "3RDPERSON_TURBOLINES",
            "3RDPERSON_TURBORED_1",
            "3RDPERSON_TURBORED_2",
            "3RDPERSON_TURBODIAL",
        ];
        for name in turbo {
            assert_eq!(
                package.objects[package.named(name)[0]].flags & FLAG_INVISIBLE,
                1,
                "{name}"
            );
            assert_eq!(of(&gauges, name).len(), 1, "{name}");
        }
        // A unit or two under the script's, through the groups.
        let near = |quad: &Quad, colour: [u8; 4], what: &str| {
            let drawn = quad.colours[0];
            assert!(
                drawn.iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= 2),
                "{what} {drawn:?} {colour:?}"
            );
        };
        let still = of(&gauges, "RPM_REDLINE");
        assert_eq!(still.len(), 1);
        assert_eq!(still[0].texture, Some(feng_hash("DRAG_RPM_REDLINES_6500")));
        near(&still[0], [117, 11, 11, 200], "still");
        for (ms, colour) in [
            (0.0, [255, 0, 0, 150]),
            (200.0, [150, 0, 0, 150]),
            (610.0, [255, 0, 0, 150]),
        ] {
            let blinking = hud::DragGauges {
                redline_blink: Some(ms),
                ..gauges
            };
            near(&of(&blinking, "RPM_REDLINE")[0], colour, "blinking");
        }
        let bottle = |gauges: &hud::DragGauges| of(gauges, "NOS_GAMEBREAKER")[0].colours[0][3];
        assert!((98..=100).contains(&bottle(&gauges)), "{}", bottle(&gauges));
        let lit = hud::DragGauges {
            clock: 600.0,
            ..gauges
        };
        assert!(bottle(&lit) >= 253, "{}", bottle(&lit));
        let plain = hud::DragGauges {
            turbo: None,
            ..gauges
        };
        for name in turbo {
            assert!(of(&plain, name).is_empty(), "{name}");
        }
        assert_eq!(of(&plain, "RPM_REDLINE").len(), 1);
    }

    /// The scripts an `Init` goes on to by itself and loop: the shift light
    /// on and off every 1200 ms in the race's package, lit but for a blink
    /// in the drift's (an alpha of -55 drawn as its low byte), the drift's
    /// points swelling.
    #[test]
    fn the_huds_loops_run() {
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let alpha = |bundle: &str, name: &str, clock: f32| {
            let package = package(bundle, name)?;
            let gauges = hud::Gauges {
                rpm: 6_900.0,
                limiter: 7_000.0,
                redline: 6_500.0,
                speed: 20.0,
                kmh: true,
                gear: 3,
                clutch_in: false,
                turbo: None,
                nitrous: None,
                hud_index: 0,
                tints: [None; 3],
                shift: Some((6_800.0, 0)),
                drift_angle: None,
                clock,
            };
            let changes = hud::changes(&gauges, &strings);
            let light = package.named("SHIFT_LIGHT")[0];
            Some(
                quads(&package, &changes, &fonts, &strings)
                    .iter()
                    .find(|quad| quad.object == light)
                    .map_or(0, |quad| quad.colours[0][3]),
            )
        };
        let race = ("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng");
        if alpha(race.0, race.1, 0.0).is_none() {
            return;
        }
        for (clock, lit) in [(0.0, true), (500.0, true), (700.0, false), (1_300.0, true)] {
            assert_eq!(alpha(race.0, race.1, clock).unwrap() > 0, lit, "{clock}");
        }
        for (bundle, name) in [
            ("GLOBAL/InGameDrift.bun", "HUD_Drift.fng"),
            ("GLOBAL/InGameRace.bun", "HUD_Short_Track.fng"),
        ] {
            let a = |clock| alpha(bundle, name, clock).unwrap();
            // A unit or two under, through the groups.
            assert!((197..=199).contains(&a(100.0)), "{name} {}", a(100.0));
            assert!((199..=201).contains(&a(400.0)), "{name} {}", a(400.0));
            assert!(a(335.0) < 30, "{name}");
            assert!(a(700.0) > 190, "{name}");
        }
        assert_eq!(
            hud::loop_clock(std::time::Duration::from_millis(4_800 * 1_000 + 650)),
            650.0
        );
        let drift = package("GLOBAL/InGameDrift.bun", "HUD_Drift.fng").unwrap();
        let point = drift.named("SP_DRIFT_POINT")[0];
        let height = |clock: f32| {
            let score = hud::DriftScore {
                multiplier: 1,
                points: Some(1_200),
                clock,
                ..Default::default()
            };
            let changes = hud::drift_score_changes(&score, &drift, &strings);
            let quads = quads(&drift, &changes, &fonts, &strings);
            let quad = quads.iter().find(|quad| quad.object == point).unwrap();
            quad.corners[2][1] - quad.corners[0][1]
        };
        let (rest, swollen) = (height(0.0), height(300.0));
        assert!((swollen / rest - 0.8).abs() < 0.01, "{swollen} of {rest}");
        assert!((height(900.0) / rest - 0.8).abs() < 0.01);
    }

    /// The drift HUD's points on its own package: the numbers grouped,
    /// the need's text, MAX at the most, the warning's script looped, and
    /// every group it draws in the package.
    #[test]
    fn the_drift_points_fill_their_package() {
        let Some(package) = package("GLOBAL/InGameDrift.bun", "HUD_Drift.fng") else {
            return;
        };
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let strings = crate::language::Strings::parse_wide(&english);
        let score = hud::DriftScore {
            best: 12345,
            total: 1234567,
            total_lit: Some(0.1),
            multiplier: 2,
            multiplier_lit: None,
            need: Some(1400),
            need_colour: [1, 2, 3, 255],
            warning: Some((false, 0.9)),
            comment: None,
            points: Some(321),
            points_colour: None,
            clock: 0.0,
        };
        let changes = hud::drift_score_changes(&score, &package, &strings);
        let change = |name: &str| changes.by_hash[&feng_hash(name)].clone();
        assert_eq!(change("BESTDRIFT").text.as_deref(), Some("12,345"));
        assert_eq!(change("SP_DRIFT_TOTAL").text.as_deref(), Some("1,234,567"));
        assert_eq!(
            change("SP_DRIFT_TOTAL").script,
            Some((feng_hash("HIGHLIGHT"), 100.0))
        );
        assert_eq!(change("DRIFT_MULTIPLIER_TEXT").text.as_deref(), Some("X2"));
        assert_eq!(
            change("SPEEDTRAP_SPEED_DATA").text.as_deref(),
            Some("1,400")
        );
        assert_eq!(
            change("NEXTSPEEED_TRAP_INDICATOR").text.as_deref(),
            Some("Gain 3X with:")
        );
        // `TooSlowToGain` loops in 400 ms.
        let (script, ms) = change("SLOWMESSAGE").script.unwrap();
        assert_eq!(script, feng_hash("TOOSLOWTOGAIN"));
        assert!((ms - 100.0).abs() < 1e-3);
        assert_eq!(change("COMMENT_DATA").hidden, Some(true));
        assert_eq!(change("SP_DRIFT_POINT").text.as_deref(), Some("321"));
        assert_eq!(change("SP_DRIFT_POINT").colour, None);
        // A lost drift: both texts in the colour given.
        let lost = hud::drift_score_changes(
            &hud::DriftScore {
                points_colour: Some([207, 48, 48, 255]),
                ..score
            },
            &package,
            &strings,
        );
        for name in ["SP_DRIFT_POINT", "SP_DRIFT_TITLE"] {
            assert_eq!(
                lost.by_hash[&feng_hash(name)].colour,
                Some([207, 48, 48, 255])
            );
        }
        let most = hud::drift_score_changes(
            &hud::DriftScore {
                need: None,
                ..score
            },
            &package,
            &strings,
        );
        let change = |name: &str| most.by_hash[&feng_hash(name)].clone();
        assert_eq!(change("SPEEDTRAP_SPEED_DATA").text.as_deref(), Some("----"));
        assert_eq!(
            change("NEXTSPEEED_TRAP_INDICATOR").text.as_deref(),
            Some("MAX")
        );
        for (objects, _) in hud::drift_score_groups() {
            for hash in objects {
                assert!(
                    package.objects.iter().any(|object| object.hash == hash),
                    "{hash:08X} not in HUD_Drift"
                );
            }
        }
    }

    /// The World Map as the runtime fills it: the map through the window on
    /// the image the code finds by name, the legend's rows filled in order
    /// and the rest hidden, the region's label on the object `0x4CBDA0`
    /// writes and the stale one hidden, the rings at the cursor.
    #[test]
    fn the_world_map_screen_fills_the_originals_objects() {
        let Some(package) = package("GLOBAL/GLOBALB.BUN", "UI_InGame_WorldMap.fng") else {
            return;
        };
        let map = feng_hash("TRACKMAP4000");
        let uv = [186.0 / 512.0, 175.0 / 512.0, 493.0 / 512.0, 482.0 / 512.0];
        let line = |label: &str, sponsor| LegendLine {
            icon: feng_hash("MINIMAP_ICON_CIRCUIT"),
            tint: [165, 60, 233],
            label: label.to_string(),
            sponsor,
            hidden: false,
            faded: false,
        };
        let mut view = WorldMapScreen {
            map_texture: map,
            uv,
            legend: vec![line("Circuit", true), line("Drag", false)],
            selected_row: Some(1),
            rings: [40.0, -20.0],
            region: Some("City Core".to_string()),
            triggers: ["L".to_string(), "R".to_string()],
            buttons: ["a", "", "c", "d", ""].map(str::to_string),
            keys: [0; 5],
            row_key: 0,
        };
        let changes = world_map_screen(&package, &view, 400.0);
        let drawn = quads(
            &package,
            &changes,
            &HashMap::new(),
            &crate::language::Strings::default(),
        );
        let image = drawn
            .iter()
            .find(|quad| package.objects[quad.object].hash == world_map_screen::IMAGE)
            .expect("the map's image");
        assert_eq!(image.texture, Some(map));
        assert_eq!(image.uv, uv);
        // Rows 1 and 2 drawn, 3 to 14 not; the sponsor's cross on row 1 only.
        let has = |name: &str| {
            drawn
                .iter()
                .any(|quad| package.objects[quad.object].hash == feng_hash(name))
        };
        assert!(has("DATA_A_1") && has("DATA_B_2") && has("DATA_D_1"));
        assert!(!has("DATA_D_2") && !has("DATA_A_3") && !has("ICON_BACKING_14"));
        let index_of = |guid: u32| package.objects.iter().position(|o| o.guid == guid);
        let region = index_of(world_map_screen::REGION).expect("the region's label");
        assert_eq!(changes.by_index[&region].text.as_deref(), Some("City Core"));
        let stale = index_of(world_map_screen::STALE_REGION).expect("the stale label");
        assert_eq!(changes.by_index[&stale].hidden, Some(true));
        let rings = index_of(world_map_screen::RINGS).expect("the rings");
        assert_eq!(changes.by_index[&rings].position, Some([40.0, -20.0]));
        let select = index_of(world_map_screen::TEXTS[1]).expect("the select line");
        assert_eq!(changes.by_index[&select].hidden, Some(true));
        // Row 1 left out: the cross where its tick was, its icon and the
        // sponsor's cross faded, its label disabled (`0x496920`,
        // `0x496B20`); row 2, picked and left out by it, keeps its
        // highlight.
        let quad_of = |changes: &Changes, name: &str| {
            let drawn = quads(
                &package,
                changes,
                &HashMap::new(),
                &crate::language::Strings::default(),
            );
            drawn
                .iter()
                .find(|quad| package.objects[quad.object].hash == feng_hash(name))
                .map(|quad| (quad.texture, quad.colours[0]))
                .expect("drawn")
        };
        // A colour goes through the screen's own, a step or two under.
        let near = |a: [u8; 4], b: [u8; 4]| (0..4).all(|k| a[k].abs_diff(b[k]) <= 2);
        let (texture, colour) = quad_of(&changes, "DATA_A_1");
        assert_eq!(texture, Some(0x62BC_0DFC));
        assert!(near(colour, world_map_screen::TICK_COLOUR), "{colour:?}");
        for line in &mut view.legend {
            (line.hidden, line.faded) = (true, true);
        }
        let changes = world_map_screen(&package, &view, 0.0);
        for name in ["DATA_A_1", "DATA_A_2"] {
            let (texture, colour) = quad_of(&changes, name);
            assert_eq!(texture, Some(0xB90F_50BB), "{name}");
            assert!(
                near(colour, world_map_screen::CROSS_COLOUR),
                "{name} {colour:?}"
            );
        }
        for name in ["DATA_B_1", "DATA_B_2", "DATA_D_1"] {
            let colour = quad_of(&changes, name).1;
            assert!(near(colour, [165, 60, 233, 60]), "{name} {colour:?}");
        }
        assert_eq!(
            changes.by_hash[&feng_hash("DATA_C_1")].script,
            Some((0x06B5_5037, 0.0))
        );
        assert_eq!(
            changes.by_hash[&feng_hash("DATA_C_2")].script,
            Some((0x249D_B7B7, 1_000.0))
        );
        // The scripts the label's responses run on the two messages, and
        // the colours' objects.
        let label = &package.objects[package.named("DATA_C_1")[0]];
        let runs = |message: &str| {
            label
                .responses
                .iter()
                .find(|response| response.message == feng_hash(message))
                .and_then(|response| response.commands.first())
                .map(|command| (command.id, command.param))
        };
        assert_eq!(
            runs("Button_Highlight"),
            Some((COMMAND_SET_SCRIPT, 0x249D_B7B7))
        );
        assert_eq!(
            runs("Button_Disable"),
            Some((COMMAND_SET_SCRIPT, 0x06B5_5037))
        );
        for (hash, colour) in [
            (0xDD9E_F5FF, world_map_screen::TICK_COLOUR),
            (0xC118_04C2, world_map_screen::CROSS_COLOUR),
        ] {
            let object = package
                .objects
                .iter()
                .find(|object| object.hash == hash)
                .expect("the colour's object");
            let words = object.init_state();
            // Blue, green, red and alpha, a word each.
            let [b, g, r, a] = [words[0], words[1], words[2], words[3]].map(|word| word as u8);
            assert_eq!([r, g, b, a], colour, "{hash:08X}");
        }
    }

    /// The minimap's filter note draws its backing, its green light and the
    /// language's word, nothing else of the package.
    #[test]
    fn the_maps_filter_note_draws_its_group_alone() {
        let Some(package) = package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng") else {
            return;
        };
        let file = std::fs::read("../nfsu2/LANGUAGES/German.bin").unwrap();
        let mut fonts = fonts(&bundle("GLOBAL/GLOBALA.BUN").unwrap());
        fonts.extend(language_fonts(&file));
        let strings = crate::language::Strings::parse_wide(&file);
        let drawn = quads(&package, &map_filter_note(), &fonts, &strings);
        let mut hashes: Vec<u32> = drawn
            .iter()
            .map(|quad| package.objects[quad.object].hash)
            .collect();
        hashes.dedup();
        assert_eq!(hashes, [0x053A_5193, 0xBF9C_C87C, 0x0D94_B769]);
        assert_eq!(drawn[0].texture, Some(feng_hash("FILTER_BACKING")));
        assert_eq!(drawn[1].texture, Some(feng_hash("FILTER_LIGHT")));
        let common = bundle("GLOBAL/InGameCommon.bun").unwrap();
        let mut packs = texture_packs(&bundle("GLOBAL/InGameFreeRoam.bun").unwrap());
        packs.extend(texture_packs(&common));
        for quad in &drawn[..2] {
            assert!(pack_texture(&packs, quad.texture.unwrap()).is_some());
        }
        // Beside the disc, whose centre is at (-223, 142) of the canvas.
        let [x, y, ..] = drawn[1].corners[0];
        let at = [320.0 - 143.0 - 10.667 - 8.0, 240.0 + 196.0 + 3.0 - 8.0];
        assert!(
            (x - at[0]).abs() < 0.01 && (y - at[1]).abs() < 0.01,
            "{x} {y}"
        );
        let word = &package.objects[drawn[2].object];
        assert_eq!(strings.get(word.label_hash.unwrap()), Some("Filter"));
    }

    /// The World Map's two lines of words in every language offered: no
    /// text on another, all inside the frame, the legend's row's words in
    /// the language.
    #[test]
    fn the_world_maps_words_fit_every_language() {
        let Some(package) = package("GLOBAL/GLOBALB.BUN", "UI_InGame_WorldMap.fng") else {
            return;
        };
        let globala = bundle("GLOBAL/GLOBALA.BUN").unwrap();
        for language in crate::language::OFFERED {
            let file = std::fs::read(format!("../nfsu2/{}", language.file())).unwrap();
            let mut fonts = fonts(&globala);
            fonts.extend(language_fonts(&file));
            let strings = crate::language::Strings::parse_wide(&file);
            for row in [0x9DB5_4A80, 0xC6B7_EB02] {
                let words = strings.get(row).expect("the row's words");
                let view = WorldMapScreen {
                    map_texture: 1,
                    uv: [0.0, 0.0, 1.0, 1.0],
                    legend: Vec::new(),
                    selected_row: None,
                    rings: [0.0; 2],
                    region: None,
                    triggers: ["L".to_string(), "R".to_string()],
                    buttons: [
                        "X GPS or Teleport".to_string(),
                        format!("SELECT {words}"),
                        "CIRCLE Back".to_string(),
                        "Sticks: cursor, zoom".to_string(),
                        format!("SQUARE {}", strings.label("DEACTIVATE_GPS").unwrap()),
                    ],
                    keys: [0; 5],
                    row_key: 0,
                };
                let changes = world_map_screen(&package, &view, 0.0);
                let drawn = quads(&package, &changes, &fonts, &strings);
                let rects = world_map_screen::TEXTS.map(|guid| {
                    let object = package.objects.iter().position(|o| o.guid == guid);
                    drawn
                        .iter()
                        .filter(|quad| Some(quad.object) == object)
                        .flat_map(|quad| quad.corners)
                        .fold(None, |rect: Option<[f32; 4]>, [x, y, ..]| {
                            let [l, t, r, b] = rect.unwrap_or([x, y, x, y]);
                            Some([l.min(x), t.min(y), r.max(x), b.max(y)])
                        })
                        .expect("drawn")
                });
                for (a, [l, t, r, b]) in rects.iter().enumerate() {
                    assert!(
                        *l > 22.0 && *r < 617.0 && *b < 457.0,
                        "{language:?} {a} {rects:?}"
                    );
                    // The two lines' glyph cells overlap by less than their
                    // padding.
                    for [l2, t2, r2, b2] in &rects[a + 1..] {
                        assert!(
                            r < l2 || r2 < l || b - 3.0 <= *t2 || b2 - 3.0 <= *t,
                            "{language:?} {a} {rects:?}"
                        );
                    }
                }
            }
        }
    }

    fn bundle(name: &str) -> Option<Vec<u8>> {
        let raw = std::fs::read(format!("../nfsu2/{name}")).ok()?;
        Some(if raw.starts_with(b"JDLZ") {
            gizmo_nfs::compression::decompress(&raw).ok()?
        } else {
            raw
        })
    }

    fn package(bundle_name: &str, name: &str) -> Option<Package> {
        let bytes = bundle(bundle_name)?;
        packages(&bytes)
            .into_iter()
            .find(|(each, _)| each.eq_ignore_ascii_case(name))
            .map(|(_, body)| Package::parse(&body))
    }

    /// The pause screen, as `fengdump.py UI_Pause --table` reads it: 63
    /// objects, the header "Pause" at (-247.7, -61.3) in the 21-point
    /// Conduit, and ten icon slots.
    #[test]
    fn the_pause_package_reads() {
        let Some(pause) = package("GLOBAL/InGameCommon.bun", "UI_pause.fng") else {
            return;
        };
        assert_eq!(pause.objects.len(), 63);
        let header = pause.named("HEADER_TEXT");
        assert_eq!(header.len(), 1);
        let header = &pause.objects[header[0]];
        assert_eq!(header.kind, kind::STRING);
        let words = header.init_state();
        assert!((float(&words, 7) + 247.7).abs() < 0.1 && (float(&words, 8) + 61.3).abs() < 0.1);
        assert_eq!(
            header.label_hash,
            Some(crate::car_materials::bstring_hash("PAUSE_TITLE"))
        );
        let font = &pause.resources[header.resource.unwrap()];
        assert_eq!(font.name, "ConduitMdITC_TT21i.ffn");
        for slot in 1..=10 {
            assert_eq!(
                pause.named(&format!("option_{slot}")).len(),
                1,
                "option_{slot}"
            );
        }
        assert!(pause.named("OPTION_MASTER").len() == 1);
    }

    /// The 21-point Conduit out of GLOBALA: its glyphs and texture, and a
    /// string laid out left to right from the origin.
    #[test]
    fn the_conduit_font_lays_out_a_string() {
        let Some(globala) = bundle("GLOBAL/GLOBALA.BUN") else {
            return;
        };
        let fonts = fonts(&globala);
        let font = fonts
            .get(&feng_hash("ConduitMdITC_TT21i"))
            .expect("the 21-point Conduit");
        assert!(font.glyphs.len() > 90, "{} glyphs", font.glyphs.len());
        assert_eq!(font.texture.to_ascii_uppercase(), "CONDUITMDITC_TT21I");
        assert_eq!(font.texture_size, [256, 256]);
        let glyphs = font.layout("Pause", 0, 0, 0);
        assert_eq!(glyphs.len(), 5);
        assert!(glyphs.windows(2).all(|pair| pair[1].1 > pair[0].1));
        let centred = font.layout("Pause", 1, 0, 0);
        let width: f32 = "Pause"
            .chars()
            .map(|c| f32::from(font.glyphs[&(c as u16)].advance))
            .sum();
        assert!((centred[0].1 - glyphs[0].1 + width * 0.5).abs() < 4.0);
    }

    /// A package part's price place (`0x53B7B0`): "Installed" on the car,
    /// "Owned" bought and off it, else its price, `%$d`; the first two are
    /// marked bought.
    #[test]
    fn a_package_part_says_whether_it_is_fitted() {
        let part = |price, installed, owned| PackagePart {
            name: "Cams".into(),
            price,
            installed,
            owned,
        };
        let text = |part: PackagePart| part.price_text("Installed", "Owned");
        assert_eq!(text(part(Some(1_500), false, false)), "1,500");
        assert_eq!(text(part(None, true, true)), "Installed");
        assert_eq!(text(part(None, true, false)), "Installed");
        assert_eq!(text(part(None, false, true)), "Owned");
        assert!(!part(Some(1_500), false, false).purchased());
        assert!(part(None, false, true).purchased());
    }

    /// The package contents as the PC draws them (`research-run98/screens/4`):
    /// the name white, an installed part's "Installed" and its dot in
    /// `Purchased`'s orange, a price as `Init` leaves it. The name never
    /// runs `Purchased`, whose (100, 0, 0) is what drew it dark red.
    #[test]
    fn a_bought_part_marks_its_price_and_dot_not_its_name() {
        let Some(package) = package("FRONTEND/FrontB.lzc", "UI_ChoosePerformancePackage.fng")
        else {
            return;
        };
        let changes = package_screen(
            &package,
            &PackageScreen {
                rows: vec![IconRow::default(), IconRow::default()],
                selected: 1,
                contents: Some(vec![
                    PackagePart {
                        name: "Short Throw Shift Kit".into(),
                        price: None,
                        installed: true,
                        owned: true,
                    },
                    PackagePart {
                        name: "Lightweight Flywheel".into(),
                        price: Some(400),
                        installed: false,
                        owned: false,
                    },
                ]),
                words: ("Installed".into(), "Owned".into()),
                ..Default::default()
            },
            0.0,
        );
        let purchased = feng_hash("PURCHASED");
        let get = |name: &str| {
            changes
                .by_hash
                .get(&feng_hash(name))
                .cloned()
                .unwrap_or_default()
        };
        assert_eq!(get("PartName_1").script, None);
        assert_eq!(get("PartPrice_1").script.map(|(id, _)| id), Some(purchased));
        assert_eq!(get("PartPrice_1").text.as_deref(), Some("Installed"));
        assert_eq!(get("PURCHASED_ICON_1").hidden, Some(false));
        assert_eq!(
            get("PURCHASED_ICON_1").script.map(|(id, _)| id),
            Some(purchased)
        );
        assert_eq!(get("PartPrice_2").script, None);
        assert_eq!(get("PURCHASED_ICON_2").hidden, Some(true));
        // `Purchased` on a price is the orange, on a name the dark red: the
        // colour's first three words, blue, green and red.
        let colour = |object: &str| {
            let index = package.named(object)[0];
            let script = package.objects[index]
                .script(purchased)
                .expect("PURCHASED")
                .clone();
            let words = package.objects[index].state_at(&script, 0.0);
            [words[0], words[1], words[2]]
        };
        assert_eq!(colour("PartPrice_1"), [48, 128, 207], "BGR");
        assert_eq!(colour("PartName_1"), [0, 0, 100], "BGR");
    }

    /// Where a list sells nothing no price is drawn, nor its words: the
    /// parts', the paints', the packages' and the cart's "Total Cost".
    #[test]
    fn a_list_that_sells_nothing_draws_no_price() {
        use crate::fe_touch::object_rect;
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        for (name, priced) in [
            (
                "UI_GenericParts_Browser.fng",
                &[browser::PART_PRICE, browser::TOTAL][..],
            ),
            ("UI_IcePartsOverlay.fng", &[browser::PART_PRICE]),
            ("UI_NeonPartsOverlay.fng", &[browser::PART_PRICE]),
            ("UI_DecalsOverlay.fng", &[browser::PART_PRICE]),
            ("UI_ChoosePaintCategory.fng", &[browser::TOTAL]),
            ("UI_ChooseVinylLayer.fng", &[browser::TOTAL]),
            ("UI_DecalMain.fng", &[browser::TOTAL]),
            ("UI_Paint.fng", &[browser::TOTAL, paint_screen::PRICE]),
            (
                "UI_ChoosePerformancePackage.fng",
                &[
                    package_screen::TOTAL,
                    package_screen::TOTAL_LABEL,
                    package_screen::DISCOUNT,
                    package_screen::DISCOUNT_LABEL,
                ],
            ),
        ] {
            let Some(package) = package("FRONTEND/FrontB.lzc", name) else {
                return;
            };
            let words = package
                .objects
                .iter()
                .enumerate()
                .filter(|(_, object)| priced.contains(&object.hash) || object.hash == 0x1C66_3AA6)
                .map(|(index, _)| index)
                .collect::<Vec<_>>();
            assert!(words.len() >= priced.len(), "{name}");
            let mut changes = Changes::default();
            if name == "UI_Paint.fng" {
                // Its price stands with the swatches, up once they are in.
                let view = PaintScreen {
                    swatches: vec![[1, 2, 3]; 60],
                    focused: true,
                    ..Default::default()
                };
                changes = paint_screen(&package, &view, 0.0);
            }
            // The browser's name line stands clear until its list opens.
            changes.by_hash.entry(0x4A13_16E9).or_default().alpha = Some(255);
            for &hash in priced {
                changes.by_hash.entry(hash).or_default().text = Some(money(400));
            }
            let drawn = |changes: &Changes| {
                let quads = quads(&package, changes, &fonts, &strings);
                words
                    .iter()
                    .filter(|&&index| object_rect(&quads, index).is_some())
                    .count()
            };
            assert_eq!(drawn(&changes), words.len(), "{name}");
            hide_prices(&mut changes);
            assert_eq!(drawn(&changes), 0, "{name}");
        }
    }

    #[test]
    fn money_is_grouped_without_a_sign() {
        assert_eq!(money(98_765_954), "98,765,954");
        assert_eq!(money(999_999_999), "999,999,999");
        assert_eq!(money(1_000), "1,000");
        assert_eq!(money(999), "999");
        assert_eq!(money(0), "0");
        // French's space, German's full stop.
        assert_eq!(money_grouped(1_234_567, ' '), "1 234 567");
        assert_eq!(money_grouped(12_500, '.'), "12.500");
        let mut changes = Changes::default();
        changes.object("PLAYER_CASH").hidden = Some(true);
        bank_line(&mut changes, 12_500);
        let cash = &changes.by_hash[&feng_hash("PLAYER_CASH")];
        assert_eq!(
            (cash.hidden, cash.text.as_deref()),
            (Some(false), Some("12,500"))
        );
        assert_eq!(
            changes.by_hash[&feng_hash("PLAYER_NAME")].hidden,
            Some(true)
        );
    }

    /// The Vita's 960 by 544: the canvas at 1.133, 117.3 in from each side;
    /// the tachometer's corner moved out to the right edge.
    #[test]
    fn the_canvas_scales_evenly() {
        use canvas::{to_screen, Anchor};
        let screen = [960.0, 544.0];
        assert!((canvas::scale(screen) - 544.0 / 480.0).abs() < 1e-6);
        assert!((canvas::margin(screen) - 117.333).abs() < 1e-3);
        let [x, y] = to_screen([0.0, 0.0], screen, Anchor::Centre);
        assert!((x - 117.333).abs() < 1e-3 && y.abs() < 1e-6);
        let [x, y] = to_screen([640.0, 480.0], screen, Anchor::Right);
        assert!((x - 960.0).abs() < 1e-3 && (y - 544.0).abs() < 1e-3);
        let [x, _] = to_screen([0.0, 0.0], screen, Anchor::Left);
        assert!(x.abs() < 1e-6);
        // A circle stays one: 100 across and 100 down scale alike.
        let a = to_screen([100.0, 100.0], screen, Anchor::Centre);
        let b = to_screen([200.0, 200.0], screen, Anchor::Centre);
        assert!(((b[0] - a[0]) - (b[1] - a[1])).abs() < 1e-4);
    }

    /// The options list as `0x52FDB0` and `0x530AA0` place it: the first
    /// row's name at the title master's left, 3 above its top (-270.2,
    /// -141.9), the next 36 down; a slider's base between its arrows, 165.2
    /// across and centred in the value's box; the arrows on the focused row
    /// only; nothing in the slots past the seventh.
    #[test]
    fn the_options_list_lays_out_its_rows() {
        let (Some(list), Some(globala)) = (
            package("GLOBAL/InGameCommon.bun", "UI_PauseOptions.fng"),
            bundle("GLOBAL/GLOBALA.BUN"),
        ) else {
            return;
        };
        let fonts = fonts(&globala);
        let rows = (0..9)
            .map(|k| ListRow {
                name: format!("Row {k}"),
                value: "1.00".to_string(),
                arrows: true,
                slider: (k % 2 == 0).then_some(0.5),
                ours: false,
                greyed: false,
                value_colour: None,
                skip: false,
            })
            .collect::<Vec<_>>();
        let changes = options_list(&list, &fonts, &rows, 1, 0, None, Some("AUDIO"), 0.0);
        let at = |name: &str| changes.by_hash[&feng_hash(name)].position.unwrap();
        let [x, y] = at("OPTION_NAME_1");
        assert!(
            (x + 270.2).abs() < 0.05 && (y + 141.9).abs() < 0.05,
            "{x} {y}"
        );
        assert!((at("OPTION_NAME_2")[1] - y - 36.0).abs() < 1e-3);
        let base = &changes.by_hash[&feng_hash("SLIDER_BASE_1")];
        assert!((base.size.unwrap()[0] - 165.2).abs() < 0.05);
        assert!((base.position.unwrap()[0] - 124.7).abs() < 0.05);
        assert_eq!(
            changes.by_hash[&feng_hash("SLIDER_BASE_2")].hidden,
            Some(true)
        );
        assert_eq!(
            changes.by_hash[&feng_hash("LEFT_ARROW_2")].hidden,
            Some(false)
        );
        assert_eq!(
            changes.by_hash[&feng_hash("LEFT_ARROW_1")].hidden,
            Some(true)
        );
        assert_eq!(
            changes.by_hash[&feng_hash("OPTION_NAME_8")].hidden,
            Some(true)
        );
        assert_eq!(
            changes.by_hash[&feng_hash("ScrollBar_Handle")].hidden,
            Some(false)
        );
        // The backing is the open broadcast's and never hidden (`0x4D93C0`,
        // `0x552780`).
        assert!(!changes
            .by_hash
            .contains_key(&feng_hash("SCROLLBAR_BACKING")));
        // The knob half way along the travel inside the 4-unit insets.
        let knob = at("SLIDER_KNOB_1");
        let start = 124.7 - 82.6 + 4.0;
        assert!(
            (knob[0] - 0.5 - (start + 0.5 * 157.2)).abs() < 0.05,
            "{knob:?}"
        );
    }

    /// A row that is not the original's has its name in the list's blue,
    /// not the word "(ours)" (run 0269); focused it pulses lime
    /// as every row does, and a greyed one stays grey.
    #[test]
    fn rows_not_the_originals_are_blue() {
        let (Some(list), Some(globala)) = (
            package("GLOBAL/InGameCommon.bun", "UI_PauseOptions.fng"),
            bundle("GLOBAL/GLOBALA.BUN"),
        ) else {
            return;
        };
        let fonts = fonts(&globala);
        let rows = (0..4)
            .map(|k| ListRow {
                name: format!("Row {k}"),
                value: "1.00".to_string(),
                ours: k != 2,
                greyed: k == 3,
                value_colour: (k < 2).then_some(list::CHANGED),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let changes = options_list(&list, &fonts, &rows, 1, 0, None, None, 0.0);
        let colour =
            |slot: usize| changes.by_hash[&feng_hash(&format!("OPTION_NAME_{slot}"))].colour;
        let value =
            |slot: usize| changes.by_hash[&feng_hash(&format!("OPTION_DATA_{slot}"))].colour;
        // A Developer value's colour off its focus, the list's own on it.
        assert_eq!(value(1), Some(list::CHANGED));
        assert_eq!(value(2), None, "focused");
        assert_eq!(value(3), None);
        assert_eq!(colour(1), Some(list::NOT_ORIGINAL));
        assert_eq!(colour(2), None, "focused");
        assert_eq!(colour(3), None, "the original's");
        assert_eq!(colour(4), Some([155, 155, 155, 255]), "greyed");
        for slot in 1..=4 {
            let text = changes.by_hash[&feng_hash(&format!("OPTION_NAME_{slot}"))]
                .text
                .clone()
                .unwrap();
            assert!(!text.contains("ours"), "{text}");
        }
    }

    /// The pause screen's quads: the header's glyphs in its green, the
    /// frame's boxes, nothing of the invisible master slot.
    /// The HUD asks for its tachometer group and nitrous mask only, and the
    /// walk skips every subtree holding neither and every hidden one: what
    /// it draws is exactly a full walk's quads of those objects, in order.
    #[test]
    fn the_hud_walks_only_what_it_draws() {
        let (Some(hud_package), Some(globala), Ok(english)) = (
            package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng"),
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let fonts = fonts(&globala);
        let gauges = hud::Gauges {
            rpm: 4_500.0,
            limiter: 7_000.0,
            redline: 6_500.0,
            speed: 22.0,
            kmh: true,
            gear: 4,
            clutch_in: true,
            turbo: Some(0.3),
            nitrous: Some(0.5),
            hud_index: 0,
            tints: [None; 3],
            shift: None,
            drift_angle: None,
            clock: 0.0,
        };
        let changes = hud::changes(&gauges, &strings);
        let only = changes.only.clone().expect("the HUD picks its groups");
        let drawn = quads(&hud_package, &changes, &fonts, &strings);
        assert!(drawn.len() > 10, "{} quads", drawn.len());
        let mut inside = vec![false; hud_package.objects.len()];
        fn under(package: &Package, index: usize, inside: &mut [bool]) {
            inside[index] = true;
            for &child in &package.objects[index].children {
                under(package, child, inside);
            }
        }
        for (index, object) in hud_package.objects.iter().enumerate() {
            if only.contains(&object.hash) {
                under(&hud_package, index, &mut inside);
            }
        }
        let mut full = changes.clone();
        full.only = None;
        let reference: Vec<Quad> = quads(&hud_package, &full, &fonts, &strings)
            .into_iter()
            .filter(|quad| inside[quad.object])
            .collect();
        assert_eq!(drawn, reference);
    }

    /// Item 62's timing of the HUD's two free-roam builds a frame, the
    /// gauges (two groups picked) and the bank (one), of a package that
    /// holds the whole race HUD: microseconds a build on the host.
    /// `cargo test --release --bin pcdrive the_hud_builds_timed -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn the_hud_builds_timed() {
        let (Some(hud_package), Some(globala), Ok(english)) = (
            package("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng"),
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let fonts = fonts(&globala);
        let gauges: Vec<Changes> = (0..200)
            .map(|k| {
                hud::changes(
                    &hud::Gauges {
                        rpm: 2_000.0 + 25.0 * k as f32,
                        limiter: 7_000.0,
                        redline: 6_500.0,
                        speed: 10.0 + 0.1 * k as f32,
                        kmh: true,
                        gear: 3,
                        clutch_in: true,
                        turbo: Some(0.3),
                        nitrous: Some(0.5),
                        hud_index: 0,
                        tints: [None; 3],
                        shift: None,
                        drift_angle: None,
                        clock: 0.0,
                    },
                    &strings,
                )
            })
            .collect();
        // The bank's group (`main.rs`'s `BANK_GROUP`, `BANK_DATA`).
        let mut bank = Changes::default();
        bank.only = Some([0x3F86_44CA].into_iter().collect());
        bank.by_hash.entry(0x3F86_44CA).or_default().hidden = Some(false);
        bank.by_hash.entry(0x1930_B057).or_default().text = Some("$123,456".to_string());
        let rounds = 20;
        let started = std::time::Instant::now();
        let mut quads = 0;
        for _ in 0..rounds {
            for changes in &gauges {
                quads += quads_with(&hud_package, changes, &fonts, &strings, false).len();
            }
        }
        let gauge_us = started.elapsed().as_secs_f64() * 1e6 / f64::from(rounds * 200);
        let started = std::time::Instant::now();
        for _ in 0..rounds * 200 {
            quads += quads_with(&hud_package, &bank, &fonts, &strings, false).len();
        }
        let bank_us = started.elapsed().as_secs_f64() * 1e6 / f64::from(rounds * 200);
        println!(
            "HUD builds over {} objects: gauges {gauge_us:.1} us, bank {bank_us:.1} us ({quads} quads)",
            hud_package.objects.len()
        );
    }

    #[test]
    fn the_pause_screen_draws() {
        let (Some(pause), Some(globala), Ok(english)) = (
            package("GLOBAL/InGameCommon.bun", "UI_pause.fng"),
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let fonts = fonts(&globala);
        let quads = quads(&pause, &Changes::default(), &fonts, &strings);
        let header = pause.named("HEADER_TEXT")[0];
        let glyphs = quads
            .iter()
            .filter(|q| q.object == header)
            .collect::<Vec<_>>();
        assert_eq!(glyphs.len(), 5, "\"Pause\"");
        // (202, 244, 138) through two groups at `(a b + 128) >> 8`.
        assert_eq!(glyphs[0].colours[0], [200, 242, 137, 253]);
        // Left of centre and above it, where the header sits in 640 x 480.
        assert!(glyphs[0].corners[0][0] < 320.0 && glyphs[0].corners[0][1] < 240.0);
        let master = pause.named("OPTION_MASTER")[0];
        assert!(
            !quads.iter().any(|q| q.object == master)
                || pause.objects[master].flags & FLAG_INVISIBLE == 0
        );
        assert!(quads.len() > 30, "{} quads", quads.len());
    }

    /// N16: the board's rows draw from each race HUD's own
    /// `LeaderBoardGroup`, the unused row hidden, and the split notice from
    /// `SplitTimeText` once its animation runs.
    #[test]
    fn the_race_board_draws_from_the_packages() {
        use crate::race_board::{
            changes as board, ordinary_rows, Entry, SplitNotice, ZOOM_IN_GREEN,
        };
        let (Some(globala), Ok(english)) = (
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        // GLOBALA's fonts, then the language file's, as the runtime holds
        // them (`load_front_end`; N18: TT38bi is the language file's).
        let mut fonts = fonts(&globala);
        for (hash, font) in super::fonts(&english) {
            fonts.entry(hash).or_insert(font);
        }
        // Each board's row buffer (`Sb`), which its printf cuts a name to
        // less the NUL (`0x537B30`): 31 characters on free roam's, 14 on
        // Street X's and a drift's.
        for (file, name, buffer) in [
            ("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng", 32),
            ("GLOBAL/InGameRace.bun", "HUD_Short_Track.fng", 15),
            ("GLOBAL/InGameDrift.bun", "HUD_Drift.fng", 15),
        ] {
            let Some(hud) = package(file, name) else {
                return;
            };
            let index = |object: &str| {
                hud.objects
                    .iter()
                    .position(|o| o.hash == feng_hash(object))
                    .unwrap_or_else(|| panic!("{name}: {object}"))
            };
            for n in 1..=4 {
                let data = &hud.objects[index(&format!("LBData_{n}"))];
                assert_eq!(data.buffer, buffer, "{name}: LBData_{n}");
            }
            // The profile's longest name and a board's 31, in both phases'
            // rows and a drift's: cut to the row's buffer, the drawn glyphs
            // the cut's.
            let fifteen = "ABCDEFGHIJKLMNO";
            let long = crate::profile_name::board("ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789");
            for (local, drift) in [(fifteen, false), (long, false), (fifteen, true)] {
                let entries: Vec<Entry> = [local, "Racer 1"]
                    .into_iter()
                    .map(|racer| Entry {
                        name: racer.to_string(),
                        live: racer == local,
                        ..Entry::default()
                    })
                    .collect();
                let rows = if drift {
                    crate::race_board::drift_rows(&entries, true)
                } else {
                    ordinary_rows(&entries, 1, false)
                };
                let mut changes = board(&rows, drift, &hud, &strings);
                let want: String = local.chars().take(buffer as usize - 1).collect();
                assert_eq!(
                    changes.by_hash[&feng_hash("LBData_1")].text.as_deref(),
                    Some(want.as_str()),
                    "{name}: {local}"
                );
                changes.only = Some([feng_hash("LeaderBoardGroup")].into());
                let row = index("LBData_1");
                let glyphs = quads(&hud, &changes, &fonts, &strings)
                    .iter()
                    .filter(|q| q.object == row)
                    .count();
                assert_eq!(glyphs, want.chars().count(), "{name}: {local}");
            }
            let entries: Vec<Entry> = (0..3)
                .map(|i| Entry {
                    name: format!("Racer {i}"),
                    gap: i * 4000,
                    ..Entry::default()
                })
                .collect();
            let rows = ordinary_rows(&entries, 2, false);
            let mut changes = board(&rows, false, &hud, &strings);
            changes.only = Some([feng_hash("LeaderBoardGroup")].into());
            let drawn = quads(&hud, &changes, &fonts, &strings);
            for n in 1..=3 {
                for object in [format!("LBData_{n}"), format!("LeaderText_{n}")] {
                    let at = index(&object);
                    assert!(
                        drawn.iter().any(|q| q.object == at),
                        "{name}: {object} drawn"
                    );
                }
            }
            let fourth = index("LBData_4");
            assert!(
                !drawn.iter().any(|q| q.object == fourth),
                "{name}: row 4 hidden"
            );
            let notice = SplitNotice {
                shown: true,
                stamp: 0,
                text: Some("-1.00".into()),
                animation: Some((ZOOM_IN_GREEN, 0)),
            };
            let mut split = notice.changes(3_600);
            split.only = Some([feng_hash("SplitTimeText")].into());
            let at = index("SplitTimeText");
            let drawn = quads(&hud, &split, &fonts, &strings);
            assert!(
                drawn.iter().any(|q| q.object == at),
                "{name}: the split drawn"
            );
        }
    }

    /// N4c: the results page's rows from `UI_PostRaceResults`, the unused
    /// rows hidden, and the reward page's name and numbers.
    #[test]
    fn the_post_race_pages_draw() {
        use crate::race_results::{results_changes, reward_changes, Row, BANK_WON};
        let (Some(results), Some(reward), Some(globala), Ok(english)) = (
            package("GLOBAL/InGameRace.bun", "UI_PostRaceResults.fng"),
            package("GLOBAL/InGameRace.bun", "UI_PostRaceReward.fng"),
            bundle("GLOBAL/GLOBALA.BUN"),
            std::fs::read("../nfsu2/LANGUAGES/English.bin"),
        ) else {
            return;
        };
        let strings = crate::language::Strings::parse(&english);
        let mut fonts = fonts(&globala);
        for (hash, font) in super::fonts(&english) {
            fonts.entry(hash).or_insert(font);
        }
        let index = |package: &Package, object: &str| {
            package
                .objects
                .iter()
                .position(|o| o.hash == feng_hash(object))
                .unwrap_or_else(|| panic!("{object}"))
        };
        let rows: Vec<Row> = (1..=3)
            .map(|rank| Row {
                rank,
                name: format!("Racer {rank}"),
                car: "Escalade".into(),
                ticks: 4000 * 70 + i64::from(rank),
                points: None,
                local: rank == 2,
                racer: rank as usize - 1,
            })
            .collect();
        let drawn = quads(
            &results,
            &results_changes(&rows, &strings),
            &fonts,
            &strings,
        );
        for n in 1..=3 {
            let at = index(&results, &format!("PLAYER_DATA_{n}"));
            assert!(drawn.iter().any(|q| q.object == at), "row {n} drawn");
        }
        for n in 4..=6 {
            let at = index(&results, &format!("PLAYER_DATA_{n}"));
            assert!(!drawn.iter().any(|q| q.object == at), "row {n} hidden");
        }
        let online = index(&results, "ONLINE_DATA_01");
        assert!(
            !drawn.iter().any(|q| q.object == online),
            "the online line hidden"
        );
        let drawn = quads(
            &reward,
            &reward_changes("Player", 300, 200),
            &fonts,
            &strings,
        );
        let name = index(&reward, "PLAYER_NAME");
        assert!(drawn.iter().any(|q| q.object == name));
        let bank = reward
            .objects
            .iter()
            .position(|o| o.hash == BANK_WON)
            .expect("Bank Won's number");
        assert!(drawn.iter().any(|q| q.object == bank));
    }

    fn colour_track(alpha: u32) -> Track {
        Track {
            param_type: 6,
            words: 4,
            action: 0,
            length: 0,
            offset: Some(0),
            base: vec![255, 255, 255, alpha],
            keys: Vec::new(),
        }
    }

    fn position_track(x: f32, y: f32) -> Track {
        Track {
            param_type: 3,
            words: 2,
            action: 0,
            length: 0,
            offset: Some(7),
            base: vec![x.to_bits(), y.to_bits()],
            keys: Vec::new(),
        }
    }

    /// A colour track from alpha `from` that adds each key's `(ms, delta)`,
    /// so its value changes with t.
    fn fade_track(from: u32, keys: &[(i32, i32)]) -> Track {
        Track {
            length: keys.last().map_or(0, |key| key.0),
            base: vec![255, 255, 255, from],
            keys: keys
                .iter()
                .map(|&(ms, delta)| (ms, vec![0, 0, 0, delta as u32]))
                .collect(),
            ..colour_track(from)
        }
    }

    fn script(name: &str, length: u32, chain: Option<&str>, tracks: Vec<Track>) -> Script {
        Script {
            id: feng_hash(name),
            length,
            flags: 0,
            chain: chain.map(feng_hash),
            events: Vec::new(),
            tracks,
        }
    }

    fn test_object(scripts: Vec<Script>) -> Object {
        Object {
            kind: kind::IMAGE,
            hash: 0,
            guid: 1,
            flags: 0,
            resource: None,
            parent: None,
            data: vec![0; 17],
            text: String::new(),
            label_hash: None,
            justification: 0,
            leading: 0,
            max_width: 0,
            buffer: 0,
            scripts,
            responses: Vec::new(),
            children: Vec::new(),
            init_words: Vec::new(),
            init_matrix: IDENTITY,
            rest_words: Vec::new(),
            rest_matrix: IDENTITY,
        }
    }

    /// `0x541DB0`: the colour track first, the rest only while the alpha
    /// is then not 0.
    #[test]
    fn the_gate_keeps_a_hidden_object_in_place() {
        let mut words = vec![0u32; 17];
        words[3] = 255;
        words[7] = 1.0f32.to_bits();
        let hide = script(
            "HIDE",
            0,
            None,
            vec![colour_track(0), position_track(5.0, 6.0)],
        );
        apply(&mut words, &hide, 0.0);
        assert_eq!((words[3], float(&words, 7)), (0, 1.0), "hidden in place");
        // With no colour track, nothing moves an object at alpha 0.
        let slide = script("SLIDE", 0, None, vec![position_track(5.0, 6.0)]);
        apply(&mut words, &slide, 0.0);
        assert_eq!(float(&words, 7), 1.0);
        let show = script(
            "SHOW",
            0,
            None,
            vec![colour_track(100), position_track(5.0, 6.0)],
        );
        apply(&mut words, &show, 0.0);
        assert_eq!(
            (words[3], float(&words, 7), float(&words, 8)),
            (100, 5.0, 6.0)
        );
    }

    /// `0x54CE60`: a chain at the end, a stop held, a loop and a timed
    /// cycle animated, a zero-length cycle (`HIDDEN` to itself) not. The
    /// keyed tracks tell the times apart: a chained script is evaluated at
    /// its end before its chain takes over, a stop at length + 1, a loop and
    /// a timed cycle held at 0.
    #[test]
    fn a_settle_follows_the_chain_to_its_rest() {
        let mut object = test_object(vec![
            script("INIT", 0, Some("HIDDEN"), vec![colour_track(255)]),
            script("HIDDEN", 0, Some("HIDDEN"), vec![colour_track(0)]),
            // 80 at 0, 200 at its end.
            script(
                "PULSE",
                400,
                Some("PULSE"),
                vec![fade_track(80, &[(0, 0), (400, 120)])],
            ),
            // 0 at 0, 254 at 300 and 255 from 301: a key past the end tells
            // length + 1 from length.
            script(
                "FADE",
                300,
                None,
                vec![fade_track(0, &[(0, 0), (301, 255)])],
            ),
            // 0 at 0 and 200 at its end, then a slide with no colour track,
            // which only the end's alpha lets through the gate.
            script(
                "RISE",
                200,
                Some("SLIDE"),
                vec![fade_track(0, &[(0, 0), (200, 200)])],
            ),
            script("SLIDE", 0, None, vec![position_track(5.0, 6.0)]),
        ]);
        let id = feng_hash;
        let mut words = vec![0u32; 17];
        let init = object.script(SCRIPT_INIT).unwrap().clone();
        let settled = settle(&mut words, &object, &init);
        assert_eq!(settled.walk, [id("INIT"), id("HIDDEN"), id("HIDDEN")]);
        assert_eq!(
            (settled.script, settled.animated, words[3]),
            (id("HIDDEN"), false, 0)
        );
        let pulse = object.script(id("PULSE")).unwrap().clone();
        let settled = settle(&mut words, &object, &pulse);
        assert_eq!(
            (settled.script, settled.animated, words[3]),
            (id("PULSE"), true, 80),
            "a timed cycle held at its t = 0"
        );
        let fade = object.script(id("FADE")).unwrap().clone();
        let settled = settle(&mut words, &object, &fade);
        assert_eq!(
            (settled.animated, words[3]),
            (false, 255),
            "a stop holds length + 1"
        );
        let mut words = vec![0u32; 17];
        let rise = object.script(id("RISE")).unwrap().clone();
        let settled = settle(&mut words, &object, &rise);
        assert_eq!(settled.walk, [id("RISE"), id("SLIDE")]);
        assert_eq!(
            (words[3], float(&words, 7), float(&words, 8)),
            (200, 5.0, 6.0),
            "the chained script at its end, then its chain"
        );
        for (flags, what) in [(1, "a loop"), (2, "a ping-pong")] {
            object.scripts[3].flags = flags;
            let fade = object.scripts[3].clone();
            let settled = settle(&mut words, &object, &fade);
            assert_eq!(
                (settled.animated, words[3]),
                (true, 0),
                "{what} runs on, held at its t = 0"
            );
        }
    }

    /// `0x52C7C0` through [`Package::deliver`]: a `0x300` block runs only
    /// while the object's current script is its param (`0x52CB11`), a
    /// `0x301` block only while it is not (`0x52CB43`), and a block run to
    /// its `0x500` skips its else (`0x504490`). The check reads the script
    /// as the response has left it.
    #[test]
    fn a_response_runs_by_the_current_script() {
        let id = feng_hash;
        let (choose, unless) = (0x0000_1111, 0x0000_2222);
        let command = |which: u32, param: &str| Command {
            id: which,
            param: feng_hash(param),
            target: 0,
        };
        let mut object = test_object(
            ["A", "B", "C", "D"]
                .map(|name| script(name, 0, None, vec![colour_track(255)]))
                .to_vec(),
        );
        object.responses = vec![
            Response {
                message: choose,
                commands: vec![
                    command(COMMAND_IF_SCRIPT, "A"),
                    command(COMMAND_SET_SCRIPT, "B"),
                    command(COMMAND_ELSE, ""),
                    command(COMMAND_SET_SCRIPT, "C"),
                    command(COMMAND_END, ""),
                ],
            },
            Response {
                message: unless,
                commands: vec![
                    command(COMMAND_IF_NOT_SCRIPT, "A"),
                    command(COMMAND_SET_SCRIPT, "C"),
                    command(COMMAND_END, ""),
                    command(COMMAND_SET_SCRIPT, "D"),
                ],
            },
        ];
        let mut package = Package {
            objects: vec![object],
            ..Package::default()
        };
        package.targets.insert(choose, vec![1]);
        package.targets.insert(unless, vec![1]);
        let sets = |current: &str, message: u32| {
            let mut rests = vec![Rest {
                words: vec![0; 17],
                script: Some(id(current)),
                ..Rest::default()
            }];
            package.deliver(&mut rests, message);
            let sets = rests[0]
                .walks
                .iter()
                .map(|(sent, walk)| (*sent, walk[0]))
                .collect::<Vec<_>>();
            (sets, rests[0].script)
        };
        assert_eq!(
            sets("A", choose),
            (vec![(choose, id("B"))], Some(id("B"))),
            "0x300 on its script runs its block, and its else is skipped"
        );
        assert_eq!(
            sets("D", choose),
            (vec![(choose, id("C"))], Some(id("C"))),
            "0x300 on another runs its else"
        );
        assert_eq!(
            sets("A", unless),
            (vec![(unless, id("D"))], Some(id("D"))),
            "0x301 on its script skips its block"
        );
        assert_eq!(
            sets("B", unless),
            (vec![(unless, id("C")), (unless, id("D"))], Some(id("D"))),
            "0x301 on another runs it"
        );
    }

    /// `0x504490`: a block's skip lands on its else or its end, nested
    /// blocks counted.
    #[test]
    fn a_response_block_skips_to_its_else_or_end() {
        let command = |id: u32| Command {
            id,
            ..Command::default()
        };
        let commands = [
            command(COMMAND_IF_NOT_SCRIPT),
            command(COMMAND_IF_SCRIPT),
            command(COMMAND_SET_SCRIPT),
            command(COMMAND_END),
            command(COMMAND_ELSE),
            command(COMMAND_SET_SCRIPT),
            command(COMMAND_END),
            command(COMMAND_SET_SCRIPT),
        ];
        assert_eq!(
            skip_block(&commands, 0),
            4,
            "to its else, past the inner block"
        );
        assert_eq!(skip_block(&commands, 4), 6, "from its else to its end");
        assert_eq!(skip_block(&commands, 1), 3);
        assert_eq!(skip_block(&commands, 7), commands.len(), "none: all of it");
    }

    /// The load reads each script's flags, chain and events, and the
    /// package its routing (`Targ`): the stats page's backing's `Init`
    /// chains to `HIDE` (`0x16A259`), `TIME_MASTER`'s `HIDDEN` to itself,
    /// and its open message reaches the backing, which fades in on it.
    #[test]
    fn the_init_chain_is_read() {
        let Some(stats) = package("GLOBAL/InGameRace.bun", "UI_PostRaceStats.fng") else {
            return;
        };
        let backing = &stats.objects[stats.named("SCROLLBAR_BACKING")[0]];
        assert_eq!(backing.guid, 0x000E_1DAA);
        let init = backing.script(SCRIPT_INIT).expect("Init");
        assert_eq!((init.length, init.chain), (0, Some(0x0016_A259)));
        assert_eq!(feng_hash("HIDE"), 0x0016_A259);
        let time = &stats.objects[stats.named("TIME_MASTER")[0]];
        let hidden = feng_hash("HIDDEN");
        assert_eq!(time.script(SCRIPT_INIT).unwrap().chain, Some(hidden));
        assert_eq!(time.script(hidden).unwrap().chain, Some(hidden));
        // The Event Handler's CALL broadcasts the open at 0 ms, target 0.
        let call = feng_hash("CALL");
        let open = Event {
            message: 0xBDFD_2DF9,
            target: TARGET_ALL,
            time: 0,
        };
        let sends = stats
            .objects
            .iter()
            .filter_map(|object| object.script(call))
            .any(|script| script.events.contains(&open));
        assert!(sends, "CALL's open broadcast");
        let targets = &stats.targets[&0xBDFD_2DF9];
        assert!(targets.contains(&0x000E_1DAA) && targets.contains(&0x000E_1DAB));
        let response = backing
            .responses
            .iter()
            .find(|response| response.message == 0xBDFD_2DF9)
            .expect("the backing's open response");
        assert_eq!(response.commands.len(), 1);
        assert_eq!(
            (response.commands[0].id, response.commands[0].param),
            (COMMAND_SET_SCRIPT, feng_hash("FADEIN"))
        );
    }

    /// Race Stats at rest as on the PC (FENG_INIT 3): the open broadcast's
    /// FADEIN brings the backing from its chained `HIDE` back to alpha 100,
    /// and the four masters rest at alpha 0 where their `Init` put them,
    /// which is what the page's code reads (`0x4F3CA0`, `0x51FF80`).
    #[test]
    fn the_stats_page_rests_as_the_pc() {
        let Some(stats) = package("GLOBAL/InGameRace.bun", "UI_PostRaceStats.fng") else {
            return;
        };
        let rests = stats.settle_init();
        assert_eq!(stats.open_messages(&rests), [(0, 0xBDFD_2DF9)]);
        let backing = stats.named("SCROLLBAR_BACKING")[0];
        assert_eq!(rests[backing].words[3], 0, "Init's chain hides it");
        let object = &stats.objects[backing];
        assert_eq!(object.init_words[3], 100);
        assert_eq!(object.rest_words[3], 100, "the open's FADEIN shows it");
        assert_eq!(object.rest_words[4..17], object.init_words[4..17]);
        for name in [
            "TITLE_MASTER",
            "DATA_MASTER",
            "TIME_MASTER",
            "POSITION_MASTER",
        ] {
            let object = &stats.objects[stats.named(name)[0]];
            assert_eq!(object.rest_words[3], 0, "{name} hidden");
            assert_eq!(
                object.rest_words[4..17],
                object.init_words[4..17],
                "{name} in place"
            );
            assert_eq!(object.rest_matrix, object.init_matrix, "{name}");
        }
    }

    /// The results page's "Next" (`0x0019DE3E`) is not hidden by its
    /// `Init` chain: its `HIDE` keeps alpha 255. The PC hides it by its flag
    /// `0x40` (`0x51C860`), which the rest does not apply; the reward
    /// page's has no chain and the flag. The results page opens at 320 ms.
    #[test]
    fn the_results_next_is_the_flag_not_the_chain() {
        for name in ["UI_PostRaceResults.fng", "UI_PostRaceReward.fng"] {
            let Some(page) = package("GLOBAL/InGameRace.bun", name) else {
                return;
            };
            let next = page
                .objects
                .iter()
                .position(|object| object.hash == 0x0019_DE3E)
                .expect("Next");
            let object = &page.objects[next];
            let rests = page.settle_init();
            assert_eq!(object.rest_words[3], 255, "{name}");
            assert_ne!(object.flags & 0x40, 0, "{name}: the flag hides it");
            if name == "UI_PostRaceResults.fng" {
                assert_eq!(object.guid, 0x000D_EB62);
                assert_eq!(
                    rests[next].walks[0].1,
                    [SCRIPT_INIT, feng_hash("HIDE")],
                    "Init chains to HIDE"
                );
                assert_eq!(rests[next].words[3], 255, "HIDE keeps it");
                assert_eq!(page.open_messages(&rests), [(320, 0xBDFD_2DF9)]);
            } else {
                assert_eq!(rests[next].walks[0].1, [SCRIPT_INIT], "no chain");
            }
        }
    }

    /// What a screen's quads hold of `name`: its quads, and whether any is
    /// seen (alpha above 0).
    fn seen(package: &Package, drawn: &[Quad], name: &str) -> (usize, bool) {
        let indices = package.named(name);
        let of = drawn
            .iter()
            .filter(|quad| indices.contains(&quad.object))
            .collect::<Vec<_>>();
        (
            of.len(),
            of.iter()
                .any(|quad| quad.colours.iter().any(|colour| colour[3] > 0)),
        )
    }

    /// Race Stats with no changes at all: the four templates and nothing
    /// under them drawn (their `Init` chains to `HIDDEN`), the backing at
    /// the open's alpha 100 (FENG_INIT 3).
    #[test]
    fn the_stats_page_draws_no_masters() {
        let (Some(stats), Some((fonts, strings))) = (
            package("GLOBAL/InGameRace.bun", "UI_PostRaceStats.fng"),
            rest_check::fonts_and_strings(),
        ) else {
            return;
        };
        let drawn = quads(&stats, &Changes::default(), &fonts, &strings);
        for name in [
            "TITLE_MASTER",
            "DATA_MASTER",
            "TIME_MASTER",
            "POSITION_MASTER",
        ] {
            assert_eq!(seen(&stats, &drawn, name), (0, false), "{name}");
        }
        let backing = stats.named("SCROLLBAR_BACKING")[0];
        let quad = drawn
            .iter()
            .find(|quad| quad.object == backing)
            .expect("the backing drawn");
        assert_eq!(quad.colours[0][3], 100);
    }

    /// The option lists keep their scrollbar's backing whether the rows fit
    /// or not (`0x4D93C0`, `0x4EF3F0`: `0x552780` lists that fade it in on
    /// open and never hide it); the tab and the arrows only when the list
    /// scrolls (`0x552A42`, `0x538080`). The focused row's value arrows
    /// draw by their `HIGHLIGHT` from the `HIDE` their `Init` chains to.
    #[test]
    fn the_option_lists_keep_their_backing() {
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        for (bundle_name, name) in [
            ("GLOBAL/InGameCommon.bun", "UI_PauseOptions.fng"),
            ("FRONTEND/FrontB.lzc", "UI_QRModeOptions.fng"),
        ] {
            let Some(list) = package(bundle_name, name) else {
                return;
            };
            for count in [5, 9] {
                let rows = (0..count)
                    .map(|k| ListRow {
                        name: format!("Row {k}"),
                        value: "On".to_string(),
                        arrows: true,
                        slider: None,
                        ours: false,
                        greyed: false,
                        value_colour: None,
                        skip: false,
                    })
                    .collect::<Vec<_>>();
                // `HIGHLIGHT` blinks the focused row from alpha 0: 600 ms
                // in it is lit.
                let changes = options_list(&list, &fonts, &rows, 1, 0, None, None, 600.0);
                let drawn = quads(&list, &changes, &fonts, &strings);
                let scrolls = count > list::VISIBLE;
                assert!(
                    seen(&list, &drawn, "SCROLLBAR_BACKING").1,
                    "{name} {count}: the backing"
                );
                assert_eq!(
                    seen(&list, &drawn, "ScrollBar_Handle").1,
                    scrolls,
                    "{name} {count}: the tab"
                );
                for arrow in ["SCROLLBAR_ARROW_1", "SCROLLBAR_ARROW_2"] {
                    assert_eq!(
                        seen(&list, &drawn, arrow).1,
                        scrolls,
                        "{name} {count}: {arrow}"
                    );
                }
                for arrow in ["LEFT_ARROW_2", "RIGHT_ARROW_2"] {
                    assert!(seen(&list, &drawn, arrow).1, "{name} {count}: {arrow}");
                }
                for arrow in ["LEFT_ARROW_1", "RIGHT_ARROW_3"] {
                    assert!(!seen(&list, &drawn, arrow).1, "{name} {count}: {arrow}");
                }
                for master in ["TITLE_MASTER", "DATA_MASTER"] {
                    assert_eq!(seen(&list, &drawn, master).0, 0, "{name}: {master}");
                }
                for n in 1..=count.min(list::VISIBLE) {
                    let row = format!("OPTION_NAME_{n}");
                    assert!(seen(&list, &drawn, &row).1, "{name} {count}: {row}");
                }
            }
        }
    }

    /// `bank_line` shows the bank on every screen whose `PLAYER_CASH` rests
    /// hidden (`Init` chains to `HIDE`): by its `FADE_IN` at its end, at
    /// alpha 255, with the template's text replaced.
    #[test]
    fn the_bank_shows_where_its_line_rests_hidden() {
        let (Some(front), Some((fonts, strings))) = (
            rest_check::bundle("FRONTEND/FrontB.lzc"),
            rest_check::fonts_and_strings(),
        ) else {
            return;
        };
        let mut checked = 0;
        for (name, body) in packages(&front) {
            let package = Package::parse(&body);
            let Some(&cash) = package.named("PLAYER_CASH").first() else {
                continue;
            };
            let object = &package.objects[cash];
            if object.rest_words[3] != 0 || object.kind != kind::STRING {
                continue;
            }
            // A line under a group that rests hidden too (the memory card's
            // `MC_List`) is not one a shop shows.
            let mut above = object.parent;
            let mut group_hidden = false;
            while let Some(guid) = above {
                let Some(parent) = package.objects.iter().find(|o| o.guid == guid) else {
                    break;
                };
                group_hidden |= parent.rest_words[3] == 0;
                above = parent.parent;
            }
            if group_hidden {
                continue;
            }
            let fade_in = object.script(feng_hash("FADE_IN")).expect(&name);
            assert_eq!(fade_in.length as f32, BANK_FADE_IN_MS, "{name}");
            let mut changes = Changes::default();
            bank_line(&mut changes, 12_345);
            let drawn = quads(&package, &changes, &fonts, &strings);
            let glyphs = drawn
                .iter()
                .filter(|quad| quad.object == cash)
                .collect::<Vec<_>>();
            assert_eq!(glyphs.len(), "12,345".len(), "{name}");
            // 255 through its groups at `(a b + 128) >> 8`.
            assert!(
                glyphs.iter().all(|quad| quad.colours[0][3] >= 250),
                "{name} {:?}",
                glyphs[0].colours[0]
            );
            checked += 1;
        }
        assert!(checked >= 20, "{checked} screens");
    }

    /// The selected row's padlock (`0x51DF00`): `SHOW` on a locked row,
    /// nothing on an open one, on every shop screen with a `LOCK_MASTER`.
    #[test]
    fn the_padlock_shows_on_a_locked_row() {
        let (Some(front), Some((fonts, strings))) = (
            rest_check::bundle("FRONTEND/FrontB.lzc"),
            rest_check::fonts_and_strings(),
        ) else {
            return;
        };
        let mut checked = 0;
        for (name, body) in packages(&front) {
            let package = Package::parse(&body);
            if package.named("LOCK_MASTER").is_empty() {
                continue;
            }
            for locked in [true, false] {
                let mut changes = Changes::default();
                padlock(&mut changes, locked);
                let drawn = quads(&package, &changes, &fonts, &strings);
                let (count, visible) = seen(&package, &drawn, "LOCK_MASTER");
                assert_eq!(visible, locked, "{name} locked {locked}");
                assert_eq!(count > 0, locked, "{name} locked {locked}");
            }
            checked += 1;
        }
        assert!(checked >= 12, "{checked} screens");
    }

    /// The paint screen's grid (`paint_group`, `0xDB285767`): open, its
    /// `FadeIn` held at its end shows the swatches in their colours; while
    /// an area is chosen, as its `Init` leaves it, nothing of it; under a
    /// dialog its `Dim` (`0x53BD20`) hides it again.
    #[test]
    fn the_paint_grid_opens_by_its_fade_in() {
        let (Some(paint), Some((fonts, strings))) = (
            package("FRONTEND/FrontB.lzc", "UI_Paint.fng"),
            rest_check::fonts_and_strings(),
        ) else {
            return;
        };
        let grid = paint
            .objects
            .iter()
            .position(|object| object.hash == paint_screen::GRID)
            .expect("paint_group");
        assert_eq!(paint.objects[grid].rest_words[3], 0, "Init chains to HIDE");
        let fade_in = paint.objects[grid].script(feng_hash("FADEIN")).unwrap();
        assert_eq!(fade_in.length as f32, paint_screen::GRID_FADE_IN_MS);
        let view = |focused: bool, dimmed: bool| PaintScreen {
            types: vec![IconRow::default(); 3],
            swatches: vec![[200, 10, 10]; 24],
            selected: 2,
            focused,
            dimmed,
            ..PaintScreen::default()
        };
        for (focused, dimmed, shown) in [
            (true, false, true),
            (false, false, false),
            (true, true, false),
        ] {
            let changes = paint_screen(&paint, &view(focused, dimmed), 0.0);
            // A tap reaches the grid alone once it has the cursor, the
            // types' icons alone before.
            let rows = touch_layout::take(&paint);
            assert!(
                matches!(
                    (focused, rows.as_slice()),
                    (true, [touch_layout::Rows::Grid { .. }])
                        | (false, [touch_layout::Rows::Icons { .. }])
                ),
                "focused {focused}: {rows:?}"
            );
            let drawn = quads(&paint, &changes, &fonts, &strings);
            let swatch = paint.named("PAINT_SWATCH_1")[0];
            let quad = drawn.iter().find(|quad| quad.object == swatch);
            assert_eq!(quad.is_some(), shown, "focused {focused} dimmed {dimmed}");
            if let Some(quad) = quad {
                // Through the grid's groups at `(a b + 128) >> 8`.
                assert_eq!(quad.colours[0], [198, 10, 10, 252]);
            }
            assert_eq!(
                seen(&paint, &drawn, "PAINT_SWATCH_24").1,
                shown,
                "focused {focused} dimmed {dimmed}"
            );
            assert!(!seen(&paint, &drawn, "PAINT_SWATCH_25").1);
        }
    }

    /// No object the rest hides draws by a texture whose blend ignores the
    /// vertex alpha (pack bytes 5 and 6, `DESTALPHA` on the source colour):
    /// so leaving out what rests at alpha 0 draws the same picture.
    #[test]
    fn what_the_rest_hides_draws_nothing_at_alpha_0() {
        let mut packs = Vec::new();
        for name in [
            "GLOBAL/InGameCommon.bun",
            "GLOBAL/InGameFreeRoam.bun",
            "GLOBAL/GLOBALB.BUN",
            "GLOBAL/GLOBALA.BUN",
            "FRONTEND/FrontB.lzc",
            "GLOBAL/InGameRace.bun",
            "GLOBAL/InGameDrag.bun",
            "GLOBAL/InGameDrift.bun",
            "GLOBAL/InGamePerformanceTuning.bun",
        ] {
            let Some(bytes) = rest_check::bundle(name) else {
                return;
            };
            packs.extend(texture_packs(&bytes));
        }
        let mut blends = HashMap::<u32, u8>::new();
        let mut checked = 0;
        for name in [
            "FRONTEND/FrontB.lzc",
            "GLOBAL/InGameCommon.bun",
            "GLOBAL/InGameFreeRoam.bun",
            "GLOBAL/InGameRace.bun",
            "GLOBAL/InGameDrift.bun",
            "GLOBAL/InGameDrag.bun",
            "GLOBAL/GLOBALB.BUN",
            "GLOBAL/InGamePerformanceTuning.bun",
        ] {
            let Some(bytes) = rest_check::bundle(name) else {
                return;
            };
            for (package_name, body) in packages(&bytes) {
                let package = Package::parse(&body);
                fn under(package: &Package, index: usize, hidden: bool, out: &mut Vec<usize>) {
                    let object = &package.objects[index];
                    if object.flags & FLAG_INVISIBLE != 0 {
                        return;
                    }
                    let hidden = hidden || object.rest_words[3] == 0;
                    if hidden {
                        out.push(index);
                    }
                    for &child in &object.children {
                        under(package, child, hidden, out);
                    }
                }
                let mut hidden = Vec::new();
                for &root in &package.roots {
                    under(&package, root, false, &mut hidden);
                }
                for index in hidden {
                    let object = &package.objects[index];
                    let Some(hash) = object
                        .resource
                        .and_then(|r| package.resources.get(r))
                        .and_then(Resource::texture_hash)
                    else {
                        continue;
                    };
                    let blend = *blends
                        .entry(hash)
                        .or_insert_with(|| pack_texture(&packs, hash).map_or(0, |t| t.blend));
                    assert!(
                        !matches!(blend, 5 | 6),
                        "{package_name} {:08X} blend {blend}",
                        object.hash
                    );
                    checked += 1;
                }
            }
        }
        assert!(checked > 1000, "{checked}");
    }

    /// [`PackIndex`] finds what [`pack_texture`] finds, in the front end's
    /// packs: every hash of them, a hash in two packs among them, and one
    /// in none.
    #[test]
    fn the_pack_index_finds_what_each_lookup_finds() {
        let mut packs = Vec::new();
        for name in [
            "GLOBAL/GLOBALB.BUN",
            "GLOBAL/GLOBALA.BUN",
            "GLOBAL/InGameFreeRoam.bun",
            "FRONTEND/FrontB.lzc",
            "GLOBAL/InGameRace.bun",
            "GLOBAL/InGameCommon.bun",
        ] {
            let Some(bytes) = rest_check::bundle(name) else {
                return;
            };
            packs.extend(texture_packs(&bytes));
        }
        let index = PackIndex::new(&packs);
        let mut hashes = Vec::new();
        for bytes in &packs {
            let Ok(tpk) = crate::world_tpk::parse_world_tpk(bytes) else {
                continue;
            };
            hashes.extend(tpk.entries.iter().map(|entry| entry.hash));
        }
        let all = hashes.len();
        hashes.sort_unstable();
        hashes.dedup();
        assert!(hashes.len() < all, "no hash in two packs");
        assert!(hashes.len() > 800, "{}", hashes.len());
        hashes.push(0x1234_5678);
        let shape = |texture: Option<Texture>| {
            texture.map(|t| (t.width, t.height, t.blend, t.alpha_test, t.rgba))
        };
        for &hash in hashes.iter().step_by(3).chain(hashes.last()) {
            assert!(
                shape(index.texture(&packs, hash)) == shape(pack_texture(&packs, hash)),
                "{hash:08X}"
            );
        }
        assert!(index.texture(&packs, 0x1234_5678).is_none());
    }

    /// Before and after the screens drew the rest, on the screens this
    /// module builds: every object drawn differently is one the rest moves
    /// or hides as the PC's (FENG_INIT 4) and the code does not show, or
    /// one of the shows the code now runs (the bank's `FADE_IN`, the
    /// padlock's `SHOW`, the paint grid's `FadeIn`). The parts browsers'
    /// side column `#4A1316E9` rests hidden until a list's `ASSLESS`
    /// ([`SideColumn::SHOW`]) shows it; at the categories, as the screen
    /// opens, the code still fills its name and price under it.
    #[test]
    fn the_screens_draw_the_rest() {
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let fixes = [
            feng_hash("PLAYER_CASH"),
            feng_hash("LOCK_MASTER"),
            paint_screen::GRID,
        ];
        let side_column = [0x4A13_16E9];
        let icon_rows = (0..6)
            .map(|k| IconRow {
                icon: feng_hash("UI_ICON_DEBUG"),
                label: format!("Row {k}"),
            })
            .collect::<Vec<_>>();
        let list_rows = (0..9)
            .map(|k| ListRow {
                name: format!("Row {k}"),
                value: "1.00".to_string(),
                arrows: true,
                slider: (k % 2 == 0).then_some(0.5),
                ours: false,
                greyed: k == 4,
                value_colour: None,
                skip: false,
            })
            .collect::<Vec<_>>();
        type Build = Box<dyn Fn(&Package) -> Changes>;
        let mut screens: Vec<(&str, &str, Build)> = Vec::new();
        for name in ["UI_pause.fng", "UI_PauseOptionsMain.fng"] {
            let rows = icon_rows.clone();
            screens.push((
                "GLOBAL/InGameCommon.bun",
                name,
                Box::new(move |package| icon_screen(package, &rows, 1, 0.0, Some("Pause"), 0.0)),
            ));
        }
        for name in [
            "UI_ChoosePerformanceCategory.fng",
            "UI_ChoosePaintCategory.fng",
            "UI_DecalMain.fng",
            "UI_ICEMAIN.fng",
            "UI_ChooseVinylLayer.fng",
            "UI_ChooseRimBrand.fng",
            "UI_CareerCrib.fng",
            "UI_CribRewardOptionsMain.fng",
        ] {
            let rows = icon_rows.clone();
            screens.push((
                "FRONTEND/FrontB.lzc",
                name,
                Box::new(move |package| {
                    let mut changes = icon_screen(package, &rows, 1, 0.0, None, 0.0);
                    padlock(&mut changes, true);
                    bank_line(&mut changes, 1_000);
                    changes
                }),
            ));
        }
        for name in ["UI_PostRaceStats.fng", "UI_postrace.fng"] {
            screens.push((
                "GLOBAL/InGameRace.bun",
                name,
                Box::new(|_| Changes::default()),
            ));
        }
        for (bundle_name, name) in [
            ("GLOBAL/InGameCommon.bun", "UI_PauseOptions.fng"),
            ("FRONTEND/FrontB.lzc", "UI_QRModeOptions.fng"),
            ("FRONTEND/FrontB.lzc", "UI_Options_PC_Controller.fng"),
        ] {
            let rows = list_rows.clone();
            let fonts = fonts.clone();
            screens.push((
                bundle_name,
                name,
                Box::new(move |package| {
                    options_list(package, &fonts, &rows, 1, 0, Some("Options"), None, 0.0)
                }),
            ));
        }
        {
            let rows = icon_rows.clone();
            screens.push((
                "FRONTEND/FrontB.lzc",
                "UI_ChoosePerformancePackage.fng",
                Box::new(move |package| {
                    let parts = (0..3)
                        .map(|k| PackagePart {
                            name: format!("Part {k}"),
                            price: (k != 1).then_some(500),
                            installed: k == 1,
                            owned: false,
                        })
                        .collect::<Vec<_>>();
                    let mut changes = package_screen(
                        package,
                        &PackageScreen {
                            header: Some("Packages".to_string()),
                            rows: rows.clone(),
                            selected: 1,
                            contents: Some(parts),
                            bars: [(0.3, 0.5); 3],
                            ..PackageScreen::default()
                        },
                        0.0,
                    );
                    padlock(&mut changes, true);
                    bank_line(&mut changes, 1_000);
                    changes
                }),
            ));
        }
        {
            let rows = list_rows.clone();
            let fonts = fonts.clone();
            screens.push((
                "FRONTEND/FrontB.lzc",
                "UI_BuyPerformanceParts.fng",
                Box::new(move |package| {
                    parts_screen(
                        package,
                        &fonts,
                        &rows,
                        &[true, false, true],
                        1,
                        0,
                        [(0.3, 0.5), (0.4, 0.2)],
                        ["100", "200"],
                        0.0,
                    )
                }),
            ));
        }
        {
            let rows = icon_rows.clone();
            screens.push((
                "FRONTEND/FrontB.lzc",
                "UI_Paint.fng",
                Box::new(move |package| {
                    let mut changes = paint_screen(
                        package,
                        &PaintScreen {
                            types: rows.clone(),
                            selected_type: 1,
                            swatches: vec![[200, 10, 10]; 24],
                            selected: 2,
                            focused: true,
                            ..PaintScreen::default()
                        },
                        0.0,
                    );
                    padlock(&mut changes, true);
                    bank_line(&mut changes, 1_000);
                    changes
                }),
            ));
        }
        // The rims' and spinners' browsers as the runtime fills them: the
        // styles' row, the sizes' column shown, the name and price.
        for name in ["UI_Rims_Browser.fng", "UI_ChooseSpinner.fng"] {
            let rows = icon_rows.clone();
            screens.push((
                "FRONTEND/FrontB.lzc",
                name,
                Box::new(move |package| {
                    let mut changes = icon_screen(package, &rows, 1, 0.0, None, 0.0);
                    let mut side = SideColumn::default();
                    side.step(package, true, 16.0);
                    side.step(package, true, 300.0);
                    side.changes(&mut changes, package);
                    mini_column(&mut changes, package, 5, 2, column::target(2, 16.0));
                    changes.object("U2_MINI_ICON_HIGHLIGHT").script =
                        Some((feng_hash("ANIMATE"), 300.0));
                    changes.by_hash.entry(browser::PART_NAME).or_default().text =
                        Some("Rim 17\"".to_string());
                    changes.by_hash.entry(browser::PART_PRICE).or_default().text =
                        Some("500".to_string());
                    bank_line(&mut changes, 1_000);
                    changes
                }),
            ));
        }
        for name in ["UI_GenericParts_Browser.fng"] {
            for parts in [None, Some((12, 3, column::target(3, 16.0)))] {
                let rows = icon_rows.clone();
                screens.push((
                    "FRONTEND/FrontB.lzc",
                    name,
                    Box::new(move |package| {
                        // The categories as the screen opens; a list with
                        // its column shown.
                        let mut column = SideColumn::default();
                        column.step(package, parts.is_some(), 16.0);
                        column.step(package, parts.is_some(), 300.0);
                        let mut changes = parts_browser(
                            package,
                            &PartsBrowser {
                                header: "Parts".to_string(),
                                categories: rows.clone(),
                                category: 1,
                                parts,
                                name: "Part".to_string(),
                                price: "500".to_string(),
                                total: "1,000".to_string(),
                                column,
                                ..PartsBrowser::default()
                            },
                            300.0,
                        );
                        bank_line(&mut changes, 1_000);
                        changes
                    }),
                ));
            }
        }
        {
            let fonts = fonts.clone();
            screens.push((
                "FRONTEND/FrontB.lzc",
                "UI_PerformanceBrandSelect.fng",
                Box::new(move |package| {
                    let rows = (0..3)
                        .map(|k| BrandScreenRow {
                            name: format!("Row {k}"),
                            brand: "Brand".to_string(),
                            icon: feng_hash("UI_ICON_DEBUG"),
                            arrows: true,
                        })
                        .collect::<Vec<_>>();
                    brand_screen(package, &fonts, &rows, 1, 0.0)
                }),
            ));
        }
        screens.push((
            "GLOBAL/GLOBALB.BUN",
            "UI_InGame_WorldMap.fng",
            Box::new(|package| {
                world_map_screen(
                    package,
                    &WorldMapScreen {
                        map_texture: feng_hash("TRACKMAP4000"),
                        uv: [0.2, 0.2, 0.6, 0.6],
                        legend: vec![
                            LegendLine {
                                icon: feng_hash("UI_ICON_DEBUG"),
                                tint: [200, 200, 200],
                                label: "Circuit".to_string(),
                                sponsor: true,
                                hidden: false,
                                faded: false,
                            };
                            3
                        ],
                        selected_row: Some(1),
                        rings: [10.0, 10.0],
                        region: Some("City Core".to_string()),
                        triggers: ["L".to_string(), "R".to_string()],
                        buttons: ["GPS", "", "Back", "Sticks", ""].map(str::to_string),
                        keys: [0; 5],
                        row_key: 0,
                    },
                    0.0,
                )
            }),
        ));
        let mut failures = Vec::new();
        let mut checked = 0;
        for (bundle_name, name, build) in &screens {
            let Some(package) = package(bundle_name, name) else {
                continue;
            };
            let changes = build(&package);
            let fixes = if name.contains("Browser") || name.contains("Spinner") {
                fixes
                    .iter()
                    .chain(&side_column)
                    .copied()
                    .collect::<Vec<_>>()
            } else {
                fixes.to_vec()
            };
            failures.extend(rest_check::unexplained(
                &package, &changes, &fonts, &strings, &fixes,
            ));
            // No template draws: the in-game ones rest hidden by their
            // `Init`, the front end's are hidden by their row's code.
            let drawn = quads(&package, &changes, &fonts, &strings);
            for master in [
                "OPTION_MASTER",
                "TITLE_MASTER",
                "DATA_MASTER",
                "CATEGORY_MASTER",
                "MINI_MASTER",
                "TIME_MASTER",
                "POSITION_MASTER",
            ] {
                if seen(&package, &drawn, master).0 > 0 {
                    failures.push(format!("{name}: {master} drawn"));
                }
            }
            checked += 1;
        }
        assert_eq!(checked, screens.len());
        assert!(failures.is_empty(), "{failures:#?}");
        // The check sees a show the code meant and the rest undid: the bank
        // line without its `FADE_IN`.
        let shop = package("FRONTEND/FrontB.lzc", "UI_ChoosePaintCategory.fng").unwrap();
        let mut changes = Changes::default();
        bank_line(&mut changes, 1_000);
        changes.object("PLAYER_CASH").script = None;
        let flagged = rest_check::unexplained(&shop, &changes, &fonts, &strings, &[]);
        assert_eq!(flagged.len(), 1, "{flagged:#?}");
        assert!(flagged[0].ends_with("shown by the code"), "{flagged:#?}");
    }

    /// The parts, rims and spinner browsers' side column (`SideColumn`):
    /// both messages reach the box `#4A1316E9` and its bar `#884FBA76`;
    /// hidden as the screen opens, `ASSLESS` into a list fades the box,
    /// its part name and the bar in over 100 ms (the spinners' at once),
    /// `ASS` back out fades them away, and an install out of the list
    /// (`MENUFADE`) leaves them standing until the next `ASS`; another
    /// screen starts from its own rest.
    #[test]
    fn the_side_column_follows_its_two_messages() {
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        const BOX: u32 = 0x4A13_16E9;
        const BAR: u32 = 0x884F_BA76;
        let mut checked = 0;
        for name in [
            "UI_GenericParts_Browser.fng",
            "UI_Rims_Browser.fng",
            "UI_ChooseSpinner.fng",
        ] {
            let Some(package) = rest_check::package("FRONTEND/FrontB.lzc", name) else {
                continue;
            };
            let guid = |hash: u32| {
                package
                    .objects
                    .iter()
                    .find(|object| object.hash == hash)
                    .map(|object| object.guid)
                    .unwrap()
            };
            // The six the first tick hides (`0x567590..0x56760A`): the box,
            // the bar, its arrows and handle and the icons' backing.
            for message in [SideColumn::SHOW, SideColumn::HIDE] {
                let targets = &package.targets[&message];
                for object in [BOX, BAR, 0x640F_0F22, 0x640F_0F23, 0xF31E_8ED3, 0xD82B_4A08] {
                    assert!(
                        targets.contains(&guid(object)),
                        "{name} {message:08X} {object:08X}"
                    );
                }
            }
            let at = |hash: u32| {
                package
                    .objects
                    .iter()
                    .position(|object| object.hash == hash)
                    .unwrap()
            };
            let (box_at, bar_at, name_at) = (at(BOX), at(BAR), at(browser::PART_NAME));
            assert!(package.objects[box_at].children.contains(&name_at));
            // The box's subtree, the part's name and the bar, at their
            // brightest.
            let lit = |column: &SideColumn| {
                let mut changes = Changes::default();
                column.changes(&mut changes, &package);
                changes.by_hash.entry(browser::PART_NAME).or_default().text =
                    Some("Part".to_string());
                let drawn = quads(&package, &changes, &fonts, &strings);
                let alpha = |object: usize| {
                    drawn
                        .iter()
                        .filter(|quad| quad.object == object)
                        .map(|quad| quad.colours[0][3])
                        .max()
                        .unwrap_or(0)
                };
                [alpha(name_at), alpha(bar_at)]
            };
            let mut column = SideColumn::default();
            column.step(&package, false, 16.0);
            column.step(&package, false, 500.0);
            assert_eq!(lit(&column), [0, 0], "{name} as it opens");
            column.step(&package, true, 16.0);
            assert_eq!(column.last, Some((SideColumn::SHOW, 0.0)));
            column.step(&package, true, 50.0);
            let half = lit(&column);
            column.step(&package, true, 50.0);
            let full = lit(&column);
            // The spinners' two scripts are 0 ms long, their one key at
            // 100 ms: the column comes and goes at once.
            let fades = name != "UI_ChooseSpinner.fng";
            if fades {
                assert!(
                    half[0] > 0 && half[0] < full[0],
                    "{name} fading in {half:?}"
                );
                assert!(
                    half[1] > 0 && half[1] < full[1],
                    "{name} fading in {half:?}"
                );
            } else {
                assert_eq!(half, full, "{name} at once");
            }
            // Its 200, through the screen's 255 (`(a * 255 + 128) >> 8`).
            assert_eq!(full[1], 199, "{name}: the bar's ASSLESS ends at its 200");
            column.step(&package, true, 5_000.0);
            assert_eq!(lit(&column), full, "{name} held");
            assert_eq!(column.last, Some((SideColumn::SHOW, 5_100.0)), "no rerun");
            column.step(&package, false, 16.0);
            assert_eq!(column.last, Some((SideColumn::HIDE, 0.0)));
            column.step(&package, false, 50.0);
            let half = lit(&column);
            if fades {
                assert!(
                    half[0] > 0 && half[0] < full[0],
                    "{name} fading out {half:?}"
                );
            } else {
                assert_eq!(half, [0, 0], "{name} at once");
            }
            column.step(&package, false, 50.0);
            assert_eq!(lit(&column), [0, 0], "{name} gone");
            column.step(&package, true, 16.0);
            column.step(&package, true, 200.0);
            column.install();
            column.step(&package, false, 16.0);
            assert_eq!(
                column.last.map(|last| last.0),
                Some(SideColumn::SHOW),
                "MENUFADE"
            );
            column.step(&package, false, 500.0);
            assert_eq!(lit(&column), full, "{name} kept after an install");
            column.step(&package, true, 16.0);
            column.step(&package, false, 16.0);
            column.step(&package, false, 100.0);
            assert_eq!(lit(&column), [0, 0], "{name}: the next back hides it");
            checked += 1;
        }
        assert!(checked == 0 || checked == 3, "{checked}");
        // From the Specialties' rows straight into the spinners and back:
        // each screen starts from its own rest, the spinners' sizes with
        // their `ASSLESS`, the rows with nothing run (no `ASS` flash).
        if let (Some(parts), Some(spinners)) = (
            rest_check::package("FRONTEND/FrontB.lzc", "UI_GenericParts_Browser.fng"),
            rest_check::package("FRONTEND/FrontB.lzc", "UI_ChooseSpinner.fng"),
        ) {
            let mut column = SideColumn::default();
            column.step(&parts, false, 16.0);
            column.step(&spinners, true, 16.0);
            assert_eq!(column.last, Some((SideColumn::SHOW, 0.0)));
            column.step(&spinners, true, 16.0);
            column.step(&parts, false, 16.0);
            assert_eq!(column.last, None);
        }
    }

    /// The parts browser as the runtime fills it, on all of the side
    /// column's six objects (the box, through its highlight, the bar's
    /// backing, handle and arrows and the icons' backing) and its part's
    /// name: none as the screen opens at the categories; all once a list's
    /// `ASSLESS` has run; out of the list all fading together with `ASS`,
    /// then gone; and after an install out of the list (`MENUFADE`) all
    /// kept at the categories.
    #[test]
    fn the_parts_browser_draws_its_column_in_a_list() {
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let Some(package) =
            rest_check::package("FRONTEND/FrontB.lzc", "UI_GenericParts_Browser.fng")
        else {
            return;
        };
        const COLUMN: [&str; 6] = [
            "U2_MINI_ICON_HIGHLIGHT",
            "U2_MINI_ICON_BACKING",
            "SideScrollBar_Backing",
            "SideScrollBar_Handle",
            "SideScrollBar_Arrow_1",
            "SideScrollBar_Arrow_2",
        ];
        let rows = (0..4)
            .map(|k| IconRow {
                icon: feng_hash("UI_ICON_DEBUG"),
                label: format!("Row {k}"),
            })
            .collect::<Vec<_>>();
        let part_name = package
            .objects
            .iter()
            .position(|object| object.hash == browser::PART_NAME)
            .unwrap();
        let list = Some((6, 2, column::target(2, 16.0)));
        // The part's name and the six, each lit or not.
        let lit = |parts: Option<(usize, usize, f32)>, column: SideColumn| {
            let changes = parts_browser(
                &package,
                &PartsBrowser {
                    header: "Parts".to_string(),
                    categories: rows.clone(),
                    category: 1,
                    parts,
                    name: "Part".to_string(),
                    price: "500".to_string(),
                    total: "500".to_string(),
                    column,
                    ..PartsBrowser::default()
                },
                600.0,
            );
            let drawn = quads(&package, &changes, &fonts, &strings);
            let mut lit = vec![drawn
                .iter()
                .any(|quad| quad.object == part_name && quad.colours[0][3] > 0)];
            lit.extend(COLUMN.iter().map(|name| seen(&package, &drawn, name).1));
            lit
        };
        let mut column = SideColumn::default();
        column.step(&package, false, 16.0);
        column.step(&package, false, 200.0);
        assert_eq!(lit(None, column), [false; 7], "as the screen opens");
        column.step(&package, true, 16.0);
        column.step(&package, true, 200.0);
        assert_eq!(lit(list, column), [true; 7], "in a list");
        column.step(&package, false, 16.0);
        column.step(&package, false, 50.0);
        assert_eq!(lit(None, column), [true; 7], "50 ms into ASS");
        column.step(&package, false, 100.0);
        assert_eq!(lit(None, column), [false; 7], "ASS done");
        column.step(&package, true, 16.0);
        column.step(&package, true, 200.0);
        column.install();
        column.step(&package, false, 16.0);
        column.step(&package, false, 500.0);
        assert_eq!(lit(None, column), [true; 7], "kept after an install");
    }

    /// Before and after the screens drew the rest (`rest_check`), on the
    /// gauges: the free-roam, circuit and drift HUDs' tachometer with its
    /// shift light, the drag HUD with each of its light's pulses and a
    /// shift message, and the drift's points draw differently only where
    /// the rest moves or hides as the PC's and the code does not show. The
    /// drag's shift light rests hidden (`Init` chains to its own script)
    /// and is seen by its pulse.
    #[test]
    fn the_gauges_draw_the_rest() {
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let mut failures = Vec::new();
        let gauges = hud::Gauges {
            rpm: 6_800.0,
            limiter: 7_000.0,
            redline: 6_500.0,
            speed: 30.0,
            kmh: true,
            gear: 4,
            clutch_in: true,
            turbo: Some(0.3),
            nitrous: Some(0.5),
            hud_index: 0,
            tints: [None; 3],
            shift: Some((6_500.0, 1)),
            drift_angle: None,
            clock: 0.0,
        };
        for (bundle_name, name, drift_angle) in [
            ("GLOBAL/InGameFreeRoam.bun", "HUD_SingleRace.fng", None),
            ("GLOBAL/InGameRace.bun", "HUD_Short_Track.fng", None),
            ("GLOBAL/InGameDrift.bun", "HUD_Drift.fng", Some(30.0)),
        ] {
            let Some(package) = package(bundle_name, name) else {
                return;
            };
            let changes = hud::changes(
                &hud::Gauges {
                    drift_angle,
                    ..gauges
                },
                &strings,
            );
            failures.extend(rest_check::unexplained(
                &package,
                &changes,
                &fonts,
                &strings,
                &[],
            ));
        }
        let Some(drag) = package("GLOBAL/InGameDrag.bun", "HUD_Drag.fng") else {
            return;
        };
        for pulse in [
            None,
            Some((hud::Pulse::Green, 100.0)),
            Some((hud::Pulse::Red, 300.0)),
            Some((hud::Pulse::Blue(0.5), 50.0)),
        ] {
            let gauges = hud::DragGauges {
                rpm: 6_500.0,
                limiter: 7_000.0,
                redline: 6_500.0,
                speed: 20.0,
                kmh: true,
                gear: 3,
                clutch_in: true,
                needle: (-43.0, 43.0),
                turbo: Some(0.0),
                nitrous: Some(0.5),
                pulse,
                nitrous_height: 256.0,
                position: Some((1, 2)),
                race_time: Some(12.5),
                heat: 0.5,
                heat_height: 256.0,
                message: Some((0x0598_B065, 300.0)),
                redline_blink: None,
                clock: 0.0,
            };
            let changes = hud::drag_changes(&gauges, &drag, &strings);
            failures.extend(rest_check::unexplained(
                &drag,
                &changes,
                &fonts,
                &strings,
                &[],
            ));
            let drawn = quads(&drag, &changes, &fonts, &strings);
            let light = drag.named("SHIFT_LIGHT")[0];
            assert_eq!(drag.objects[light].rest_words[3], 0);
            let lit = drawn
                .iter()
                .any(|quad| quad.object == light && quad.colours[0][3] > 0);
            assert_eq!(lit, pulse.is_some(), "{pulse:?}");
        }
        let Some(drift) = package("GLOBAL/InGameDrift.bun", "HUD_Drift.fng") else {
            return;
        };
        for (warning, comment) in [
            (Some((false, 0.9)), None),
            (Some((true, 0.2)), Some((0x0598_B065, 0.5))),
        ] {
            let score = hud::DriftScore {
                best: 12_345,
                total: 1_234_567,
                total_lit: Some(0.1),
                multiplier: 2,
                multiplier_lit: Some(0.2),
                need: Some(1_400),
                need_colour: [200, 200, 200, 255],
                warning,
                comment,
                points: Some(321),
                points_colour: None,
                clock: 0.0,
            };
            let changes = hud::drift_score_changes(&score, &drift, &strings);
            failures.extend(rest_check::unexplained(
                &drift,
                &changes,
                &fonts,
                &strings,
                &[],
            ));
        }
        assert!(failures.is_empty(), "{failures:#?}");
    }

    /// The black piece behind the top of a drift's "Best:" box, which no
    /// feature of the original's holds: in the package, not drawn with the
    /// totals.
    #[test]
    fn a_drifts_best_box_is_its_backing_alone() {
        let Some((fonts, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let Some(drift) = package("GLOBAL/InGameDrift.bun", "HUD_Drift.fng") else {
            return;
        };
        let [(left, _), ..] = hud::drift_score_groups();
        let changes = Changes {
            only: Some(left.into_iter().collect()),
            ..hud::drift_score_changes(&hud::DriftScore::default(), &drift, &strings)
        };
        let drawn = quads(&drift, &changes, &fonts, &strings);
        let of = |hash: u32| {
            let object = drift.objects.iter().position(|o| o.hash == hash).unwrap();
            drawn.iter().filter(|quad| quad.object == object).count()
        };
        assert_eq!(of(0xBF26_517F), 0);
        assert!(of(feng_hash("BestDriftBacking")) > 0);
    }

    /// A drift's countdown: the tachometer without the angle, whose sample
    /// "90" stands in its group.
    #[test]
    fn a_drifts_countdown_hides_the_angle() {
        let Some((_, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        // The degree sign's font is the language file's.
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let fonts = language_fonts(&english);
        let Some(drift) = package("GLOBAL/InGameDrift.bun", "HUD_Drift.fng") else {
            return;
        };
        let gauges = hud::Gauges {
            rpm: 3_000.0,
            limiter: 7_000.0,
            redline: 6_500.0,
            speed: 0.0,
            kmh: true,
            gear: 2,
            clutch_in: true,
            turbo: Some(0.0),
            nitrous: None,
            hud_index: 0,
            tints: [None; 3],
            shift: None,
            drift_angle: Some(0.0),
            clock: 0.0,
        };
        let drawn = |changes: &Changes, name: &str| {
            let object = drift.named(name)[0];
            quads(&drift, changes, &fonts, &strings)
                .iter()
                .any(|quad| quad.object == object)
        };
        let feature = [
            "ANGLE_INDICATOR_DATA",
            "ANGLE_DEGREES",
            "DRIFT_ANGLE_BACKING1",
        ];
        let racing = hud::changes(&gauges, &strings);
        for name in feature {
            assert!(drawn(&racing, name), "{name}");
        }
        assert!(!drawn(&racing, "DRIFT_ANGLE_BACKING3"));
        let mut count = hud::changes(
            &hud::Gauges {
                drift_angle: None,
                ..gauges
            },
            &strings,
        );
        hud::hide_drift_angle(&mut count);
        for name in feature {
            assert!(!drawn(&count, name), "{name}");
        }
        for name in ["3RDPERSONSPEED", "TACH_FILL", "DRIFT_ANGLE_BACKING2"] {
            assert!(drawn(&count, name), "{name}");
        }
    }

    /// `0x4F6C00`: the angle left of the turbo's dial on a car with one,
    /// in the dial's place without, over the backing of each.
    #[test]
    fn a_drifts_angle_stands_by_the_turbo() {
        let Some((_, strings)) = rest_check::fonts_and_strings() else {
            return;
        };
        let Ok(english) = std::fs::read("../nfsu2/LANGUAGES/English.bin") else {
            return;
        };
        let fonts = language_fonts(&english);
        let Some(drift) = package("GLOBAL/InGameDrift.bun", "HUD_Drift.fng") else {
            return;
        };
        let drift = &drift;
        // The names of the drawn objects, and the left edge of each.
        let lefts = |turbo: Option<f32>| {
            let changes = hud::changes(
                &hud::Gauges {
                    rpm: 3_000.0,
                    limiter: 7_000.0,
                    redline: 6_500.0,
                    speed: 20.0,
                    kmh: true,
                    gear: 2,
                    clutch_in: false,
                    turbo,
                    nitrous: None,
                    hud_index: 0,
                    tints: [None; 3],
                    shift: None,
                    drift_angle: Some(30.0),
                    clock: 0.0,
                },
                &strings,
            );
            let drawn = quads(drift, &changes, &fonts, &strings);
            move |name: &str| {
                let object = drift.named(name)[0];
                drawn
                    .iter()
                    .filter(|quad| quad.object == object)
                    .flat_map(|quad| quad.corners.iter().map(|corner| corner[0]))
                    .reduce(f32::min)
            }
        };
        let (with, without) = (lefts(Some(0.0)), lefts(None));
        assert!(with("DRIFT_ANGLE_BACKING1").is_some());
        assert!(with("DRIFT_ANGLE_BACKING2").is_some());
        assert!(with("DRIFT_ANGLE_BACKING3").is_none());
        assert!(without("DRIFT_ANGLE_BACKING1").is_none());
        assert!(without("DRIFT_ANGLE_BACKING2").is_none());
        assert!(without("DRIFT_ANGLE_BACKING3").is_some());
        // 73 to the right on the package's canvas, the two alike.
        for name in ["ANGLE_INDICATOR_DATA", "ANGLE_DEGREES"] {
            let moved = without(name).unwrap() - with(name).unwrap();
            assert!((moved - 73.0).abs() < 0.01, "{name} {moved}");
        }
        // Each number on its own backing.
        for (at, backing) in [
            (&with, "DRIFT_ANGLE_BACKING1"),
            (&without, "DRIFT_ANGLE_BACKING3"),
        ] {
            assert!(at("ANGLE_INDICATOR_DATA").unwrap() > at(backing).unwrap());
        }
    }

    /// `0x536F60`'s 1.6 (`0x799360`) on the 38-point font for Korean and
    /// Chinese, whose files carry no such font (the Latin ones do), so that
    /// `0x51BD70` finds `0x7F9184`'s stand-in; and a string drawn so is
    /// 1.6 times as wide about its origin.
    #[test]
    fn korean_draws_the_38_point_font_at_1_6() {
        use crate::language::Language;
        let (thirty_eight, stand_in) = font_stand_in();
        assert_eq!(thirty_eight, 0x9583_AA1A);
        assert_eq!(stand_in, 0x5B9D_88B9);
        for language in Language::ALL {
            let want = if matches!(language, Language::Korean | Language::Chinese) {
                1.6
            } else {
                1.0
            };
            assert_eq!(string_scale(thirty_eight, language), want, "{language:?}");
            assert_eq!(string_scale(stand_in, language), 1.0, "{language:?}");
        }
        for (file, has) in [
            ("English", true),
            ("French", true),
            ("Korean", false),
            ("Chinese", false),
        ] {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/LANGUAGES/{file}.bin")) else {
                return;
            };
            assert_eq!(
                language_fonts(&bytes).contains_key(&thirty_eight),
                has,
                "{file}"
            );
        }
    }

    /// Every language's fonts and glyph textures, as the language question
    /// builds each in turn (run 0345 stopped there at Korean, whose two
    /// fonts have no kerning table, `+0x18` 0, and read the `FNTF` at 0
    /// as 1.18 billion kerns): each font's kerns fit in its own chunk,
    /// every glyph's kerns are in its font's, a font with no table has
    /// none, each glyph texture decodes at the size its font names, what a
    /// switch from English uploads within 4 MiB an offered language
    /// (Korean's two 1024 by 512; Chinese, not offered, 6), and all eleven languages build in well
    /// under the 2.7 s one Korean font took.
    #[test]
    fn every_language_s_fonts_and_glyphs_build_in_bounds() {
        use crate::language::Language;
        let Ok(glyph_bytes) = std::fs::read("../nfsu2/LANGUAGES/LanguageTextures.bin") else {
            return;
        };
        let table = packed_textures(&glyph_bytes);
        let started = std::time::Instant::now();
        let mut without_table = 0;
        let mut english = Vec::new();
        for language in Language::ALL {
            let Ok(bytes) = std::fs::read(format!("../nfsu2/{}", language.file())) else {
                return;
            };
            let fonts = language_fonts(&bytes);
            assert!(!fonts.is_empty(), "{language:?}");
            let mut texels = 0;
            for font in fonts.values() {
                assert!(
                    font.kerns.len() * 4 < bytes.len(),
                    "{language:?} {}",
                    font.name
                );
                for glyph in font.glyphs.values() {
                    let end = usize::from(glyph.kern_index) + usize::from(glyph.kern_count);
                    assert!(
                        glyph.kern_count == 0 || end <= font.kerns.len(),
                        "{language:?} {} {:04X}",
                        font.name,
                        glyph.code
                    );
                }
                let unkerned = font.glyphs.values().all(|glyph| glyph.kern_count == 0);
                if font.kerns.is_empty() && unkerned {
                    without_table += 1;
                }
                // The front end holds English's already: what a switch
                // uploads is the rest (`upload_font_glyphs`).
                if language == Language::English {
                    english.push(font.texture_hash);
                }
                if english.contains(&font.texture_hash) {
                    continue;
                }
                let Some(entry) = table.iter().find(|entry| entry.hash == font.texture_hash) else {
                    continue;
                };
                let texture = packed_texture(&glyph_bytes, entry).unwrap();
                assert_eq!(
                    [texture.width, texture.height],
                    font.texture_size,
                    "{language:?} {}",
                    font.name
                );
                assert_eq!(
                    texture.rgba.len() as u32,
                    texture.width * texture.height * 4
                );
                texels += texture.rgba.len();
            }
            let most = if crate::language::OFFERED.contains(&language) {
                4 << 20
            } else {
                8 << 20
            };
            assert!(texels <= most, "{language:?} {texels}");
        }
        // Korean's, Chinese's and Japanese's two fonts each.
        assert!(without_table >= 6, "{without_table}");
        // 0.4 s on its own. The room is for a machine running other builds
        // beside the tests, which took it past 2 s (2026-12-26).
        assert!(
            started.elapsed() < std::time::Duration::from_secs(10),
            "{:?}",
            started.elapsed()
        );
    }

    /// Farthest first, past 255 too, and the package's last first among
    /// equals.
    #[test]
    fn a_frame_is_drawn_farthest_first() {
        let mut items = [(300.0, 0), (420.0, 1), (20.5, 2), (800.0, 3), (20.5, 4)];
        items.sort_by(|a, b| super::drawn_before(*a, *b));
        assert_eq!(
            items,
            [(800.0, 3), (420.0, 1), (300.0, 0), (20.5, 4), (20.5, 2)]
        );
    }

    /// The order on the packages: the filter page's dimmer, last in its
    /// package at the greatest depth, is under its panel; the sponsor's
    /// logo and third heading are over the plates they share a depth with;
    /// the track page's block shelved at -500 is not drawn, and the paint's
    /// name, its depths summing to just over 0, is.
    #[test]
    fn the_packages_are_drawn_by_depth() {
        use super::rest_check::{fonts_and_strings, package};
        let Some((fonts, strings)) = fonts_and_strings() else {
            return;
        };
        let drawn = |name: &str, changes: &Changes| {
            let package = package("FRONTEND/FrontB.lzc", name).expect(name);
            let quads = quads(&package, changes, &fonts, &strings);
            let hashes: Vec<u32> = quads
                .iter()
                .map(|quad| package.objects[quad.object].hash)
                .collect();
            (package, quads, hashes)
        };
        let (_, _, filters) = drawn("UI_OLFilters.fng", &Changes::default());
        assert_eq!(filters[0], 0x0142_45E2, "the dimmer");
        assert_eq!(filters.iter().filter(|&&h| h == 0x0142_45E2).count(), 1);

        let (track, quads, _) = drawn("UI_QRTrackSelect.fng", &Changes::default());
        let shelved = track
            .objects
            .iter()
            .position(|object| object.guid == 0x000E_4EE6)
            .expect("the shelved block");
        assert!(quads.iter().all(|quad| quad.object != shelved));

        let (sponsor, quads, hashes) = drawn("UI_RewardsSponsor.fng", &Changes::default());
        let logo = hashes.iter().position(|&h| h == 0xDF42_2345).expect("logo");
        let middle: [f32; 2] =
            std::array::from_fn(|k| (quads[logo].corners[0][k] + quads[logo].corners[2][k]) * 0.5);
        for quad in &quads[logo + 1..] {
            let [a, _, b, _] = quad.corners;
            let over = (0..2).all(|k| a[k].min(b[k]) < middle[k] && middle[k] < a[k].max(b[k]));
            let hash = sponsor.objects[quad.object].hash;
            assert!(!over || hash == 0xDF42_2345, "{hash:08X} over the logo");
        }

        let mut changes = Changes::default();
        changes
            .by_hash
            .entry(paint_screen::GRID)
            .or_default()
            .script = Some((feng_hash("FADEIN"), paint_screen::GRID_FADE_IN_MS));
        let (_, _, paint) = drawn("UI_Paint.fng", &changes);
        assert!(paint.contains(&feng_hash("PAINT_TEXT")), "the paint's name");
    }
}
