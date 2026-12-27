//! The game's streamed sound effects, out of the NIS speech set (item 128,
//! `tools/research-run95/SOUNDS.md` A): `speech/nisaudio.*` inside
//! `SDATA/sdat.viv`, the BIG4 archive the audio manager mounts (`0x486519`).
//!
//! The executable asks for one by sending the set's event `SoundFX_Select`
//! with two fields (`0x45A770`), the blown engine's `[8, 0x10]` (`0x4846CC`)
//! the weather's thunder's `[4, 1]` or `[4, 2]` (`0x48532C`, `THUNDERSTRM`:
//! nine streams for the first, none for the second) and the hard hit's
//! CollisionStream `[2, 8]` (`0x4846AF`: six).
//! The speech engine finds the event's body in `nisaudio.evt` (`0x7386A0`);
//! its rule's phrase names a bank of `nisaudio.idx` (`0x45AB00`) and gives
//! descriptors, a mask and a field each. An entry of the bank is a candidate
//! when, for each descriptor, the mask has the entry's bit and the message's
//! field has it too (`0x736F30`). One is picked at random, never one of the
//! last `min(n / 2, 10)` positions drawn from the bank (`0x738860`), and its
//! stream plays once from the bank's base in `nisaudio.big` (`0x484060`): an
//! EA `SCHl` stream, mono, EA-XA v2 over `SCDl` blocks with the filter's
//! history carried from block to block. The speech set `UG2_Speech`
//! (`career_speech`) has the same layout, its streams MicroTalk
//! (`crate::microtalk`).
//!
//! Ours: the random numbers (`0x738750`'s generator is not reproduced); a
//! body other than one rule of one phrase with no constraints is refused,
//! as is a bank with an availability bitmap, neither of which the set has.

use crate::heap_room;
use std::io::{Read, Seek, SeekFrom};

/// The archive under the game's root.
pub const ARCHIVE: &str = "SDATA/sdat.viv";
/// `SoundFX_Select`'s hash (the descriptor at `0x7ED034`): its id `0x2052`
/// over the set `0x1A4B`.
pub const SOUND_FX_SELECT: u32 = 0x2052_1A4B;
/// CollisionStream's message (`0x4846AF`, `0x4846B4`; kind 5, `0x486130`):
/// entries 3 to 8.
pub const COLLISION_STREAM: [u32; 2] = [2, 8];
/// The blown engine's message (`0x4846CC`: `0x45A770`'s EAX and ECX).
pub const BLOWN_ENGINE: [u32; 2] = [8, 0x10];
/// `GB_NOS`, the overfilled boost's stream (`0x48465A`): entry 13, stereo,
/// 32 kHz, 89.5 s.
pub const NOS: [u32; 2] = [1, 4];

/// `0x484F20`'s ask at the boost's start (`0x48503D..0x4850A1`): the fill
/// past 1.5, strictly (`0x785110`), in game (flow 4), nothing pending.
pub fn nos_wanted(fill: f32, in_game: bool, pending: bool) -> bool {
    fill > 1.5 && in_game && !pending
}
/// The weather's thunder messages, by the variant 1 or 2 (`0x4852A0`, kind
/// 4 of `0x484510`, `THUNDERSTRM`'s hash `0x773832BF`).
pub const THUNDER: [[u32; 2]; 2] = [[4, 1], [4, 2]];
/// The NIS player's request kinds (`0x46CA60`'s, by their pushes).
pub mod kind {
    /// The nitrous's (`0x48509F` in `0x484F20`).
    pub const NOS: u32 = 1;
    /// A race intro's scene (`0x435CE6` in `0x435BE0`).
    pub const SCENE: u32 = 2;
    /// The speech requests (`0x46D1BB` and its siblings; the Speech object).
    pub const SPEECH: u32 = 3;
    /// The thunder (`0x48532A` in `0x4852A0`).
    pub const THUNDER: u32 = 4;
    /// A collision's (`0x486154` in `0x486130`).
    pub const COLLISION: u32 = 5;
    /// The `0x484AD2` path's (`0x484ADB`).
    pub const END: u32 = 6;
    /// `0x46CD50` in `0x46CD20`, kept at `[player+0x48]+4`.
    pub const SEVEN: u32 = 7;
    /// The blown engine (`0x484F0A`).
    pub const BLOWN: u32 = 8;
    /// CareerNis1 (`0x484B37`).
    pub const CAREER: u32 = 9;
}

/// `0x45AC20`'s table `0x45AD18`: SFXObj_NISStream's channel for a
/// request's kind; the speech's kind 3 and any other none (`0x45AD13`).
pub fn channel(kind: u32) -> Option<usize> {
    match kind {
        1 => Some(2),
        2 | 7 | 9 => Some(0),
        4 => Some(4),
        5 | 8 => Some(3),
        6 => Some(1),
        _ => None,
    }
}

/// A kind's level through SFXObj_NISStream's channels: [`stream_level`] of
/// its channel's gain, 0 for a kind with none.
pub fn kind_level(channels: &crate::sound_mix::Channels, kind: u32) -> f32 {
    channel(kind).map_or(0.0, |c| stream_level(channels.gain(c), true))
}

/// The stream's level with the mix maps off: `trunc(gain / 32,768 x 100) /
/// 127` (`0x723E9D`) with the NIS channel taken as full (`SOUNDS.md` A5).
/// With them on, [`kind_level`] of SFXObj_NISStream's channels (group
/// 39): on MAPOUTPUT at full options the blown engine 56, the thunder 47
/// and the intro 79 of 127.
pub const LEVEL: f32 = 99.0 / 127.0;

/// `NIS_Select_Start`'s hash (O7, N49): a race intro's speech, requested as
/// its scene starts (`0x484510` to `0x45A6D0`).
pub const NIS_SELECT_START: u32 = 0x67D1_1A4B;

/// The scenes' words, `IntroNis01` to `IntroNis32` (`0x7ED068`): 29 bits,
/// then what `.data` holds past them, which the original reads as they are.
const INTRO_WORDS: [u32; 32] = {
    let mut words = [0u32; 32];
    let mut n = 0;
    while n < 29 {
        words[n] = 1 << n;
        n += 1;
    }
    words[29] = 7_902_004;
    words[30] = 1_871_409_694;
    words[31] = 7_901_988;
    words
};

/// The intro's request (`0x484510`, R3; O7's speech packet): the scene's
/// word (`IntroNis<n>`, `1 << (n - 1)`); the camera the selector chose, 4
/// more on an SUV race (the career record's `+0x0D`), cameras 1 to 13 as
/// `1 << (camera - 1)` and any other `0x2000`; the context, 1 (the flow's
/// own audio object is not this one).
pub fn intro_message(scene: u32, camera: u32, suv: bool) -> [u32; 3] {
    let scene_word = scene
        .checked_sub(1)
        .and_then(|n| INTRO_WORDS.get(n as usize))
        .copied()
        .unwrap_or(0);
    [scene_word, camera_word(camera + if suv { 4 } else { 0 }), 1]
}

/// `NIS_Select_End`'s hash (the descriptor at `0x7ED024`): the door
/// scenes', the endings' and CareerNis1's soundtracks, posted by `0x45A720`
/// (bank `0x4024`, twelve stereo 32 kHz streams).
pub const NIS_SELECT_END: u32 = 0x4888_1A4B;

/// The scenes `0x484510` answers with `NIS_Select_End`, by the table
/// `0x82BAF8` that `0x46CCB0` fills from `0x45B0C0(1..=12)`: `EndingNis01`
/// to `07`, an eighth hashed from a buffer `0x45B0C0` never writes (no
/// name: it matches no scene), `DynoExit`, `ShopExit1`, `DynoEnter` and
/// `ShopEnter1`.
pub const END_SCENES: [Option<&str>; 12] = [
    Some("EndingNis01"),
    Some("EndingNis02"),
    Some("EndingNis03"),
    Some("EndingNis04"),
    Some("EndingNis05"),
    Some("EndingNis06"),
    Some("EndingNis07"),
    None,
    Some("DynoExit"),
    Some("ShopExit1"),
    Some("DynoEnter"),
    Some("ShopEnter1"),
];

/// The scenes' words (`0x7ED03C`, ten): the table's rows 0 to 7 their own,
/// rows 8 and 10 the ninth (`0x7ED05C`, `ebx` at `0x4848E1`), rows 9 and 11
/// the tenth (`0x7ED060`, `ecx` at `0x4848DB`).
const END_WORDS: [u32; 10] = [1, 2, 4, 8, 0x10, 0x20, 0x40, 0x80, 0x100, 0x200];
/// `0x484A47`: the enter scenes' second word (rows 10 and 11, `0x82BB20`
/// and `0x82BB24`); `0x484A91`: the exit scenes' (rows 8 and 9).
const END_ENTER: u32 = 0x4000;
const END_EXIT: u32 = 0x8000;
/// CareerNis1's message to `NIS_Select_End` (`0x484B08..0x484B12`), with
/// its request of kind 9.
pub const CAREER_NIS_END: [u32; 3] = [0x400, 0x4000, 1];

/// The camera's word as `0x484510` makes it (`0x4847B1`'s switch): 1 to 13
/// as `1 << (camera - 1)`, any other `0x2000`.
fn camera_word(camera: u32) -> u32 {
    if (1..=13).contains(&camera) {
        1u32 << (camera - 1)
    } else {
        0x2000
    }
}

/// `0x484510`'s message to `NIS_Select_End` for a scene of
/// [`END_SCENES`] (kind 2 from `0x435BE0`, the request then of kind 6):
/// the scene's word, cut to 4 when over 4 and under `0x100` (`0x484A98`:
/// the endings past the third share it); the second word `0x4000` for an
/// enter scene, `0x8000` for an exit, an ending's the camera's (4 more on
/// an SUV, as the intros'); the context 1 (`0x484ABE`). None for a scene
/// the table does not hold.
pub fn end_message(scene: &str, camera: u32, suv: bool) -> Option<[u32; 3]> {
    let row = END_SCENES.iter().position(|name| *name == Some(scene))?;
    let word = match row {
        8 | 10 => END_WORDS[8],
        9 | 11 => END_WORDS[9],
        _ => END_WORDS[row],
    };
    let word = if word > 4 && word < 0x100 { 4 } else { word };
    let second = match row {
        8 | 9 => END_EXIT,
        10 | 11 => END_ENTER,
        _ => camera_word(camera + if suv { 4 } else { 0 }),
    };
    Some([word, second, 1])
}

/// The sound cars `0x484510` reads as an SUV when no career event is
/// engaged (`0x484791..0x48479E`, the player's car audio's `+0x8C`, which
/// `0x459240` sets): `0x15`, `0xE` and 9, the sound cars of `CarTypeInfo`
/// 9, 8 and 10, the three SUVs.
pub const SUV_SOUND_CARS: [u8; 3] = [0x15, 0xE, 9];

/// Whether a scene's camera moves four on (`0x48473E..0x4847A3`): by the
/// engaged career event's SUV byte (`[0x863470] + 0xD`) when there is one;
/// with none, as in a Quick Race, by the player's sound car. The port has
/// no online or split-screen race, whose 8 (`0x484755`) it never adds.
///
/// `0x863470` is set only by `0x541160`, from the free roam's race prompt
/// (`0x499B10`), the crib's event list (`0x4E0F60`) and a debug start
/// (`0x541680`), and cleared at a career race's end or quit (`0x54C9D0`,
/// `0x54CA40`, `0x513950`, `0x513B30`): a Quick Race has none.
pub fn scene_suv(event_suv: Option<bool>, sound_car: u8) -> bool {
    event_suv.unwrap_or_else(|| SUV_SOUND_CARS.contains(&sound_car))
}

/// `0x78A72C`: 1 / 32,768; `0x784258`: 100; `0x78A94C`: `F(1 / 127)`.
const GAIN_SCALE: f32 = 1.0 / 32_768.0;
const PERCENT: f32 = 100.0;
const BYTE_SCALE: f32 = (1.0f64 / 127.0) as f32;

/// A NIS stream's volume from its channel's gain (N35, `0x45AC20`): the
/// gain over 32,768 as a percentage, truncated to the level byte, times
/// `F(1 / 127)`. At a stream's start (`0x4841B9`) the percentage is stored
/// as a float before the truncation; a frame's update (`0x46CB6E`)
/// truncates the wide product.
pub fn stream_level(gain: i32, start: bool) -> f32 {
    let wide = f64::from(gain) * f64::from(GAIN_SCALE) * f64::from(PERCENT);
    let byte = if start {
        f64::from(wide as f32).trunc()
    } else {
        wide.trunc()
    };
    (byte * f64::from(BYTE_SCALE)) as f32
}
/// `0x738860`'s draws at most.
const DRAWS: usize = 32;
/// The pick history's slots (`0x8B5688` to `0x8B5708`).
const HISTORY: usize = 32;
/// The stream's handle on the effects' bus, apart from the car's (ours).
pub const HANDLE: u32 = 0xFFFF_FF00;

fn u16_le(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u32_be(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// One file of a BIG4 archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub offset: u32,
    pub size: u32,
}

/// A BIG4 archive's directory: the count big-endian at `+8`, the header's
/// end at `+12`, then `{offset, size, name\0}` from `+16`, big-endian.
pub fn directory<R: Read + Seek>(reader: &mut R) -> Option<Vec<Entry>> {
    let mut head = [0u8; 16];
    reader.seek(SeekFrom::Start(0)).ok()?;
    reader.read_exact(&mut head).ok()?;
    if &head[..4] != b"BIG4" {
        return None;
    }
    let count = u32_be(&head, 8)? as usize;
    let end = u32_be(&head, 12)? as usize;
    let mut table = vec![0u8; end.checked_sub(16)?.min(1 << 20)];
    reader.read_exact(&mut table).ok()?;
    let mut entries = Vec::with_capacity(count.min(4096));
    let mut at = 0;
    for _ in 0..count {
        let offset = u32_be(&table, at)?;
        let size = u32_be(&table, at + 4)?;
        let name_end = at + 8 + table.get(at + 8..)?.iter().position(|&b| b == 0)?;
        let name = String::from_utf8_lossy(&table[at + 8..name_end]).into_owned();
        entries.push(Entry { name, offset, size });
        at = name_end + 1;
    }
    Some(entries)
}

/// `length` bytes of `entry` from `start`, held to the entry.
pub fn read_entry<R: Read + Seek>(
    reader: &mut R,
    entry: &Entry,
    start: u32,
    length: u32,
) -> Option<Vec<u8>> {
    let length = length.min(entry.size.checked_sub(start)?);
    let mut bytes = vec![0u8; length as usize];
    reader
        .seek(SeekFrom::Start(u64::from(entry.offset) + u64::from(start)))
        .ok()?;
    reader.read_exact(&mut bytes).ok()?;
    Some(bytes)
}

pub fn find<'a>(entries: &'a [Entry], name: &str) -> Option<&'a Entry> {
    entries
        .iter()
        .find(|entry| entry.name.eq_ignore_ascii_case(name))
}

/// A phrase's descriptor: the bits it allows and the message's field it
/// tests, 1-based (0 and `0xFE` test none).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Descriptor {
    pub mask: u32,
    pub field: u8,
}

/// The phrase an event plays: its bank and descriptors.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Phrase {
    pub bank: u16,
    /// How the bank is found (`+3`, `0x737030`): 0 by its id alone
    /// (`0x735BD0`); 1 by its id and its sub id, the message's field
    /// [`Phrase::select`] (`0x735C30`). Mode 2 is refused (no phrase has
    /// it).
    pub mode: u8,
    /// The 1-based message field a mode-1 phrase picks its bank's sub id
    /// by (`+2`).
    pub select: u8,
    pub descriptors: Vec<Descriptor>,
}

/// `event`'s phrase in `nisaudio.evt` (`0x7386A0`, `0x738340`): the event
/// table at `+4`, `0x20` bytes an event with its hash at `+4`, the count at
/// `+0x10`; event `i`'s body at `4 u16[+0x18 + 2i]`; the body's rule at
/// `4 u16[+0xC]` past it, the rule's phrase at `4 byte[+8]` past that; the
/// phrase's bank at `+0`, its descriptor count at `+4` and the descriptors
/// from `+8`, eight bytes each, the mask then the field.
pub fn phrase(evt: &[u8], event: u32) -> Option<Phrase> {
    if evt.get(..2)? != [0x03, 0x11] {
        return None;
    }
    let table = u32_le(evt, 4)? as usize;
    let count = usize::from(u16_le(evt, 0x10)?);
    let index = (0..count).find(|&i| u32_le(evt, table + 0x20 * i + 4) == Some(event))?;
    let body = 4 * usize::from(u16_le(evt, 0x18 + 2 * index)?);
    let (rules, rule) = (
        *evt.get(body + 6)?,
        body + 4 * usize::from(u16_le(evt, body + 0xC)?),
    );
    let (phrases, constraints) = (evt.get(rule + 2)? >> 2, *evt.get(rule + 3)?);
    if rules != 1 || phrases != 1 || constraints != 0 {
        return None;
    }
    let at = rule + 4 * usize::from(*evt.get(rule + 8)?);
    let (select, mode) = (*evt.get(at + 2)?, *evt.get(at + 3)?);
    if mode > 1 || (mode == 1 && select == 0) {
        return None;
    }
    let count = *evt.get(at + 4)? as i8;
    let descriptors = (0..usize::try_from(count).ok()?)
        .map(|k| {
            Some(Descriptor {
                mask: u32_le(evt, at + 8 + 8 * k)?,
                field: *evt.get(at + 12 + 8 * k)?,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Phrase {
        bank: u16_le(evt, at)?,
        mode,
        select,
        descriptors,
    })
}

/// The bank a phrase's request plays from (`0x737030`): mode 0 the bank
/// of the phrase's id; mode 1 the one of its id whose sub id is the
/// message's field [`Phrase::select`], read as a 16-bit word
/// (`0x735C30`). None when no bank answers, which plays nothing.
pub fn bank_for<'a>(banks: &'a [Bank], phrase: &Phrase, message: &[u32]) -> Option<&'a Bank> {
    match phrase.mode {
        0 => banks.iter().find(|bank| bank.id == phrase.bank),
        _ => {
            let sub = *message.get(usize::from(phrase.select).checked_sub(1)?)? as u16;
            banks
                .iter()
                .find(|bank| bank.id == phrase.bank && bank.sub == sub)
        }
    }
}

/// One stream of a bank: its bytes in `nisaudio.big` from the bank's base,
/// and the bit each field must carry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BankEntry {
    pub start: u32,
    pub end: u32,
    pub bits: Vec<u8>,
}

/// A bank of `nisaudio.idx` (`0x7359E0`, `0x738A20`) and its base in
/// `nisaudio.big`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bank {
    pub id: u16,
    /// The sub id a mode-1 phrase picks the bank by (`+2`; `0xFFFF` in a
    /// bank no such phrase reads).
    pub sub: u16,
    pub base: u32,
    pub entries: Vec<BankEntry>,
}

impl Bank {
    /// The pick history's key (`0x737B20`'s `+4`): the bank's place in the
    /// engine's one table of the loaded banks, sorted by id and sub id
    /// (`0x735AA0`, found by `0x735BD0` and `0x735C30`), one a bank; here
    /// the id and sub id themselves, as distinct.
    pub fn key(&self) -> u32 {
        u32::from(self.id) << 16 | u32::from(self.sub)
    }
}

/// The bank records at `+0x58`, their count at `+0x54` (`0x45AA30`), each
/// `{key, size, offset, base}` with its blob at `offset` in the file. A
/// blob: `+0` the id, `+2` the sub id, `+4` the field count, `+5` the
/// entries, `+7` the unit less one in 256 bytes, `+8` the last entry's end;
/// entries from `+0xC`, a big-endian offset and a bit a field.
pub fn banks(idx: &[u8]) -> Option<Vec<Bank>> {
    let count = u32_le(idx, 0x54)? as usize;
    (0..count.min(256))
        .map(|i| {
            let record = 0x58 + 16 * i;
            let size = u32_le(idx, record + 4)? as usize;
            let offset = u32_le(idx, record + 8)? as usize;
            let blob = idx.get(offset..offset + size)?;
            let fields = *blob.get(4)?;
            if fields & 0x80 != 0 {
                return None;
            }
            let fields = usize::from(fields);
            let count = usize::from(*blob.get(5)?);
            let unit = (u32::from(*blob.get(7)?) + 1) << 8;
            let starts = (0..count)
                .map(|e| {
                    let at = 0xC + (fields + 2) * e;
                    let start = u32::from(u16::from_be_bytes([*blob.get(at)?, *blob.get(at + 1)?]));
                    Some((start * unit, blob.get(at + 2..at + 2 + fields)?.to_vec()))
                })
                .collect::<Option<Vec<_>>>()?;
            let last = u32::from(u16_le(blob, 8)?) * unit;
            let entries = starts
                .iter()
                .enumerate()
                .map(|(e, (start, bits))| BankEntry {
                    start: *start,
                    end: starts.get(e + 1).map_or(last, |(next, _)| *next),
                    bits: bits.clone(),
                })
                .collect();
            Some(Bank {
                id: u16_le(blob, 0)?,
                sub: u16_le(blob, 2)?,
                base: u32_le(idx, record + 12)?,
                entries,
            })
        })
        .collect()
}

/// The entries `message` matches through `phrase` (`0x736F30`).
pub fn candidates(bank: &Bank, phrase: &Phrase, message: &[u32]) -> Vec<usize> {
    (0..bank.entries.len())
        .filter(|&e| {
            let bits = &bank.entries[e].bits;
            phrase.descriptors.iter().zip(bits).all(|(d, &bit)| {
                if bit >= 32 || d.mask >> bit & 1 == 0 {
                    return false;
                }
                if d.field == 0 || d.field == 0xFE {
                    return true;
                }
                message
                    .get(usize::from(d.field) - 1)
                    .is_some_and(|field| field >> bit & 1 != 0)
            })
        })
        .collect()
}

/// The engine's pick (`0x738860`) and its one history (`0x8B5688`, cleared
/// to `0xFFFF` by `0x738940`), both sets' (`nisaudio`'s effects and intros
/// and `UG2_Speech`'s lines): a ring of 32 `{position, bank}`, its head at
/// `0x8B5708`. A position among `n` is drawn, up to 32 draws, again while
/// it is among the last `min(n / 2, 10)` positions drawn **from the same
/// bank** (`0x738800`, looking back over up to 33 slots, other banks'
/// skipped); a draw not among them is taken and recorded. When all 32 were
/// recent, the one drawn longest ago is recorded and the last draw played,
/// as the original. Ours: the generator (`0x738750` is not reproduced), its
/// draw `((prng >> 16) * n) >> 16` as the original's.
#[derive(Clone, Debug)]
pub struct Picker {
    ring: [Option<(u32, usize)>; HISTORY],
    head: usize,
    state: u32,
}

impl Picker {
    pub fn new(seed: u32) -> Picker {
        Picker {
            ring: [None; HISTORY],
            head: 0,
            state: seed | 1,
        }
    }

    fn next(&mut self) -> u32 {
        self.state ^= self.state << 13;
        self.state ^= self.state >> 17;
        self.state ^= self.state << 5;
        self.state
    }

    /// `0x738800`: how many of `key`'s entries back `position` was drawn,
    /// 0 the latest, looking at its last `window` (at most 32); `None` when
    /// it is not among them.
    fn age(&self, window: usize, position: usize, key: u32) -> Option<usize> {
        let window = window.min(HISTORY);
        let mut slot = self.head;
        let mut seen = 0;
        for _ in 0..=HISTORY {
            if seen >= window {
                return None;
            }
            if let Some((k, value)) = self.ring[slot] {
                if k == key {
                    seen += 1;
                    if value == position {
                        return Some(seen - 1);
                    }
                }
            }
            slot = (slot + HISTORY - 1) % HISTORY;
        }
        None
    }

    /// One position among `n` from the bank `key` ([`Bank::key`]).
    pub fn pick(&mut self, n: usize, key: u32) -> usize {
        self.pick_with(n, key, &mut |picker, n| {
            // `((prng >> 16) * n) >> 16`.
            ((picker.next() >> 16) as usize * n) >> 16
        })
    }

    fn pick_with(
        &mut self,
        n: usize,
        key: u32,
        draw: &mut dyn FnMut(&mut Picker, usize) -> usize,
    ) -> usize {
        if n == 0 {
            // `0x737B20` asks for none.
            return 0;
        }
        let window = (n / 2).min(10);
        let mut last = draw(self, n);
        let mut kept = last;
        let mut oldest = None::<usize>;
        for tried in 1..=DRAWS {
            match self.age(window, last, key) {
                None => {
                    kept = last;
                    break;
                }
                Some(age) if oldest.is_none_or(|oldest| age > oldest) => {
                    oldest = Some(age);
                    kept = last;
                }
                Some(_) => {}
            }
            if tried == DRAWS {
                break;
            }
            last = draw(self, n);
        }
        self.head = (self.head + 1) % HISTORY;
        self.ring[self.head] = Some((key, kept));
        last
    }
}

/// The one [`Picker`] both sets draw through, shared.
#[derive(Clone, Debug)]
pub struct History(std::sync::Arc<std::sync::Mutex<Picker>>);

impl History {
    pub fn new(seed: u32) -> History {
        History(std::sync::Arc::new(std::sync::Mutex::new(Picker::new(
            seed,
        ))))
    }

    /// [`Picker::pick`].
    pub fn pick(&self, n: usize, key: u32) -> usize {
        self.0
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .pick(n, key)
    }
}

/// A decoded stream.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stream {
    pub rate: u32,
    pub samples: Vec<i16>,
}

/// A stream's file as its decoder takes it: at most a step of it in memory
/// at once, or one block where a block is longer (ours: the original reads
/// its streams from the card as they play). An ending's file is 1.8 MB, its
/// largest block 2.6 KB.
struct Window<'a, R> {
    reader: &'a mut R,
    /// Bytes of the entry not read yet.
    left: usize,
    held: Vec<u8>,
    /// Where the decoder stands in `held`.
    at: usize,
}

/// How much of a stream's file is read at a time.
const READ_STEP: usize = 128 * 1024;

impl<R: Read> Window<'_, R> {
    /// The next `wanted` bytes, fewer where the entry ends first.
    fn ahead(&mut self, wanted: usize) -> Result<&[u8], String> {
        let kept = self.held.len() - self.at;
        if kept < wanted && self.left > 0 {
            self.held.copy_within(self.at.., 0);
            self.held.truncate(kept);
            self.at = 0;
            let take = self.left.min(wanted.max(READ_STEP) - kept);
            heap_room::reserve(&mut self.held, take, "a stream's file")?;
            self.held.resize(kept + take, 0);
            self.reader
                .read_exact(&mut self.held[kept..])
                .map_err(|error| error.to_string())?;
            self.left -= take;
        }
        let end = self.held.len().min(self.at.saturating_add(wanted));
        Ok(&self.held[self.at..end])
    }

    /// Past `count` bytes [`Window::ahead`] gave.
    fn skip(&mut self, count: usize) {
        self.at = (self.at.saturating_add(count)).min(self.held.len());
    }
}

/// How much of a stream is decoded: all of it, or up to the end of the block
/// that reaches so many samples a channel or seconds (ours: the original
/// streams a long one from the card as it plays).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Until {
    End,
    Samples(usize),
    Seconds(f32),
}

/// The heap a decoded stream leaves in one piece, or as much again as it
/// took where that is less: with less than this left the next thing to load
/// would be the one refused, and not every one of them can be (the racers'
/// 1 MiB texture decodes).
const LEFT_BESIDE: usize = 2 * 1024 * 1024;

/// An EA `SCHl` stream from its first byte: the `PT` header's tags (a byte,
/// a length, a big-endian value; `0xFC` to `0xFE` alone, `0xFF` the end),
/// mono or stereo (`0x82`, the blown engine's one channel, the thunder's two)
/// with no codec tag `0xA0` (the PC's EA-XA v2, the NIS set's) or mono with
/// `0xA0 = 0x16` (MicroTalk, the speech set's, [`crate::microtalk`]), its rate (`0x84`, 22,050 by
/// default) and samples (`0x85`); then `SCCl`, the `SCDl` blocks of `{count,
/// a channel offset each, data}` decoded with each channel's history carried,
/// and `SCEl`. Ours: a stereo stream is played as the mean of its channels,
/// the mixer's streams being mono.
#[allow(dead_code)]
pub fn decode_stream(bytes: &[u8]) -> Option<Stream> {
    decode_from(&mut &*bytes, bytes.len(), Until::End).ok()
}

/// [`decode_stream`] from a file of `size` bytes as it is read, up to
/// `until`. One lane of samples is reserved, once, and the second channel
/// mixed into it a block at a time: an ending's 54 s asked for 8.4 MB in
/// three pieces, its file and a lane a channel, and now asks for 3.3 in one.
/// A heap without it refuses the stream, never the game.
fn decode_from(reader: &mut impl Read, size: usize, until: Until) -> Result<Stream, String> {
    let none = || "no stream".to_string();
    let mut window = Window {
        reader,
        left: size,
        held: Vec::new(),
        at: 0,
    };
    let start = window.ahead(12)?;
    if start.get(..4) != Some(b"SCHl") || start.get(8..12) != Some(b"PT\0\0") {
        return Err(none());
    }
    let header = u32_le(start, 4).ok_or_else(none)? as usize;
    let bytes = window.ahead(header)?;
    let mut tags = std::collections::HashMap::new();
    let mut at = 12;
    while at < header {
        let tag = *bytes.get(at).ok_or_else(none)?;
        if tag == 0xFF {
            break;
        }
        if (0xFC..=0xFE).contains(&tag) {
            at += 1;
            continue;
        }
        let length = usize::from(*bytes.get(at + 1).ok_or_else(none)?);
        let value = bytes
            .get(at + 2..at + 2 + length)
            .ok_or_else(none)?
            .iter()
            .fold(0u32, |value, &b| value << 8 | u32::from(b));
        tags.entry(tag).or_insert(value);
        at += 2 + length;
    }
    let channels = tags.get(&0x82).copied().unwrap_or(1) as usize;
    if !(1..=2).contains(&channels) || tags.contains_key(&0x83) {
        return Err(none());
    }
    let rate = tags.get(&0x84).copied().unwrap_or(22_050);
    let count = tags.get(&0x85).copied().unwrap_or(0) as usize;
    let cap = match until {
        Until::End => None,
        Until::Samples(samples) => Some(samples),
        Until::Seconds(seconds) => Some((seconds.max(0.0) * rate as f32) as usize),
    };
    const SAMPLES: &str = "a stream's samples";
    // The speech set's MicroTalk (`0xA0 = 0x16`, `crate::microtalk`): mono
    // and version 2 or later only (ours: version 1 would run without the
    // `0xEE` variant, `0x732A0C`, and none exist); any other `0xA0` refused.
    // Its bit reader looks past a block's end, so its file (264 KB at most)
    // is read whole.
    match tags.get(&0xA0) {
        Some(&0x16) => {
            if channels != 1 || tags.get(&0x80).copied().unwrap_or(0) < 2 {
                return Err(none());
            }
            let mut samples = Vec::new();
            heap_room::reserve(&mut samples, count, SAMPLES)?;
            let bytes = window.ahead(size)?;
            let samples =
                crate::microtalk::decode(bytes, header, count, samples).ok_or_else(none)?;
            return room_beside(Stream { rate, samples });
        }
        Some(_) => return Err(none()),
        None => {}
    }
    // Room for what is decoded: the whole stream, or a capped read's cap,
    // and a frame's overrun. Run 0401's nitrous stream reserved GB_NOS's
    // whole 89.5 s a channel for a 7.5 s read, and its race's heap had no
    // such run free.
    let mut samples = Vec::new();
    let room = match cap {
        Some(cap) if count > 0 => cap.min(count),
        Some(cap) => cap,
        None => count,
    };
    heap_room::reserve(&mut samples, room.saturating_add(28), SAMPLES)?;
    // The second channel's block, until it is mixed in.
    let mut right = Vec::new();
    let mut history = [crate::aems::History::default(); 2];
    window.skip(header);
    while cap.is_none_or(|cap| samples.len() < cap) {
        let next = window.ahead(8)?;
        let (Some(tag), Some(length)) = (next.get(..4), u32_le(next, 4)) else {
            return Err(none());
        };
        let (tag, length) = ([tag[0], tag[1], tag[2], tag[3]], length as usize);
        if &tag == b"SCEl" {
            break;
        }
        if length < 8 {
            return Err(none());
        }
        let block = window.ahead(length)?;
        if &tag == b"SCDl" {
            let wanted = u32_le(block, 8).ok_or_else(none)? as usize;
            // The offsets, one a channel, then the data they are from.
            let data = |channel: usize| {
                let offset = u32_le(block, 12 + 4 * channel)? as usize;
                Some(offset.saturating_add(12 + 4 * channels))
            };
            // No block decodes to more than its bytes can, 28 samples each
            // 15, whatever count it states.
            let more = wanted.min(2 * block.len()) + 28;
            let start = samples.len();
            heap_room::reserve(&mut samples, more, SAMPLES)?;
            let mut whole = crate::aems::decode_frames(
                block,
                data(0).ok_or_else(none)?,
                wanted,
                &mut history[0],
                &mut samples,
            )
            .is_some();
            if channels == 2 {
                right.clear();
                if whole {
                    heap_room::reserve(&mut right, more, SAMPLES)?;
                    whole = crate::aems::decode_frames(
                        block,
                        data(1).ok_or_else(none)?,
                        wanted,
                        &mut history[1],
                        &mut right,
                    )
                    .is_some();
                }
                samples.truncate(start + right.len());
                for (left, right) in samples[start..].iter_mut().zip(&right) {
                    *left = ((i32::from(*left) + i32::from(*right)) / 2) as i16;
                }
            }
            if !whole {
                break;
            }
        } else if &tag != b"SCCl" {
            return Err(none());
        }
        window.skip(length);
    }
    if count > 0 {
        samples.truncate(count);
    }
    room_beside(Stream { rate, samples })
}

/// `stream` where the heap still has [`LEFT_BESIDE`] with it in, else let go.
fn room_beside(stream: Stream) -> Result<Stream, String> {
    let bytes = stream.samples.len() * 2;
    if heap_room::spare(bytes.min(LEFT_BESIDE)) {
        Ok(stream)
    } else {
        Err(heap_room::no_room(bytes, "a stream's samples and the rest"))
    }
}

/// One candidate's stream read from the archive at `path` and decoded, with
/// its bank entry: what a worker thread does for a long stream.
pub fn read_stream(path: &str, candidate: (u64, u32, usize)) -> Result<(usize, Stream), String> {
    read_stream_until(path, candidate, Until::End)
}

/// One candidate's first `seconds` read and decoded: the header and the
/// blocks up to the sample a channel past it.
pub fn read_stream_prefix(
    path: &str,
    candidate: (u64, u32, usize),
    seconds: f32,
) -> Result<(usize, Stream), String> {
    read_stream_until(path, candidate, Until::Seconds(seconds))
}

fn read_stream_until(
    path: &str,
    candidate: (u64, u32, usize),
    until: Until,
) -> Result<(usize, Stream), String> {
    let (offset, size, entry) = candidate;
    let mut file = std::fs::File::open(path).map_err(|error| format!("{path}: {error}"))?;
    file.seek(SeekFrom::Start(offset))
        .map_err(|error| error.to_string())
        .and_then(|_| decode_from(&mut file, size as usize, until))
        .map(|stream| (entry, stream))
        .map_err(|error| format!("entry {entry}: {error}"))
}

/// The streams a request can play: each candidate's place in the archive.
#[derive(Clone, Debug)]
pub struct Effects {
    pub path: String,
    /// The blown engine's candidates: their offsets in the archive and
    /// their slots' sizes, with their bank entries.
    pub blown_engine: Vec<(u64, u32, usize)>,
    /// The thunder's, for variant 1 and for variant 2 (none), the same way.
    pub thunder: [Vec<(u64, u32, usize)>; 2],
    /// The hard hit's streamed crash's, the same way.
    pub collision: Vec<(u64, u32, usize)>,
    /// `GB_NOS`'s, the same way.
    pub nos: Vec<(u64, u32, usize)>,
    /// `NIS_Select_Start`'s phrase and bank and the bank's place in the
    /// archive, for the intros' requests.
    intro: Option<(Phrase, Bank, u64)>,
    /// `NIS_Select_End`'s, the same way, for the door scenes', the
    /// endings' and CareerNis1's.
    end: Option<(Phrase, Bank, u64)>,
    /// `SoundFX_Select`'s bank's key, for the history.
    key: u32,
    history: History,
}

impl Effects {
    /// Reads the archive's directory and the set's event, bank and index.
    pub fn open(path: &str, history: History) -> Result<Effects, String> {
        let mut file = std::fs::File::open(path).map_err(|error| format!("{path}: {error}"))?;
        let entries = directory(&mut file).ok_or("not a BIG4 archive")?;
        let read = |file: &mut std::fs::File, name: &str| {
            let entry = find(&entries, name).ok_or(format!("no {name}"))?;
            read_entry(file, entry, 0, entry.size).ok_or(format!("{name} unread"))
        };
        let evt = read(&mut file, "speech/nisaudio.evt")?;
        let idx = read(&mut file, "speech/nisaudio.idx")?;
        let big = find(&entries, "speech/nisaudio.big").ok_or("no speech/nisaudio.big")?;
        let phrase = phrase(&evt, SOUND_FX_SELECT).ok_or("no SoundFX_Select phrase")?;
        let banks = banks(&idx).ok_or("nisaudio.idx unread")?;
        let bank = banks
            .iter()
            .find(|bank| bank.id == phrase.bank)
            .ok_or(format!("no bank {:04X}", phrase.bank))?;
        let places = |message: &[u32]| -> Vec<(u64, u32, usize)> {
            candidates(bank, &phrase, message)
                .into_iter()
                .map(|e| {
                    let entry = &bank.entries[e];
                    (
                        u64::from(big.offset) + u64::from(bank.base) + u64::from(entry.start),
                        entry.end - entry.start,
                        e,
                    )
                })
                .collect()
        };
        let scene = |event: u32| {
            self::phrase(&evt, event).and_then(|phrase| {
                let bank = banks.iter().find(|bank| bank.id == phrase.bank)?.clone();
                let base = u64::from(big.offset) + u64::from(bank.base);
                Some((phrase, bank, base))
            })
        };
        let (intro, end) = (scene(NIS_SELECT_START), scene(NIS_SELECT_END));
        Ok(Effects {
            path: path.to_string(),
            blown_engine: places(&BLOWN_ENGINE),
            thunder: [places(&THUNDER[0]), places(&THUNDER[1])],
            collision: places(&COLLISION_STREAM),
            nos: places(&NOS),
            intro,
            end,
            key: bank.key(),
            history,
        })
    }

    /// One candidate's stream read and decoded, with its bank entry.
    #[allow(dead_code)]
    pub fn stream_of(&self, candidate: (u64, u32, usize)) -> Result<(usize, Stream), String> {
        read_stream(&self.path, candidate)
    }

    /// The blown engine's sound (`0x484E78`): one of its streams picked,
    /// for the caller to read.
    pub fn pick_blown_engine(&mut self) -> Result<(u64, u32, usize), String> {
        if self.blown_engine.is_empty() {
            return Err("no candidates".into());
        }
        Ok(self.blown_engine[self.history.pick(self.blown_engine.len(), self.key)])
    }

    /// The stream the weather's thunder (`0x4852A0`) of variant 1 or 2 picks
    /// among those its message matches, for the caller to read (they run to
    /// 330 KB); the second variant matches none (the set's entries carry no
    /// bit for it).
    pub fn pick_thunder(&mut self, variant: u8) -> Result<(u64, u32, usize), String> {
        let list = &self.thunder[usize::from(variant.clamp(1, 2)) - 1];
        if list.is_empty() {
            return Err(format!("variant {variant}: no candidates"));
        }
        Ok(list[self.history.pick(list.len(), self.key)])
    }

    /// The streamed crash (`0x486130`): one of its six picked, for the
    /// caller to read (up to 164 KB).
    pub fn pick_collision(&mut self) -> Result<(u64, u32, usize), String> {
        if self.collision.is_empty() {
            return Err("no candidates".into());
        }
        Ok(self.collision[self.history.pick(self.collision.len(), self.key)])
    }

    /// The overfilled boost's stream (`0x484510` kind 1): the one candidate.
    pub fn pick_nos(&mut self) -> Result<(u64, u32, usize), String> {
        if self.nos.is_empty() {
            return Err("no candidates".into());
        }
        Ok(self.nos[self.history.pick(self.nos.len(), self.key)])
    }

    /// A scene event's candidates for `message`, in bank order: their
    /// places in the archive and their entries.
    fn scene_candidates(
        scene: Option<&(Phrase, Bank, u64)>,
        message: &[u32],
    ) -> Vec<(u64, u32, usize)> {
        let Some((phrase, bank, base)) = scene else {
            return Vec::new();
        };
        candidates(bank, phrase, message)
            .into_iter()
            .map(|e| {
                let entry = &bank.entries[e];
                (base + u64::from(entry.start), entry.end - entry.start, e)
            })
            .collect()
    }

    /// One of a scene event's candidates picked through the one history;
    /// no match plays nothing (O7: no guessed fallback).
    fn pick_scene(
        history: &History,
        scene: Option<&(Phrase, Bank, u64)>,
        message: &[u32],
    ) -> Result<(u64, u32, usize), String> {
        let list = Self::scene_candidates(scene, message);
        let Some((_, bank, _)) = scene.filter(|_| !list.is_empty()) else {
            return Err(format!("{message:X?}: no candidates"));
        };
        Ok(list[history.pick(list.len(), bank.key())])
    }

    /// The intro speech's candidates for `message` ([`intro_message`]), in
    /// bank order: their places in the archive and their entries.
    pub fn intro_candidates(&self, message: &[u32]) -> Vec<(u64, u32, usize)> {
        Self::scene_candidates(self.intro.as_ref(), message)
    }

    /// One of them picked, for the caller to read (they run to 640 KB); no
    /// match plays nothing (O7: no guessed fallback).
    pub fn pick_intro(&mut self, message: &[u32]) -> Result<(u64, u32, usize), String> {
        Self::pick_scene(&self.history, self.intro.as_ref(), message)
    }

    /// `NIS_Select_End`'s candidates for `message` ([`end_message`],
    /// [`CAREER_NIS_END`]), the same way.
    pub fn end_candidates(&self, message: &[u32]) -> Vec<(u64, u32, usize)> {
        Self::scene_candidates(self.end.as_ref(), message)
    }

    /// One of them picked, for the caller to read (to 1.7 MB, an ending's).
    pub fn pick_end(&mut self, message: &[u32]) -> Result<(u64, u32, usize), String> {
        Self::pick_scene(&self.history, self.end.as_ref(), message)
    }

    /// Every stream of the intros' and the endings' banks, for the tests of
    /// what reading one asks of the heap and for `soundsweep`.
    #[allow(dead_code)]
    pub fn scene_streams(&self) -> Vec<(u64, u32, usize)> {
        [&self.intro, &self.end]
            .into_iter()
            .flatten()
            .flat_map(|(_, bank, base)| {
                bank.entries.iter().enumerate().map(move |(e, entry)| {
                    (base + u64::from(entry.start), entry.end - entry.start, e)
                })
            })
            .collect()
    }

    /// [`Effects::pick_thunder`]'s stream read and decoded.
    pub fn thunder(&mut self, variant: u8) -> Result<(usize, Stream), String> {
        let candidate = self.pick_thunder(variant)?;
        self.stream_of(candidate)
    }
}

#[cfg(test)]
mod tests {

    use super::*;

    const VIV: &str = "../nfsu2/SDATA/sdat.viv";

    /// The blown engine's four streams, as `SOUNDS.md` A3 and A4 read them:
    /// entries 9 to 12 of bank `0x400E`, from `nisaudio.big`'s base
    /// `0x042D7100`, which lies at 182,724,672 in the archive.
    #[test]
    fn the_overfilled_boost_streams_gb_nos() {
        assert!(!nos_wanted(1.5, true, false));
        assert!(nos_wanted(1.5001, true, false));
        assert!(!nos_wanted(2.0, false, false));
        assert!(!nos_wanted(2.0, true, true));
        let Ok(mut effects) = Effects::open(VIV, History::new(1)) else {
            return;
        };
        let big = 182_724_672u64;
        assert_eq!(effects.nos, [(big + 0x043E_BC00, 0x2F_4600, 13)]);
        let candidate = effects.pick_nos().unwrap();
        let (entry, prefix) = read_stream_prefix(VIV, candidate, 5.0).unwrap();
        assert_eq!((entry, prefix.rate), (13, 32_000));
        assert!(prefix.samples.len() >= 160_000, "{}", prefix.samples.len());
        assert!(
            prefix.samples.len() < 160_000 + 32_000,
            "{}",
            prefix.samples.len()
        );
        // Only the prefix reserved, not the stream's 2.87 million a channel
        // (run 0401's 5.7 MB allocation).
        assert!(
            prefix.samples.capacity() < 400_000,
            "{}",
            prefix.samples.capacity()
        );
        // The prefix decodes the same samples as the whole stream's start.
        let mut file = std::fs::File::open(VIV).unwrap();
        let mut head = vec![0u8; 512 * 1024];
        file.seek(SeekFrom::Start(candidate.0)).unwrap();
        file.read_exact(&mut head).unwrap();
        let start = decode_from(&mut &head[..], head.len(), Until::Samples(4096)).unwrap();
        assert_eq!(&prefix.samples[..4096], &start.samples[..4096]);
    }

    #[test]
    fn the_blown_engine_has_four_streams() {
        let Ok(effects) = Effects::open(VIV, History::new(1)) else {
            return;
        };
        let found: Vec<(u64, u32, usize)> = effects.blown_engine.clone();
        let big = 182_724_672u64;
        assert_eq!(
            found,
            [
                (big + 0x043B_6700, 0x1_0900, 9),
                (big + 0x043C_7000, 0xB500, 10),
                (big + 0x043D_2500, 0xE300, 11),
                (big + 0x043E_0800, 0xB400, 12),
            ]
        );
        // The other requests the selector makes (`0x484510`) match theirs.
        let mut file = std::fs::File::open(VIV).unwrap();
        let entries = directory(&mut file).unwrap();
        let mut entry = |name: &str| {
            let entry = find(&entries, name).unwrap();
            read_entry(&mut file, entry, 0, entry.size).unwrap()
        };
        let evt = entry("speech/nisaudio.evt");
        let idx = entry("speech/nisaudio.idx");
        let phrase = phrase(&evt, SOUND_FX_SELECT).unwrap();
        let banks = banks(&idx).unwrap();
        let bank = banks.iter().find(|bank| bank.id == phrase.bank).unwrap();
        assert_eq!(
            (bank.id, bank.base, bank.entries.len()),
            (0x400E, 0x042D_7100, 23)
        );
        assert_eq!(candidates(bank, &phrase, &[1, 4]), [13]);
        assert_eq!(candidates(bank, &phrase, &[2, 8]), [3, 4, 5, 6, 7, 8]);
        assert_eq!(
            candidates(bank, &phrase, &[4, 1]),
            (14..=22).collect::<Vec<_>>()
        );
        assert!(candidates(bank, &phrase, &[4, 2]).is_empty());
    }

    /// The thunder's nine streams (entries 14 to 22 of the bank) all decode,
    /// and the second variant has none.
    #[test]
    fn the_thunder_has_nine_streams_for_its_first_variant() {
        let Ok(mut effects) = Effects::open(VIV, History::new(7)) else {
            return;
        };
        let entries: Vec<usize> = effects.thunder[0].iter().map(|c| c.2).collect();
        assert_eq!(entries, (14..=22).collect::<Vec<_>>());
        assert!(effects.thunder[1].is_empty());
        for candidate in effects.thunder[0].clone() {
            let (entry, stream) = effects.stream_of(candidate).expect("a stream");
            // Whole: as many samples as the header counts, both channels
            // decoded to their ends (stereo, tag 0x82).
            let mut file = std::fs::File::open(VIV).unwrap();
            let mut head = vec![0u8; 64];
            file.seek(SeekFrom::Start(candidate.0)).unwrap();
            file.read_exact(&mut head).unwrap();
            let (mut at, mut counted, mut channels) = (12, 0usize, 1u32);
            while head[at] != 0xFF {
                if (0xFC..=0xFE).contains(&head[at]) {
                    at += 1;
                    continue;
                }
                let length = usize::from(head[at + 1]);
                let value = head[at + 2..at + 2 + length]
                    .iter()
                    .fold(0u32, |v, &b| v << 8 | u32::from(b));
                match head[at] {
                    0x85 => counted = value as usize,
                    0x82 => channels = value,
                    _ => {}
                }
                at += 2 + length;
            }
            assert_eq!(
                (channels, stream.samples.len()),
                (2, counted),
                "entry {entry}"
            );
            let peak = stream
                .samples
                .iter()
                .map(|s| s.unsigned_abs())
                .max()
                .unwrap_or(0);
            assert!(
                stream.rate >= 16_000 && stream.samples.len() > 8_000,
                "entry {entry}"
            );
            assert!(peak > 1_000, "entry {entry} peak {peak}");
        }
        // Asked for, one plays; of the second variant, none does.
        let (entry, _) = effects.thunder(1).expect("variant 1");
        assert!((14..=22).contains(&entry));
        assert!(effects.thunder(2).is_err());
        // Never the same streams back to back while others wait.
        let mut last = entry;
        for _ in 0..20 {
            let (next, _) = effects.thunder(1).unwrap();
            assert_ne!(next, last);
            last = next;
        }
    }

    /// Each stream decodes as the reference decoder (`blown.py`,
    /// `blown_spec.json`): 32 kHz mono, its samples, and its first, middle
    /// and last 16 the reference's, the history carried over 40 to 59
    /// blocks.
    #[test]
    fn the_streams_decode_as_the_reference() {
        let Ok(effects) = Effects::open(VIV, History::new(1)) else {
            return;
        };
        let reference: [(usize, [(usize, [i16; 16]); 3]); 4] = [
            (
                124_192,
                [
                    (
                        0,
                        [
                            1680, 2165, 1725, 1774, 1746, 1799, 1311, 957, 589, 138, -335, -637,
                            -860, -1060, -1147, -1149,
                        ],
                    ),
                    (
                        62_096,
                        [
                            0, 8192, 4096, 8192, -4096, 12288, 12288, -4096, 12288, -4096, 20480,
                            -8192, 8192, 12288, -4096, 12288,
                        ],
                    ),
                    (
                        124_176,
                        [
                            -67, -79, -74, -69, -108, -77, -128, -105, -89, -92, -85, -78, -61,
                            -82, -50, -99,
                        ],
                    ),
                ],
            ),
            (
                84_804,
                [
                    (0, [-1, -6, -5, 0, 4, -5, -5, 1, 5, 3, 3, 8, 6, 8, 7, 11]),
                    (
                        42_402,
                        [
                            506, -1574, 2620, 8600, 10111, 1287, -841, 1260, 3229, -1069, -3050,
                            3285, 1032, -1080, -5108, -693,
                        ],
                    ),
                    (84_788, [0; 16]),
                ],
            ),
            (
                106_312,
                [
                    (
                        0,
                        [
                            -119, 137, -159, 177, -197, 221, -248, 269, -296, 325, -357, 391, -428,
                            469, -560, 621,
                        ],
                    ),
                    (
                        53_156,
                        [
                            11812, 19266, 16014, 19109, 22011, 22683, 29457, 27616, 23842, 26448,
                            18651, 15437, 20616, 13184, 8264, 7748,
                        ],
                    ),
                    (
                        106_296,
                        [-3, 3, 1, -3, 0, -2, -1, 0, 0, 0, -1, 0, 0, -2, 0, 0],
                    ),
                ],
            ),
            (
                84_391,
                [
                    (
                        0,
                        [
                            -252, -356, -392, -467, -476, -512, -530, -462, -274, -101, 51, 170,
                            286, 400, 471, 515,
                        ],
                    ),
                    (
                        42_195,
                        [
                            2222, 3654, 6808, 11312, 9675, 6146, 7279, 6038, 3911, 74, -997, 196,
                            -886, 1321, 2070, 1622,
                        ],
                    ),
                    (
                        84_375,
                        [
                            -33, -15, -30, -12, -11, -42, -47, -60, -56, -52, -17, -24, -30, -28,
                            -42, -63,
                        ],
                    ),
                ],
            ),
        ];
        let mut file = std::fs::File::open(VIV).unwrap();
        for (&(offset, size, entry), (count, vectors)) in effects.blown_engine.iter().zip(reference)
        {
            let mut bytes = vec![0u8; size as usize];
            file.seek(SeekFrom::Start(offset)).unwrap();
            file.read_exact(&mut bytes).unwrap();
            let stream = decode_stream(&bytes).unwrap();
            assert_eq!(
                (stream.rate, stream.samples.len()),
                (32_000, count),
                "{entry}"
            );
            for (start, samples) in vectors {
                assert_eq!(
                    &stream.samples[start..start + 16],
                    &samples,
                    "{entry} at {start}"
                );
            }
        }
    }

    /// A mode-1 phrase's bank by the message's field, a mode-0 one's by
    /// its id alone (`0x737030`).
    #[test]
    fn a_phrase_finds_its_bank() {
        let bank = |id: u16, sub: u16| Bank {
            id,
            sub,
            base: u32::from(sub),
            entries: Vec::new(),
        };
        let banks = [bank(39, 0xFFFF), bank(40, 1), bank(40, 2), bank(40, 5)];
        let mut phrase = Phrase {
            bank: 40,
            mode: 1,
            select: 4,
            descriptors: Vec::new(),
        };
        let sub = |phrase: &Phrase, words: &[u32]| bank_for(&banks, phrase, words).map(|b| b.sub);
        assert_eq!(sub(&phrase, &[8, 1, 0x200, 5]), Some(5));
        assert_eq!(sub(&phrase, &[8, 1, 4, 2]), Some(2));
        assert_eq!(sub(&phrase, &[8, 1, 2, 3]), None);
        assert_eq!(sub(&phrase, &[8, 1, 2]), None);
        phrase.mode = 0;
        assert_eq!(sub(&phrase, &[8, 1, 0x200, 5]), Some(1));
        phrase.bank = 39;
        assert_eq!(sub(&phrase, &[]), Some(0xFFFF));
    }

    /// Never one of its bank's last two of four drawn, and all four in
    /// turn; another bank's draws neither count nor block (`0x738800`).
    #[test]
    fn the_pick_avoids_its_banks_last_two() {
        let mut picker = Picker::new(0x1234_5678);
        let (mut a, mut b) = (Vec::new(), Vec::new());
        let mut crossed = 0;
        for _ in 0..2000 {
            a.push(picker.pick(4, 1));
            let other = picker.pick(4, 2);
            crossed += usize::from(Some(&other) == a.last());
            b.push(other);
        }
        for drawn in [&a, &b] {
            for window in drawn.windows(3) {
                assert!(
                    window[2] != window[0] && window[2] != window[1],
                    "{window:?}"
                );
            }
            for k in 0..4 {
                assert!(drawn.contains(&k));
            }
        }
        assert!(crossed > 100, "the banks apart: {crossed}");
        assert_eq!(Picker::new(5).pick(1, 1), 0);
    }

    /// The ring holds 32 draws of every bank: the 32nd after it forgets
    /// a draw.
    #[test]
    fn the_history_is_one_ring_of_32() {
        let mut picker = Picker::new(9);
        let drawn = picker.pick(4, 1);
        assert_eq!(picker.age(2, drawn, 1), Some(0));
        for _ in 0..31 {
            assert_eq!(picker.pick(1, 2), 0);
        }
        assert_eq!(picker.age(2, drawn, 1), Some(0));
        picker.pick(1, 2);
        assert_eq!(picker.age(2, drawn, 1), None);
        let history = History::new(3);
        let shared = history.clone();
        history.pick(4, 7);
        assert_eq!(shared.0.lock().unwrap().ring.iter().flatten().count(), 1);
    }

    /// When all 32 draws were recent, the one drawn longest ago is recorded
    /// and the last draw returned (`0x7388D0`, `0x73891E`, `0x73892F`).
    #[test]
    fn every_draw_recent_keeps_the_oldest() {
        let mut picker = Picker::new(1);
        let mut first = [0usize, 1].into_iter();
        for _ in 0..2 {
            let position = first.next().unwrap();
            picker.pick_with(4, 1, &mut |_, _| position);
        }
        assert_eq!(picker.age(2, 0, 1), Some(1));
        assert_eq!(picker.age(2, 1, 1), Some(0));
        let mut draws = 0;
        let played = picker.pick_with(4, 1, &mut |_, _| {
            draws += 1;
            usize::from(draws > 1)
        });
        assert_eq!(draws, 32);
        assert_eq!(played, 1);
        assert_eq!(picker.ring[picker.head], Some((1, 0)));
        let accepted = picker.pick_with(4, 1, &mut |_, _| 3);
        assert_eq!(accepted, 3);
        assert_eq!(picker.ring[picker.head], Some((1, 3)));
    }

    /// A stream's blocks carry the filter's history: a second block of one
    /// XA frame decodes against the first's last two samples.
    #[test]
    fn a_stream_carries_its_history() {
        fn block(tag: &[u8], body: &[u8]) -> Vec<u8> {
            let mut out = tag.to_vec();
            out.extend(((8 + body.len()) as u32).to_le_bytes());
            out.extend(body);
            out
        }
        let mut header = b"PT\0\0".to_vec();
        header.extend([0x84, 2, 0x7D, 0x00, 0x85, 1, 56, 0xFF, 0, 0]);
        let mut bytes = block(b"SCHl", &header);
        bytes.extend(block(b"SCCl", &2u32.to_le_bytes()));
        // A PCM frame: samples 0 to 270, its history words the last two.
        let mut pcm = 28u32.to_le_bytes().to_vec();
        pcm.extend(0u32.to_le_bytes());
        pcm.push(0xEE);
        pcm.extend(270i16.to_be_bytes());
        pcm.extend(260i16.to_be_bytes());
        for k in 0..28i16 {
            pcm.extend((k * 10).to_be_bytes());
        }
        bytes.extend(block(b"SCDl", &pcm));
        // An XA frame of filter 1 and silent nibbles: y = (240 y1 + 128) / 256,
        // 0 from a history begun again.
        let mut xa = 28u32.to_le_bytes().to_vec();
        xa.extend(0u32.to_le_bytes());
        xa.push(0x10);
        xa.extend([0u8; 14]);
        bytes.extend(block(b"SCDl", &xa));
        bytes.extend(block(b"SCEl", &[]));
        let stream = decode_stream(&bytes).unwrap();
        assert_eq!((stream.rate, stream.samples.len()), (32_000, 56));
        // Capped at the first block, only it is reserved.
        let first = decode_from(&mut &bytes[..], bytes.len(), Until::Samples(28)).unwrap();
        assert_eq!(first.samples.len(), 28);
        assert!(
            first.samples.capacity() <= 56,
            "{}",
            first.samples.capacity()
        );
        assert_eq!(stream.samples[27], 270);
        assert_eq!(stream.samples[28], ((240 * 270 + 128) >> 8) as i16);
        assert_eq!(stream.samples[29], ((240 * 253 + 128) >> 8) as i16);
    }

    /// `0x45AC20`'s table: kinds 1 to 9 to their channels, and the three
    /// streams' messages lead with their kinds; with the reference
    /// executable, the table's targets and the requests' pushes.
    #[test]
    fn the_kinds_channels_are_0x45ac20s() {
        let want = [
            None,
            Some(2),
            Some(0),
            None,
            Some(4),
            Some(3),
            Some(1),
            Some(0),
            Some(3),
            Some(0),
            None,
        ];
        for (k, channel_of) in want.iter().enumerate() {
            assert_eq!(channel(k as u32), *channel_of, "kind {k}");
        }
        assert_eq!(kind::BLOWN, BLOWN_ENGINE[0]);
        assert_eq!(kind::THUNDER, THUNDER[0][0]);
        assert_eq!(kind::THUNDER, THUNDER[1][0]);
    }
}
