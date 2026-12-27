//! The original's sound runtime for every bank but the engine's layer
//! (item 38): an `ABKC` bank's events, its compiled modules run as the
//! original runs them, and its voices mixed (`tools/research-sound/SOUND3.md`).
//!
//! **A bank** (`SOUND/**/*.abk`) exports its events by id (`+0x38`: the
//! entry at `0x20 + e_off`, the name record `tag, id, name`), so
//! `FX_NITROUS` and `FX_PURGE` are `Nitrous_00_MB.abk`'s two entries. An
//! entry holds its voice count, its module's code, the instance image and
//! its size, the kill block's offset and the voices' blocks. The samples are
//! the `BNKl`'s patches, mono EA-XA v2 at their own rates (`aems::decode`),
//! decoded as they play.
//!
//! **A module** is x86 of a dozen shapes (`abkops.py`): it walks the
//! instance with `esi`, calls a primitive through the import table
//! `0x817FE0` with the block it points at, and copies results into later
//! blocks. [`decode_ops`] reads it into [`Op`]s once; [`Instance::tick`]
//! runs them over the instance's own copy of the image every 20 ms
//! (`0x724C3D`: `[0x8B4054]` is 20.0, the delta every timer, glide and LFO
//! takes). The 25 primitives the banks call are transliterated from their
//! instructions (`0x71FEEF..0x72101F`); the rounding is the x87's, to the
//! nearest and ties to even, through a float store where the code stores.
//!
//! **An event's fields** land in order on the instance's input record: the
//! record's count at base `+0x24` is the event's payload (6 for a gear
//! change, 17 for a skid, 26 for the engine), its words from `+0x28`, so
//! event `+4 + 4k` is `INk`. A word past the count is the instance's own.
//!
//! **A voice** (`0x720D57`) is a block: the sample list at `+4`, the handle
//! at `+8`, the state in force at `+0xC`, the kind at `+0x10`, the sample
//! wanted at `+0x14`, the state wanted at `+0x18` (0 stop, 1 play, 2
//! release) and its parameters from `+0x1C`, 12 bytes each: type 0 the
//! pitch (4,096 its own rate), 2 the level (0 to 32,767), 3 the pan (an
//! angle, 0 ahead), 8 a second level (0 to 127). A voice plays its patch
//! once, or round its loop, and returns 1 while it plays and 0 after, which
//! is how a one-shot bank kills its own instance.
//!
//! Ours, and labelled: the random numbers (the original's generator
//! `0x724903` is not reproduced); the pan's law (constant power by the angle;
//! the original's per-speaker tables are built at start-up and not read);
//! the release as the loop let go; the 48 kHz rate (the read itself is the
//! original's linear at its quality 25, `0x7337D0` through `0x729DD2`, and a
//! changed level ramps over 16 frames, `0x728957`); parameter types 1 and 4
//! to 7 (a filter, the send and the like) taken and not applied; import 38,
//! the sweeteners' external object, a node that answers 0.
//!
//! **Nothing allocated or freed on the sound thread** at a start or an end
//! (the push's group 34): the library cuts every object from the one arena
//! it is handed at its start (`0x724737`, cut by `0x724792`, given back by
//! `0x724894`; no C-runtime heap call). The port's stand-in is a kept pool
//! made on the game thread before the sound thread starts
//! ([`Mixer::with_kept`]): an event's instance is a kept one restarted
//! ([`Instance::start`]), its image copied in as `0x721096` copies it, and
//! given back to the pool at its end; what the game made and the thread lets
//! go (a bank replaced, a stream's samples, the music's tap, an instance
//! past the kept sizes) goes back to the game in [`Retired`], freed there
//! ([`SoundBus::sweep`]). Rust's allocator takes newlib's one malloc lock,
//! which the light workers take for every vector (REPORT-cpu 1.7).

/// The graph's tick, ms (`0x724C3D`, `[0x8B4054]`).
pub const TICK_MS: f32 = 20.0;
/// The mixer's rate.
pub const OUTPUT_RATE: u32 = 48_000;
/// Output frames a tick.
pub const TICK_FRAMES: usize = 960;
/// The module is handed the allocation plus this.
const BASE: i64 = 0x18;
/// A voice's pitch at its patch's own rate.
pub const PITCH_ONE: i32 = 4_096;

/// The LFO's quarter sine (`0x8181D8`), 257 points to 65,535.
const SINE: [u16; 257] = [
    0, 402, 804, 1206, 1608, 2010, 2412, 2814, 3215, 3617, 4018, 4420, 4821, 5222, 5622, 6023,
    6423, 6823, 7223, 7623, 8022, 8421, 8819, 9218, 9616, 10013, 10410, 10807, 11204, 11600, 11995,
    12390, 12785, 13179, 13573, 13966, 14359, 14751, 15142, 15533, 15923, 16313, 16702, 17091,
    17479, 17866, 18253, 18638, 19024, 19408, 19792, 20175, 20557, 20938, 21319, 21699, 22078,
    22456, 22833, 23210, 23586, 23960, 24334, 24707, 25079, 25450, 25820, 26189, 26557, 26925,
    27291, 27656, 28020, 28383, 28745, 29105, 29465, 29824, 30181, 30538, 30893, 31247, 31600,
    31952, 32302, 32651, 32999, 33346, 33692, 34036, 34379, 34721, 35061, 35400, 35738, 36074,
    36409, 36743, 37075, 37406, 37736, 38064, 38390, 38716, 39039, 39362, 39682, 40002, 40319,
    40636, 40950, 41263, 41575, 41885, 42194, 42501, 42806, 43110, 43412, 43712, 44011, 44308,
    44603, 44897, 45189, 45480, 45768, 46055, 46340, 46624, 46906, 47186, 47464, 47740, 48015,
    48288, 48558, 48828, 49095, 49360, 49624, 49886, 50146, 50403, 50660, 50914, 51166, 51416,
    51665, 51911, 52155, 52398, 52639, 52877, 53114, 53348, 53581, 53811, 54040, 54266, 54491,
    54713, 54933, 55152, 55368, 55582, 55794, 56004, 56212, 56417, 56621, 56822, 57022, 57219,
    57414, 57606, 57797, 57986, 58172, 58356, 58538, 58718, 58895, 59070, 59243, 59414, 59583,
    59749, 59913, 60075, 60235, 60392, 60547, 60700, 60850, 60998, 61144, 61288, 61429, 61568,
    61705, 61839, 61971, 62100, 62228, 62353, 62475, 62596, 62714, 62829, 62942, 63053, 63162,
    63268, 63371, 63473, 63571, 63668, 63762, 63854, 63943, 64030, 64115, 64197, 64276, 64353,
    64428, 64501, 64571, 64638, 64703, 64766, 64826, 64884, 64939, 64992, 65043, 65091, 65136,
    65179, 65220, 65258, 65294, 65327, 65358, 65386, 65412, 65436, 65457, 65475, 65491, 65505,
    65516, 65524, 65531, 65534, 65535,
];

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

/// `fistp` under the default control word: to the nearest, ties to even; the
/// integer indefinite out of range.
fn fistp(value: f64) -> i32 {
    let rounded = value.round_ties_even();
    if rounded.is_finite() && rounded >= f64::from(i32::MIN) && rounded <= f64::from(i32::MAX) {
        rounded as i32
    } else {
        i32::MIN
    }
}

/// A value stored to a float then read back by `fistp`.
fn fistp_f32(value: f64) -> i32 {
    fistp(f64::from(value as f32))
}

// ---------------------------------------------------------------- samples

const PCM_FRAME: u8 = 0xEE;
const PCM_FRAME_BYTES: usize = 1 + 2 * 2 + 28 * 2;
const XA_FRAME_BYTES: usize = 1 + 14;
const FRAME_SAMPLES: usize = 28;
const C1: [i32; 4] = [0, 240, 460, 392];
const C2: [i32; 4] = [0, 0, -208, -220];

/// One EA-XA v2 frame at `offset` into `out`, as [`crate::aems::decode`]
/// does it; the next frame's offset.
fn decode_frame(
    bytes: &[u8],
    offset: usize,
    y1: &mut i32,
    y2: &mut i32,
    out: &mut [i16; FRAME_SAMPLES],
) -> Option<usize> {
    let header = *bytes.get(offset)?;
    if header == PCM_FRAME {
        let frame = bytes.get(offset..offset + PCM_FRAME_BYTES)?;
        let word = |at: usize| i16::from_be_bytes([frame[at], frame[at + 1]]);
        *y1 = i32::from(word(1));
        *y2 = i32::from(word(3));
        for (index, sample) in out.iter_mut().enumerate() {
            *sample = word(5 + 2 * index);
        }
        return Some(offset + PCM_FRAME_BYTES);
    }
    let frame = bytes.get(offset..offset + XA_FRAME_BYTES)?;
    let (k, shift) = (usize::from(header >> 4), u32::from(header & 0x0F));
    let (c1, c2) = (*C1.get(k)?, *C2.get(k)?);
    for (index, sample) in out.iter_mut().enumerate() {
        let byte = frame[1 + index / 2];
        let nibble = if index % 2 == 0 {
            byte >> 4
        } else {
            byte & 0x0F
        };
        let code = (i32::from(nibble) << 28) >> 28;
        let value = (((code << 20) >> shift) + c1 * *y1 + c2 * *y2 + 128) >> 8;
        let y = value.clamp(-32_768, 32_767);
        *sample = y as i16;
        *y2 = *y1;
        *y1 = y;
    }
    Some(offset + XA_FRAME_BYTES)
}

/// Where a loop comes back to: the frame holding its first sample and the
/// filter's history before it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LoopPoint {
    pub start: usize,
    /// Inclusive.
    pub end: usize,
    frame: usize,
    first: usize,
    y1: i32,
    y2: i32,
}

/// A `BNKl` patch (`AEMS_PORT.md` 1): its rate, length, first frame and loop.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub rate: u32,
    pub count: usize,
    data: usize,
    pub looped: Option<LoopPoint>,
    /// Its voice's priority in the pool (`voice_pool`, N81): tag `6`, 0
    /// absent (`0x727204`), kept as the decoded patch's signed byte `+0xC`
    /// (`0x727435`, read by `0x729764`).
    pub priority: i32,
}

/// The patches of a bank's `BNKl`: tags `0x84` rate (22,050 absent), `0x85`
/// count, `0x86`/`0x87` the loop (none without `0x87`), `0x88` the data from
/// the `BNKl`, `6` the voice's priority.
fn parse_patches(bytes: &[u8]) -> Option<Vec<Option<Patch>>> {
    let bnkl = u32_at(bytes, 0x20)? as usize;
    if bytes.get(bnkl..bnkl + 4)? != b"BNKl" {
        return None;
    }
    let count = usize::from(u16_at(bytes, bnkl + 6)?);
    let mut patches = Vec::with_capacity(count);
    for index in 0..count {
        let at = bnkl + 0x14 + 4 * index;
        let relative = u32_at(bytes, at)? as usize;
        if relative == 0 {
            patches.push(None);
            continue;
        }
        let patch = at + relative;
        if bytes.get(patch..patch + 4)? != b"PT\0\0" {
            return None;
        }
        let mut tags = [None::<u32>; 256];
        let mut q = patch + 4;
        loop {
            let tag = *bytes.get(q)?;
            if tag == 0xFF {
                break;
            }
            if tag == 0xFD {
                q += 1;
                continue;
            }
            let length = usize::from(*bytes.get(q + 1)?);
            let value = bytes
                .get(q + 2..q + 2 + length)?
                .iter()
                .fold(0u32, |value, byte| (value << 8) | u32::from(*byte));
            tags[usize::from(tag)] = Some(value);
            q += 2 + length;
        }
        let samples = tags[0x85]? as usize;
        let data = bnkl + tags[0x88]? as usize;
        let last = samples.checked_sub(1)?;
        let looped = match tags[0x87] {
            Some(end) => {
                let start = (tags[0x86].unwrap_or(0) as usize).min(last);
                let end = (end as usize).clamp(start, last);
                // Walk the frames to the one holding the loop's start.
                let (mut frame, mut first) = (data, 0usize);
                let (mut y1, mut y2) = (0i32, 0i32);
                let mut scratch = [0i16; FRAME_SAMPLES];
                while first + FRAME_SAMPLES <= start {
                    frame = decode_frame(bytes, frame, &mut y1, &mut y2, &mut scratch)?;
                    first += FRAME_SAMPLES;
                }
                Some(LoopPoint {
                    start,
                    end,
                    frame,
                    first,
                    y1,
                    y2,
                })
            }
            None => None,
        };
        patches.push(Some(Patch {
            rate: tags[0x84].unwrap_or(22_050).max(1),
            count: samples,
            data,
            looped,
            priority: i32::from(tags[6].unwrap_or(0) as u8 as i8),
        }));
    }
    Some(patches)
}

/// A patch played from its start: one frame decoded at a time.
#[derive(Clone, Debug)]
struct Cursor {
    next_frame: usize,
    y1: i32,
    y2: i32,
    buffer: [i16; FRAME_SAMPLES],
    at: usize,
    index: usize,
}

impl Cursor {
    fn new(bytes: &[u8], patch: &Patch) -> Option<Cursor> {
        let mut cursor = Cursor {
            next_frame: patch.data,
            y1: 0,
            y2: 0,
            buffer: [0; FRAME_SAMPLES],
            at: 0,
            index: 0,
        };
        cursor.next_frame = decode_frame(
            bytes,
            cursor.next_frame,
            &mut cursor.y1,
            &mut cursor.y2,
            &mut cursor.buffer,
        )?;
        Some(cursor)
    }

    fn sample(&self) -> i16 {
        self.buffer[self.at]
    }

    /// On to the next sample, round the loop unless `release`; false past
    /// the end.
    fn advance(&mut self, bytes: &[u8], patch: &Patch, release: bool) -> bool {
        self.index += 1;
        if let Some(looped) = patch.looped.filter(|_| !release) {
            if self.index > looped.end {
                self.y1 = looped.y1;
                self.y2 = looped.y2;
                let Some(next) = decode_frame(
                    bytes,
                    looped.frame,
                    &mut self.y1,
                    &mut self.y2,
                    &mut self.buffer,
                ) else {
                    return false;
                };
                self.next_frame = next;
                self.at = looped.start - looped.first;
                self.index = looped.start;
                return true;
            }
        }
        if self.index >= patch.count {
            return false;
        }
        self.at += 1;
        if self.at >= FRAME_SAMPLES {
            match decode_frame(
                bytes,
                self.next_frame,
                &mut self.y1,
                &mut self.y2,
                &mut self.buffer,
            ) {
                Some(next) => {
                    self.next_frame = next;
                    self.at = 0;
                }
                None => return false,
            }
        }
        true
    }
}

// ---------------------------------------------------------------- modules

/// One step of a compiled module; offsets from the instance's base.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    /// `push esi; call IMPORT_n`: the primitive on the block at `esi`.
    Call {
        import: u8,
        block: i32,
    },
    /// `mov [esi+d], eax`.
    Store(i32),
    LoadEax(i32),
    LoadEcx(i32),
    Add(i32),
    Sub(i32),
    Imul(i32),
    /// `cmp eax, ecx; jl +2; mov eax, ecx`.
    Min,
    /// `cmp eax, ecx; jg +2; mov eax, ecx`.
    Max,
    /// `mov byte [esi+d], imm8`.
    StoreByte(i32, u8),
}

/// A `[esi+d]` operand after `modrm` at `at`: its displacement and length.
fn displacement(bytes: &[u8], at: usize, modrm: u8, reg: u8) -> Option<(i32, usize)> {
    if (modrm >> 3) & 7 != reg || modrm & 7 != 6 {
        return None;
    }
    match modrm >> 6 {
        0 => Some((0, 1)),
        1 => Some((i32::from(*bytes.get(at + 1)? as i8), 2)),
        2 => Some((u32_at(bytes, at + 1)? as i32, 5)),
        _ => None,
    }
}

/// A module's code from `code` to its `ret`, or where it goes past the
/// dozen shapes the banks use.
pub fn decode_ops(bytes: &[u8], code: usize) -> Result<Vec<Op>, String> {
    let mut ops = Vec::new();
    let mut esi = 0i32;
    let mut p = code;
    let fail = |p: usize| format!("unknown instruction at 0x{p:x}");
    loop {
        let op = *bytes.get(p).ok_or_else(|| fail(p))?;
        match op {
            0x56 | 0x5E | 0x90 => p += 1,
            0xC3 => return Ok(ops),
            0x8B => {
                let modrm = *bytes.get(p + 1).ok_or_else(|| fail(p))?;
                if modrm == 0x74 && bytes.get(p + 2..p + 4) == Some(&[0x24, 0x08]) {
                    esi = 0;
                    p += 4;
                } else if let Some((d, n)) = displacement(bytes, p + 1, modrm, 0) {
                    ops.push(Op::LoadEax(esi + d));
                    p += 1 + n;
                } else if let Some((d, n)) = displacement(bytes, p + 1, modrm, 1) {
                    ops.push(Op::LoadEcx(esi + d));
                    p += 1 + n;
                } else {
                    return Err(fail(p));
                }
            }
            0x89 | 0x03 | 0x2B => {
                let modrm = *bytes.get(p + 1).ok_or_else(|| fail(p))?;
                let (d, n) = displacement(bytes, p + 1, modrm, 0).ok_or_else(|| fail(p))?;
                ops.push(match op {
                    0x89 => Op::Store(esi + d),
                    0x03 => Op::Add(esi + d),
                    _ => Op::Sub(esi + d),
                });
                p += 1 + n;
            }
            0x0F if bytes.get(p + 1) == Some(&0xAF) => {
                let modrm = *bytes.get(p + 2).ok_or_else(|| fail(p))?;
                let (d, n) = displacement(bytes, p + 2, modrm, 0).ok_or_else(|| fail(p))?;
                ops.push(Op::Imul(esi + d));
                p += 2 + n;
            }
            0x3B if bytes.get(p + 1) == Some(&0xC1) => {
                let jump = *bytes.get(p + 2).ok_or_else(|| fail(p))?;
                if bytes.get(p + 3..p + 6) != Some(&[0x02, 0x8B, 0xC1]) {
                    return Err(fail(p));
                }
                ops.push(match jump {
                    0x7C => Op::Min,
                    0x7F => Op::Max,
                    _ => return Err(fail(p)),
                });
                p += 6;
            }
            0x83 => match bytes.get(p + 1) {
                Some(0xC6) => {
                    esi += i32::from(*bytes.get(p + 2).ok_or_else(|| fail(p))? as i8);
                    p += 3;
                }
                Some(0xC4) => p += 3,
                _ => return Err(fail(p)),
            },
            0x81 if bytes.get(p + 1) == Some(&0xC6) => {
                esi += u32_at(bytes, p + 2).ok_or_else(|| fail(p))? as i32;
                p += 6;
            }
            0xE8 => {
                let import = u32_at(bytes, p + 1).ok_or_else(|| fail(p))?;
                if import > 63 {
                    return Err(format!("call 0x{import:x} at 0x{p:x}"));
                }
                ops.push(Op::Call {
                    import: import as u8,
                    block: esi,
                });
                p += 5;
            }
            0xC6 => {
                let modrm = *bytes.get(p + 1).ok_or_else(|| fail(p))?;
                let (d, n) = displacement(bytes, p + 1, modrm, 0).ok_or_else(|| fail(p))?;
                let value = *bytes.get(p + 1 + n).ok_or_else(|| fail(p))?;
                ops.push(Op::StoreByte(esi + d, value));
                p += 2 + n;
            }
            _ => return Err(fail(p)),
        }
    }
}

/// One exported event's module.
#[derive(Clone, Debug)]
pub struct Entry {
    pub event: u16,
    pub name: String,
    ops: Vec<Op>,
    image: usize,
    size: usize,
    pub voices: usize,
    /// The input record's count: the event's payload.
    pub inputs: usize,
}

/// A bank: its bytes, its events' modules and its patches.
pub struct Bank {
    pub name: String,
    bytes: Vec<u8>,
    pub entries: Vec<Entry>,
    patches: Vec<Option<Patch>>,
    /// Exports that are not a module (the sweeteners' `CAR_SputOutput`).
    pub skipped: Vec<String>,
}

impl Bank {
    /// A bank out of its file.
    pub fn parse(name: &str, bytes: Vec<u8>) -> Result<Bank, String> {
        if bytes.get(..4) != Some(b"ABKC") {
            return Err(format!("{name}: not ABKC"));
        }
        let patches = parse_patches(&bytes).ok_or_else(|| format!("{name}: BNKl"))?;
        let bnkl = u32_at(&bytes, 0x20).unwrap_or(0) as usize;
        let exports = u32_at(&bytes, 0x38).ok_or_else(|| format!("{name}: exports"))? as usize;
        let count = u32_at(&bytes, exports).ok_or_else(|| format!("{name}: exports"))?;
        let mut entries = Vec::new();
        let mut skipped = Vec::new();
        for k in 0..count as usize {
            let at = exports + 4 + 12 * k;
            let (Some(offset), Some(record)) = (u32_at(&bytes, at), u32_at(&bytes, at + 4)) else {
                return Err(format!("{name}: export {k}"));
            };
            let record = record as usize;
            let event = u16_at(&bytes, record + 2).unwrap_or(0);
            let label: String = bytes
                .get(record + 4..)
                .unwrap_or(&[])
                .iter()
                .take_while(|&&byte| byte != 0)
                .map(|&byte| byte as char)
                .collect();
            let entry = 0x20 + offset as usize;
            let voices = usize::from(*bytes.get(entry).unwrap_or(&0));
            let code = u32_at(&bytes, entry + 4).unwrap_or(u32::MAX) as usize;
            let image = u32_at(&bytes, entry + 8).unwrap_or(u32::MAX) as usize;
            let size = u32_at(&bytes, entry + 12).unwrap_or(u32::MAX) as usize;
            let sane = code < bnkl
                && image < bnkl
                && size >= 0x28
                && image.saturating_add(size) <= bnkl
                && voices <= 16;
            let ops = if sane {
                decode_ops(&bytes, code)
            } else {
                Err("not a module".into())
            };
            match ops {
                Ok(ops) => {
                    let inputs = usize::from(bytes[image + 0x18 + 0x24]);
                    entries.push(Entry {
                        event,
                        name: label,
                        ops,
                        image,
                        size,
                        voices,
                        inputs,
                    });
                }
                Err(why) => skipped.push(format!("{label}: {why}")),
            }
        }
        Ok(Bank {
            name: name.to_string(),
            bytes,
            entries,
            patches,
            skipped,
        })
    }

    /// The entry that answers `event`.
    pub fn entry(&self, event: u16) -> Option<usize> {
        self.entries.iter().position(|entry| entry.event == event)
    }

    /// The entry named `name`.
    pub fn entry_named(&self, name: &str) -> Option<usize> {
        self.entries.iter().position(|entry| entry.name == name)
    }

    pub fn patch(&self, id: usize) -> Option<&Patch> {
        self.patches.get(id)?.as_ref()
    }

    pub fn patch_count(&self) -> usize {
        self.patches.iter().flatten().count()
    }

    /// Patch `id` as a voice plays it from its start: its samples, then
    /// `round` more past the loop's end if it has one, and whether the data
    /// ran out before its count (`soundsweep`).
    #[allow(dead_code)]
    pub fn decoded(&self, id: usize, round: usize) -> Option<(Vec<i16>, bool)> {
        let patch = self.patch(id)?;
        let whole = patch.looped.map_or(patch.count, |looped| looped.end + 1);
        let want = whole + patch.looped.map_or(0, |_| round);
        let Some(mut cursor) = Cursor::new(&self.bytes, patch) else {
            return Some((Vec::new(), true));
        };
        let mut samples = vec![cursor.sample()];
        while samples.len() < want && cursor.advance(&self.bytes, patch, false) {
            samples.push(cursor.sample());
        }
        let short = samples.len() < want;
        Some((samples, short))
    }

    /// The patches entry `entry`'s voices can start: each voice block's
    /// list, `(kind, patch)` a row (`soundsweep`).
    #[allow(dead_code)]
    pub fn entry_patches(&self, entry: usize) -> Vec<i32> {
        let Some(e) = self.entries.get(entry) else {
            return Vec::new();
        };
        let mut ids = Vec::new();
        for op in &e.ops {
            let Op::Call { import: 27, block } = *op else {
                continue;
            };
            let list = self.i32((e.image as i64 + BASE + i64::from(block) + 4) as usize);
            let list = list as u32 as usize;
            for row in 0..self.i32(list).clamp(0, 256) as usize {
                ids.push(self.i32(list + 8 + 12 * row));
            }
        }
        ids.sort_unstable();
        ids.dedup();
        ids
    }

    /// The bank file's bytes held.
    pub fn bytes(&self) -> usize {
        self.bytes.len()
    }

    fn u8(&self, at: usize) -> u8 {
        *self.bytes.get(at).unwrap_or(&0)
    }

    fn u16(&self, at: usize) -> u16 {
        u16_at(&self.bytes, at).unwrap_or(0)
    }

    fn i32(&self, at: usize) -> i32 {
        u32_at(&self.bytes, at).unwrap_or(0) as i32
    }

    fn f32(&self, at: usize) -> f32 {
        f32::from_bits(u32_at(&self.bytes, at).unwrap_or(0))
    }
}

// ---------------------------------------------------------------- voices

/// A patch playing.
#[derive(Clone, Debug)]
struct Playing {
    patch: usize,
    cursor: Cursor,
    /// The decoded points about the read, `[p-1, p0, p1, p2]`, the cursor two
    /// samples ahead of `p0`: the linear read takes `p0` and `p1`
    /// (`0x7337D0`); `p2` is read ahead, so a voice's end and its loop seams
    /// fall where they did under the cubic (`0x733388`, the read at quality
    /// 50 and over, which the game never sets).
    window: [f32; 4],
    /// The window's trailing points past the patch's end (zeros).
    pads: u8,
    frac: f64,
    done: bool,
    released: bool,
    pitch: i32,
    level: i32,
    level8: i32,
    pan: u16,
    /// The gains the last tick ended on, for the ramp.
    gains: [f32; 2],
    played: usize,
    /// Its slot's handle in the voice pool; none when the instance runs
    /// without one (the probes).
    slot: Option<u32>,
    /// Its last output frame, each side at its gain (the lane's `+4`, times
    /// `+0x3C` at the stop), and whether the carry has it already.
    last: [f32; 2],
    carried: bool,
}

/// The original's declick (`0x72886C`): a stopped voice's last output
/// taken away over the next block's first 16 frames at 16/17 down to 1/17
/// (the f32s at `0x7C6A20` down to `0x7C69E4`), the carry then zeroed.
pub const DECLICK: [f32; 16] = [
    f32::from_bits(1_064_366_321),
    f32::from_bits(1_063_379_426),
    f32::from_bits(1_062_392_531),
    f32::from_bits(1_061_405_636),
    f32::from_bits(1_060_418_741),
    f32::from_bits(1_059_431_846),
    f32::from_bits(1_058_444_951),
    f32::from_bits(1_057_458_056),
    f32::from_bits(1_055_977_713),
    f32::from_bits(1_054_003_923),
    f32::from_bits(1_052_030_133),
    f32::from_bits(1_050_056_343),
    f32::from_bits(1_047_589_105),
    f32::from_bits(1_043_641_525),
    f32::from_bits(1_039_200_497),
    f32::from_bits(1_030_811_889),
];

/// The lane stop (`0x728FD2`): a voice stopped, stolen, cut or ended
/// leaves its last output in `carry`, once; the next block takes it away
/// ([`DECLICK`], `0x7292BC` before the voices are mixed). Until 2026-10-20
/// the port cut its voices dead.
fn carry_out(carry: &mut [f32; 2], voice: &mut Playing) {
    if !voice.carried {
        carry[0] += voice.last[0];
        carry[1] += voice.last[1];
        voice.carried = true;
    }
}

/// `carry` taken away over the start of `out` (stereo pairs, the f32 sum),
/// as `0x72886C` does; `carry` zeroed.
pub fn declick(carry: &mut [f32; 2], out: &mut [f32]) {
    for (pair, c) in out.chunks_exact_mut(2).zip(DECLICK) {
        pair[0] += carry[0] * c;
        pair[1] += carry[1] * c;
    }
    *carry = [0.0; 2];
}

/// The mixer's resampler at quality 50 and over (`0x729DD2`), which the
/// game never sets (its quality is 25 for the whole run: `0x724A79`,
/// `0x728DEF`): the four-point cubic between `p0` and `p1` of `[p-1, p0,
/// p1, p2]` at `phase`, 16 bits times `0x7D1EFC`
/// ([`crate::aems::CUBIC_PHASE`]), in f32 as the original's SSE path
/// (`0x733460`, `0x733388`'s formula: N72's [`crate::aems::cubic`]). Kept
/// for N72's fixtures; the voices read through [`crate::aems::lerp32`].
/// From 2026-10-20 to the push's group 34 it was the voices' read, on N72's
/// misreading of `0x729DD2`'s branch.
#[cfg(test)]
#[inline]
pub fn cubic32(points: [f32; 4], phase: u32) -> f32 {
    let x = phase as f32 * crate::aems::CUBIC_PHASE;
    let [m, p0, p1, p2] = points;
    p0 + 0.5 * (p1 - m) * x
        + (m + 2.0 * p1 - 2.5 * p0 - 0.5 * p2) * x * x
        + 0.5 * (-m + 3.0 * p0 - 3.0 * p1 + p2) * x * x * x
}

impl Playing {
    /// Still in its slot: not stolen by another voice (`0x723E1E`).
    fn held_in(&self, pool: Option<&crate::voice_pool::Pool>) -> bool {
        match (self.slot, pool) {
            (Some(slot), Some(pool)) => pool.holds(slot),
            _ => true,
        }
    }

    fn gains(&self) -> [f32; 2] {
        let level = self.level.clamp(0, 32_767) as f32 / 32_767.0
            * (self.level8.clamp(0, 127) as f32 / 127.0);
        let angle = f32::from(self.pan) / 65_536.0 * std::f32::consts::TAU;
        let right = (angle.sin() + 1.0) * 0.5;
        [level * (1.0 - right).sqrt(), level * right.sqrt()]
    }
}

/// A module's instance: its memory, its voices, its random state.
pub struct Instance {
    pub entry: usize,
    memory: Vec<u8>,
    voices: Vec<Option<Playing>>,
    pub alive: bool,
    rng: u32,
    /// Accesses outside the memory, which a sound module never makes.
    pub faults: u32,
    /// Asked to stop: a module that does not end itself is ended after
    /// [`STOP_GRACE_TICKS`] (ours).
    stopping: bool,
    stopping_ticks: u32,
    /// The mixer's voice pool, lent for the instance's tick (N81); none, its
    /// voices take no slots.
    pub pool: Option<crate::voice_pool::Pool>,
    /// Its voices' last outputs as they stopped (`0x728FD2`), for the
    /// mixer's declick.
    carry: [f32; 2],
}

/// Ticks a stopped instance has to end itself (ours).
pub const STOP_GRACE_TICKS: u32 = 100;

/// A kept instance's image, bytes (ours, the arena's stand-in): the largest
/// image of the 142 module entries in the 94 banks a mixer is handed (every
/// bank under `SOUND/` but the engine thread's `*_ENG_MB_*`) is
/// `SKID_PAV_MB`'s `FX_SKID` at 2,844, rounded to 16 as `0x724792` rounds.
pub const IMAGE_KEPT: usize = 2_848;
/// A kept instance's voices: the most an entry has is 7 (`FX_SKID` in
/// `SKID_PAV_MB` and `SKID_PAV2_MB`).
pub const VOICES_KEPT: usize = 8;

impl Instance {
    /// An instance holding nothing, allocating nothing: what an ended one
    /// leaves in its place as it goes back to the pool.
    pub fn empty() -> Instance {
        Instance {
            entry: 0,
            memory: Vec::new(),
            voices: Vec::new(),
            alive: false,
            rng: 1,
            faults: 0,
            stopping: false,
            stopping_ticks: 0,
            pool: None,
            carry: [0.0; 2],
        }
    }

    /// An instance kept at the pool's sizes ([`IMAGE_KEPT`], [`VOICES_KEPT`]),
    /// made on the game thread.
    fn kept() -> Instance {
        let mut instance = Instance::empty();
        instance.memory.reserve_exact(IMAGE_KEPT);
        instance.voices.reserve_exact(VOICES_KEPT);
        instance
    }

    /// Whether it holds the kept sizes, so it can go back to the pool.
    fn is_kept(&self) -> bool {
        self.memory.capacity() >= IMAGE_KEPT && self.voices.capacity() >= VOICES_KEPT
    }

    /// The entry's image with `payload` on its inputs, in an instance of its
    /// own (the tests', and a start the kept pool cannot take).
    pub fn new(bank: &Bank, entry: usize, payload: &[i32], seed: u32) -> Option<Instance> {
        let e = bank.entries.get(entry)?;
        let mut instance = Instance::empty();
        instance.memory.reserve_exact(e.size);
        instance.voices.reserve_exact(e.voices);
        instance
            .start(bank, entry, payload, seed)
            .then_some(instance)
    }

    /// The instance restarted as the entry's (`0x721096`: the image cut,
    /// `0x7210AB`, and copied in, `0x71FECC`) with `payload` on its inputs,
    /// in the buffers it has: every field set afresh, so nothing of the
    /// sound it played before is left. False, and nothing changed, without
    /// the entry or its image.
    pub fn start(&mut self, bank: &Bank, entry: usize, payload: &[i32], seed: u32) -> bool {
        let Some(image) = bank
            .entries
            .get(entry)
            .and_then(|e| bank.bytes.get(e.image..e.image + e.size))
        else {
            return false;
        };
        // Every field named, so one added later is not left out.
        let Instance {
            entry: at,
            memory,
            voices,
            alive,
            rng,
            faults,
            stopping,
            stopping_ticks,
            pool,
            carry,
        } = self;
        *at = entry;
        memory.clear();
        memory.extend_from_slice(image);
        voices.clear();
        *alive = true;
        *rng = seed | 1;
        *faults = 0;
        *stopping = false;
        *stopping_ticks = 0;
        *pool = None;
        *carry = [0.0; 2];
        self.update(bank, payload);
        true
    }

    /// An event's update: its payload onto the inputs.
    pub fn update(&mut self, bank: &Bank, payload: &[i32]) {
        let inputs = bank.entries[self.entry].inputs;
        for (k, &value) in payload.iter().take(inputs).enumerate() {
            self.wr(0x28 + 4 * k as i32, value);
        }
    }

    /// The event stopped: `base + 0x10`, which import 0 reads and clears,
    /// and which a module ORs into its kill (the engine's `N46C`), so the
    /// instance ends at its next tick where the module says so.
    pub fn request_stop(&mut self) {
        self.wr(0x10, 1);
        self.stopping = true;
    }

    /// Stops every voice and ends the instance, each voice's last output
    /// carried (`0x723E1E` to `0x728FD2`).
    pub fn stop(&mut self) {
        for voice in self.voices.iter_mut().flatten() {
            carry_out(&mut self.carry, voice);
        }
        self.voices.clear();
        self.alive = false;
    }

    /// Voices whose slot another voice took, stopped where they stand, each
    /// carried (the steal `0x7250C8` through `0x723E1E`).
    pub fn drop_stolen(&mut self, pool: &crate::voice_pool::Pool) {
        for voice in self.voices.iter_mut().flatten() {
            if !voice.held_in(Some(pool)) {
                voice.done = true;
                carry_out(&mut self.carry, voice);
            }
        }
    }

    /// The voices' last outputs as they stopped since the last call.
    pub fn take_carry(&mut self) -> [f32; 2] {
        std::mem::take(&mut self.carry)
    }

    /// The slots of the voices still sounding.
    pub fn slots(&self, out: &mut Vec<u32>) {
        out.extend(
            self.voices
                .iter()
                .flatten()
                .filter(|voice| !voice.done)
                .filter_map(|voice| voice.slot),
        );
    }

    /// Voices sounding.
    pub fn sounding(&self) -> usize {
        self.voices
            .iter()
            .flatten()
            .filter(|voice| !voice.done)
            .count()
    }

    fn address(&mut self, at: i32, size: usize) -> Option<usize> {
        let address = BASE + i64::from(at);
        if address >= 0 && (address as usize) + size <= self.memory.len() {
            Some(address as usize)
        } else {
            self.faults += 1;
            None
        }
    }

    fn rd(&mut self, at: i32) -> i32 {
        match self.address(at, 4) {
            Some(a) => i32::from_le_bytes(self.memory[a..a + 4].try_into().unwrap()),
            None => 0,
        }
    }

    fn wr(&mut self, at: i32, value: i32) {
        if let Some(a) = self.address(at, 4) {
            self.memory[a..a + 4].copy_from_slice(&value.to_le_bytes());
        }
    }

    fn rdf(&mut self, at: i32) -> f32 {
        f32::from_bits(self.rd(at) as u32)
    }

    fn wrf(&mut self, at: i32, value: f32) {
        self.wr(at, value.to_bits() as i32);
    }

    fn rd8(&mut self, at: i32) -> u8 {
        match self.address(at, 1) {
            Some(a) => self.memory[a],
            None => 0,
        }
    }

    fn wr8(&mut self, at: i32, value: u8) {
        if let Some(a) = self.address(at, 1) {
            self.memory[a] = value;
        }
    }

    fn rd16(&mut self, at: i32) -> u16 {
        match self.address(at, 2) {
            Some(a) => u16::from_le_bytes([self.memory[a], self.memory[a + 1]]),
            None => 0,
        }
    }

    fn wr16(&mut self, at: i32, value: u16) {
        if let Some(a) = self.address(at, 2) {
            self.memory[a..a + 2].copy_from_slice(&value.to_le_bytes());
        }
    }

    fn random(&mut self) -> u32 {
        // xorshift32 (ours; `0x724903` is not reproduced).
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.rng = x;
        x
    }

    /// One tick of the module.
    pub fn tick(&mut self, bank: &Bank) {
        if !self.alive {
            return;
        }
        if self.stopping {
            self.stopping_ticks += 1;
            if self.stopping_ticks > STOP_GRACE_TICKS {
                self.stop();
                return;
            }
        }
        let (mut eax, mut ecx) = (0i32, 0i32);
        for index in 0..bank.entries[self.entry].ops.len() {
            match bank.entries[self.entry].ops[index] {
                Op::Call { import, block } => eax = self.call(bank, import, block),
                Op::Store(at) => self.wr(at, eax),
                Op::LoadEax(at) => eax = self.rd(at),
                Op::LoadEcx(at) => ecx = self.rd(at),
                Op::Add(at) => eax = eax.wrapping_add(self.rd(at)),
                Op::Sub(at) => eax = eax.wrapping_sub(self.rd(at)),
                Op::Imul(at) => eax = eax.wrapping_mul(self.rd(at)),
                Op::Min => {
                    if eax >= ecx {
                        eax = ecx;
                    }
                }
                Op::Max => {
                    if eax <= ecx {
                        eax = ecx;
                    }
                }
                Op::StoreByte(at, value) => self.wr8(at, value),
            }
            if !self.alive {
                break;
            }
        }
    }

    fn call(&mut self, bank: &Bank, import: u8, b: i32) -> i32 {
        match import {
            // 0x71FEEF: the message flag, read and cleared.
            0 => {
                let value = self.rd(b + 0x10);
                self.wr(b + 0x10, 0);
                value
            }
            1 => self.rd(b + 0x14),
            2 => self.rd(b + 0x18),
            3 => {
                let value = self.rd(b);
                self.wr(b, 0);
                value
            }
            // 0x71FF15: the instance ends.
            4 => {
                if self.rd(b + 0xC) != 0 {
                    self.stop();
                }
                0
            }
            // 0x7201FE: the input inside [lo, hi], else a stepped value
            // wrapping between them.
            6 => {
                let (x, lo, hi) = (self.rd(b + 0x14), self.rd(b), self.rd(b + 4));
                if x >= lo && x <= hi {
                    return x;
                }
                if self.rd(b + 0x10) > 0 {
                    let step = i32::from(self.rd8(b + 0xC) as i8);
                    let value = self.rd(b + 8).wrapping_add(step);
                    self.wr(b + 8, value);
                    if value > hi {
                        self.wr(b + 8, lo);
                    } else if value < lo {
                        self.wr(b + 8, hi);
                    }
                }
                self.rd(b + 8)
            }
            // 0x72023C: base + rand % range while triggered.
            7 => {
                if self.rd(b + 0xC) == 0 {
                    return self.rd(b + 8);
                }
                let range = self.rd(b + 4) as u32;
                let draw = self.random();
                let value =
                    self.rd(b)
                        .wrapping_add(if range == 0 { 0 } else { (draw % range) as i32 });
                self.wr(b + 8, value);
                value
            }
            8 => self.shuffle(b),
            // 0x720340: one pulse on entering [lo, hi], re-armed in the
            // second window.
            10 => {
                let x = self.rd(b + 0x14);
                if x >= self.rd(b) && x <= self.rd(b + 4) {
                    if self.rd8(b + 0x10) == 0 {
                        self.wr8(b + 0x10, 1);
                        self.wr8(b + 0x11, 1);
                        return 1;
                    }
                    self.wr8(b + 0x11, 0);
                    return 0;
                }
                if x >= self.rd(b + 8) && x <= self.rd(b + 0xC) {
                    self.wr8(b + 0x10, 0);
                }
                self.wr8(b + 0x11, 0);
                0
            }
            // 0x720376: one pulse a duration after its trigger.
            11 => {
                if self.rd(b + 8) != 0 {
                    self.wrf(b, 0.0);
                }
                let t = self.rdf(b);
                if !(t >= 0.0) {
                    self.wr8(b + 4, 0);
                    return 0;
                }
                if f64::from(self.rd(b + 0xC)) <= f64::from(t) {
                    self.wrf(b, -1.0);
                    self.wr8(b + 4, 1);
                    return 1;
                }
                self.wrf(b, (f64::from(TICK_MS) + f64::from(t)) as f32);
                self.wr8(b + 4, 0);
                0
            }
            // 0x7203BD: the first true condition's value, latched.
            12 => {
                let list = b + i32::from(self.rd16(b));
                let count = i32::from(self.rd8(b + 2));
                for i in 0..count {
                    if self.rd(list + 4 * i) != 0 {
                        let value = self.rd(b + 8 + 4 * i);
                        self.wr(b + 4, value);
                        break;
                    }
                }
                self.rd(b + 4)
            }
            // 0x7203EB: any input nonzero.
            13 => {
                let count = i32::from(self.rd8(b));
                i32::from((0..count).any(|i| self.rd(b + 4 + 4 * i) != 0))
            }
            14 => self.sequence(b),
            15 => self.lookup(bank, b),
            16 => self.delay(b),
            // 0x720684: input number `[b+4]`, 1-based.
            17 => {
                let index = self.rd(b + 4);
                if index > 0 && index <= i32::from(self.rd8(b)) {
                    self.rd(b + 4 + 4 * index)
                } else {
                    0
                }
            }
            // 0x72069E: the source into output `[b+4]`, the last one cleared.
            18 => {
                let previous = i32::from(self.rd16(b + 2) as i16);
                self.wr(b + 8 + 4 * previous, 0);
                let index = self.rd(b + 4);
                if index > 0 && index <= i32::from(self.rd8(b)) {
                    let value = self.rd(b + 8);
                    self.wr(b + 8 + 4 * index, value);
                    self.wr16(b + 2, index as u16);
                }
                self.rd(b + 0xC)
            }
            // 0x720738: a float times the product of the inputs.
            21 => {
                let count = i32::from(self.rd8(b));
                let mut product = f64::from(self.rd(b + 8));
                for i in 1..count {
                    product *= f64::from(self.rd(b + 8 + 4 * i));
                }
                fistp_f32(product * f64::from(self.rdf(b + 4)))
            }
            // 0x720784: the inputs' sum, wrapping.
            22 => {
                let count = i32::from(self.rd8(b));
                let mut sum = self.rd(b + 4);
                for i in 1..count {
                    sum = sum.wrapping_add(self.rd(b + 4 + 4 * i));
                }
                sum
            }
            // 0x7207BF.
            25 => {
                let divisor = self.rd(b + 4);
                if divisor == 0 {
                    0
                } else {
                    self.rd(b).wrapping_div(divisor)
                }
            }
            27 => self.voice(bank, b),
            28 => self.lfo(b),
            29 => self.glide(b),
            // 0x720FD1: the sum, capped.
            30 => {
                let count = i32::from(self.rd8(b));
                let mut sum = self.rd(b + 8);
                for i in 1..count {
                    sum = sum.wrapping_add(self.rd(b + 8 + 4 * i));
                }
                sum.min(self.rd(b + 4))
            }
            // 0x720FF8: max(a - b, floor).
            31 => self.rd(b + 4).wrapping_sub(self.rd(b + 8)).max(self.rd(b)),
            // 0x72100B: min(a b, cap).
            32 => self.rd(b + 8).wrapping_mul(self.rd(b + 4)).min(self.rd(b)),
            // 0x720767: a float times two inputs.
            35 => {
                let product = f64::from(self.rd(b + 8)) * f64::from(self.rd(b + 4));
                fistp_f32(product * f64::from(self.rdf(b)))
            }
            // 0x7200A2: the sweeteners' external object (not built).
            _ => 0,
        }
    }

    /// `0x72025F`: a shuffled draw from a list, not repeating across a pass.
    fn shuffle(&mut self, b: i32) -> i32 {
        let trigger = b + i32::from(self.rd16(b));
        if self.rd(trigger) == 0 {
            return self.rd(b + 0xC);
        }
        let start = u32::from(self.rd16(b + 8));
        let draw = self.random();
        let held = i32::from(self.rd8(b + 3) as i8);
        let range = (i32::from(self.rd16(b + 0xA)) - held - start as i32) as u32;
        let pick = if range == 0 {
            start
        } else {
            draw % range + start
        } as i32;
        let start = start as i32;
        if self.rd8(b + 2) == 1 {
            let item = self.rd8(b + 0x10 + pick);
            self.wr(b + 0xC, i32::from(item));
            let first = self.rd8(b + 0x10 + start);
            self.wr8(b + 0x10 + pick, first);
            self.wr8(b + 0x10 + start, item);
        } else {
            let item = self.rd16(b + 0x10 + 2 * pick);
            self.wr(b + 0xC, i32::from(item));
            let first = self.rd16(b + 0x10 + 2 * start);
            self.wr16(b + 0x10 + 2 * pick, first);
            self.wr16(b + 0x10 + 2 * start, item);
        }
        let value = self.rd(b + 0xC).wrapping_add(self.rd(b + 4));
        self.wr(b + 0xC, value);
        let next = self.rd16(b + 8).wrapping_add(1);
        self.wr16(b + 8, next);
        if next >= self.rd16(b + 0xA) {
            self.wr16(b + 8, 0);
            self.wr8(b + 3, 1);
        } else {
            self.wr8(b + 3, 0);
        }
        value
    }

    /// `0x72040F`: the segment's time and its step a tick.
    fn segment(&mut self, b: i32) {
        let index = i32::from(self.rd8(b + 3));
        let duration = self.rdf(b + 0x18 + 8 * index);
        self.wrf(b + 4, duration);
        let end = self.rdf(b + 0x1C + 8 * index);
        let step = (f64::from(end) - f64::from(self.rdf(b + 0xC))) / f64::from(duration)
            * f64::from(TICK_MS);
        self.wrf(b + 8, step as f32);
    }

    /// `0x720434`: a sequence of timed ramps, started by mode 1, jumped to its
    /// release by mode 3, held by 2, silent otherwise.
    fn sequence(&mut self, b: i32) -> i32 {
        let mode_at = b + i32::from(self.rd16(b));
        let mode = self.rd(mode_at);
        let previous = self.rd8(b + 2);
        if mode == 1 && previous == 0 {
            self.wr8(b + 3, 0);
            let initial = self.rd(b + 0x14);
            self.wr(b + 0xC, initial);
            self.segment(b);
        } else if mode == 3
            && previous != 3
            && i32::from(self.rd8(b + 3)) < i32::from(self.rd16(b + 0x12) as i16)
        {
            let release = self.rd8(b + 0x12);
            self.wr8(b + 3, release);
            self.segment(b);
        } else if mode == 1 || mode == 3 {
            let (index, count) = (self.rd8(b + 3), self.rd8(b + 0x10));
            if index < count {
                let left = f64::from(self.rdf(b + 4)) - f64::from(TICK_MS);
                self.wrf(b + 4, left as f32);
                if left > 0.0 {
                    let value = f64::from(self.rdf(b + 8)) + f64::from(self.rdf(b + 0xC));
                    self.wrf(b + 0xC, value as f32);
                } else {
                    let end = self.rdf(b + 0x1C + 8 * i32::from(index));
                    self.wrf(b + 0xC, end);
                    let next = index + 1;
                    self.wr8(b + 3, next);
                    if next < count {
                        self.segment(b);
                    } else {
                        self.wrf(b + 0xC, 0.0);
                    }
                }
            } else {
                self.wrf(b + 0xC, 0.0);
            }
        } else if mode != 2 {
            self.wrf(b + 0xC, 0.0);
        }
        let low = self.rd8(mode_at);
        self.wr8(b + 2, low);
        fistp(f64::from(self.rdf(b + 0xC)))
    }

    /// `0x7204F3`: a table in the bank at `[b]`, at input `[b+0xC]`, cached.
    fn lookup(&mut self, bank: &Bank, b: i32) -> i32 {
        let x = self.rd(b + 0xC);
        if x == self.rd(b + 4) {
            return self.rd(b + 8);
        }
        self.wr(b + 4, x);
        let table = self.rd(b) as u32 as usize;
        let kind = bank.u8(table);
        let count = i32::from(bank.u16(table + 2)).max(1);
        let (x0, x1) = (bank.i32(table + 4), bank.i32(table + 8));
        let scale = bank.f32(table + 0xC);
        let value = |i: i32| -> i32 {
            let i = i.clamp(0, count - 1) as usize;
            match kind {
                2 => i32::from(bank.u16(table + 0x10 + 2 * i) as i16),
                1 => i32::from(bank.u8(table + 0x10 + i) as i8),
                _ => bank.i32(table + 0x10 + 4 * i),
            }
        };
        let offset = (if x < x0 {
            x0
        } else if x > x1 {
            x1
        } else {
            x
        })
        .wrapping_sub(x0);
        let result = if scale == 1.0 {
            value(offset)
        } else {
            let position = f64::from(offset) * f64::from(scale);
            let stored = position as f32;
            let i = fistp_f32(position - 0.5);
            let fraction = f64::from(stored) - f64::from(i);
            let j = if i + 1 < count { i + 1 } else { count - 1 };
            let (v0, v1) = (f64::from(value(i)), f64::from(value(j)));
            fistp_f32((v1 - v0) * fraction + v0)
        };
        self.wr(b + 8, result);
        result
    }

    /// `0x7205F3`: a signal delayed by a time, through a ring.
    fn delay(&mut self, b: i32) -> i32 {
        let pair = b + i32::from(self.rd16(b));
        let time = self.rd(pair + 4);
        if time != self.rd(b + 8) {
            self.wr(b + 8, time);
            if self.rd(pair + 4) < 0 {
                self.wr(pair + 4, 0);
            }
            let ticks = fistp_f32(f64::from(self.rd(pair + 4)) / f64::from(TICK_MS));
            let length = i32::from(self.rd16(b + 2));
            let lag = if ticks >= length { length - 1 } else { ticks };
            let write = self.rd16(b + 6).wrapping_add(lag as u16);
            self.wr16(b + 4, write);
        }
        let length = self.rd16(b + 2);
        let mut write = self.rd16(b + 4);
        if write >= length {
            write = write.wrapping_sub(length);
            self.wr16(b + 4, write);
        }
        if self.rd16(b + 6) >= length {
            self.wr16(b + 6, 0);
        }
        let signal = self.rd(pair);
        self.wr(b + 0xC + 4 * i32::from(write), signal);
        let read = self.rd16(b + 6);
        let out = self.rd(b + 0xC + 4 * i32::from(read));
        self.wr16(b + 4, write.wrapping_add(1));
        self.wr16(b + 6, read.wrapping_add(1));
        out
    }

    /// `0x720E48`: sine, square, ramp or triangle at a period, ms.
    fn lfo(&mut self, b: i32) -> i32 {
        let period = self.rd(b + 8);
        if period <= 0 {
            return 0;
        }
        let increment = (f64::from(TICK_MS) / f64::from(period)) as f32;
        let amplitude = f64::from(self.rd(b + 0xC) as f32);
        let mut phase = self.rdf(b + 4);
        if !(1.0 > phase) {
            let mut wrapped = f64::from(phase);
            loop {
                wrapped -= 1.0;
                if wrapped < 1.0 {
                    break;
                }
            }
            phase = wrapped as f32;
            self.wrf(b + 4, phase);
        }
        let phase64 = f64::from(phase);
        let out = match self.rd8(b) {
            0 => {
                let index = fistp_f32(phase64 * 1024.0);
                let (quadrant, within) = ((index >> 8) & 3, (index & 0xFF) as usize);
                let sine = match quadrant {
                    0 => i32::from(SINE[within]),
                    1 => i32::from(SINE[256 - within]),
                    2 => -i32::from(SINE[within]),
                    _ => -i32::from(SINE[256 - within]),
                };
                f64::from(sine) * amplitude * (1.0 / 65_536.0)
            }
            1 => {
                if phase64 < 0.5 {
                    0.0
                } else {
                    amplitude
                }
            }
            2 => amplitude * phase64,
            _ => {
                if phase64 >= 0.5 {
                    (1.0 - phase64) * amplitude * 2.0
                } else {
                    amplitude * phase64 * 2.0
                }
            }
        };
        let advanced = f64::from(increment) + f64::from(self.rdf(b + 4));
        self.wrf(b + 4, advanced as f32);
        fistp_f32(out)
    }

    /// `0x720F32`: toward a target over a time, ms, at a speed (4,096 one).
    fn glide(&mut self, b: i32) -> i32 {
        let target = self.rd(b + 0x18);
        let goal = f64::from(target);
        let current = f64::from(self.rdf(b));
        if goal == current {
            return target;
        }
        if target != self.rd(b + 8) || self.rd(b + 0x10) != self.rd(b + 0xC) {
            let time = self.rd(b + 0x10);
            self.wr(b + 8, target);
            self.wr(b + 0xC, time);
            if time <= 0 {
                self.wrf(b, goal as f32);
                return target;
            }
            let rate = (goal - current) / f64::from(time) * f64::from(TICK_MS) * (1.0 / 4_096.0);
            self.wrf(b + 4, rate as f32);
        }
        let rate = f64::from(self.rdf(b + 4));
        let moved = f64::from(self.rd(b + 0x14)) * rate + f64::from(self.rdf(b));
        self.wrf(b, moved as f32);
        let past = if rate >= 0.0 {
            moved > goal
        } else {
            moved < goal
        };
        if past {
            self.wrf(b, goal as f32);
        }
        fistp(f64::from(self.rdf(b)))
    }

    /// `0x720C5A`: the voice has no sound.
    fn voice_reset(&mut self, b: i32) {
        self.wr8(b + 0x10, 0xFF);
        if self.rd8(b + 0xF) != 0 {
            let after = b + 0x1C + 12 * i32::from(self.rd8(b + 0xE));
            self.wr(after + 4, 0);
            self.wr(after, 0);
        }
    }

    /// The voice's parameters applied to its sound.
    fn voice_params(&mut self, b: i32, handle: usize, only_changed: bool) {
        let count = i32::from(self.rd8(b + 0xE));
        for j in 0..count {
            let param = b + 0x1C + 12 * j;
            let (kind, value) = (self.rd8(param), self.rd(param + 8));
            if only_changed && value == self.rd(param + 4) {
                continue;
            }
            self.wr(param + 4, value);
            let Some(Some(voice)) = self.voices.get_mut(handle) else {
                continue;
            };
            match kind {
                0 => voice.pitch = value.clamp(0, 0xFFFF),
                2 => voice.level = value.clamp(0, 32_767),
                3 => voice.pan = value as u16,
                8 => voice.level8 = value.clamp(0, 32_767) >> 8,
                _ => {}
            }
        }
    }

    /// `0x720D57`: the voice's state machine.
    fn voice(&mut self, bank: &Bank, b: i32) -> i32 {
        let wanted = self.rd(b + 0x18).clamp(0, 2);
        let current = i32::from(self.rd8(b + 0xC) as i8);
        if wanted != current {
            let kind = self.rd8(b + 0x10) as i8;
            let handle = self.rd(b + 8);
            if wanted == 0 {
                if kind >= 0 {
                    if let Some(slot) = self.voices.get_mut(handle.max(0) as usize) {
                        if let Some(mut voice) = slot.take() {
                            carry_out(&mut self.carry, &mut voice);
                        }
                    }
                    self.voice_reset(b);
                }
            } else if wanted == 1 {
                if kind >= 0 {
                    // 0x720BE7: the pitch and level again.
                    self.voice_params(b, handle.max(0) as usize, false);
                } else if !(current == 2 && self.rd8(b + 0xD) == 1) {
                    let list = self.rd(b + 4) as u32 as usize;
                    let count = bank.i32(list);
                    let wanted_sample = self.rd(b + 0x14);
                    let pick = if wanted_sample >= count {
                        count - 1
                    } else {
                        wanted_sample.max(0)
                    };
                    let item = list + 4 + 12 * pick.max(0) as usize;
                    let kind = bank.u8(item);
                    self.wr8(b + 0x10, kind);
                    let handle = self.voice_start(bank, b, bank.i32(item + 4));
                    self.wr(b + 8, handle);
                    if handle < 0 {
                        self.voice_reset(b);
                    }
                }
            } else if kind >= 0 {
                if let Some(Some(voice)) = self.voices.get_mut(handle.max(0) as usize) {
                    voice.released = true;
                }
            }
            self.wr8(b + 0xD, current as u8);
            self.wr8(b + 0xC, wanted as u8);
        }
        let mut result = wanted;
        if wanted == 1 && (self.rd8(b + 0x10) as i8) >= 0 {
            result = self.voice_update(bank, b);
        }
        if (self.rd8(b + 0x10) as i8) < 0 {
            result = 0;
        }
        result
    }

    /// `0x720B5B`: patch `id` started with the voice's parameters.
    fn voice_start(&mut self, bank: &Bank, b: i32, id: i32) -> i32 {
        let Some(patch) = usize::try_from(id).ok().and_then(|id| bank.patch(id)) else {
            return -1;
        };
        let Some(cursor) = Cursor::new(&bank.bytes, patch) else {
            return -1;
        };
        // `0x729764`: one slot at the patch's priority; refused, the start
        // fails (-9) and the module resets its voice.
        let slot = match self.pool.as_mut() {
            Some(pool) => match pool.take(1, patch.priority) {
                Ok(handle) => Some(handle),
                Err(_) => return -1,
            },
            None => None,
        };
        let first = f32::from(cursor.sample());
        let mut cursor = cursor;
        let mut pads = 0u8;
        let mut fetch = |cursor: &mut Cursor| {
            if pads == 0 && cursor.advance(&bank.bytes, patch, false) {
                f32::from(cursor.sample())
            } else {
                pads += 1;
                0.0
            }
        };
        let second = fetch(&mut cursor);
        let third = fetch(&mut cursor);
        let playing = Playing {
            patch: id as usize,
            cursor,
            // No history before the first sample: it stands for its own
            // (ours).
            window: [first, first, second, third],
            pads,
            frac: 0.0,
            done: false,
            released: false,
            pitch: PITCH_ONE,
            level: 32_767,
            level8: 127,
            pan: 0,
            gains: [0.0; 2],
            played: 0,
            slot,
            last: [0.0; 2],
            carried: false,
        };
        let handle = match self.voices.iter().position(Option::is_none) {
            Some(free) => {
                self.voices[free] = Some(playing);
                free
            }
            None => {
                self.voices.push(Some(playing));
                self.voices.len() - 1
            }
        };
        self.voice_params(b, handle, false);
        if let Some(Some(voice)) = self.voices.get_mut(handle) {
            voice.gains = voice.gains();
        }
        handle as i32
    }

    /// `0x720C7C`: 1 while the sound plays, the changed parameters applied
    /// and the position given; 0 once it has ended.
    fn voice_update(&mut self, bank: &Bank, b: i32) -> i32 {
        let handle = self.rd(b + 8);
        let pool = self.pool.as_ref();
        let playing = usize::try_from(handle)
            .ok()
            .and_then(|h| self.voices.get(h))
            .and_then(Option::as_ref)
            .map(|voice| !voice.done && voice.held_in(pool))
            .unwrap_or(false);
        if !playing {
            if let Some(slot) = usize::try_from(handle)
                .ok()
                .and_then(|h| self.voices.get_mut(h))
            {
                if let Some(mut voice) = slot.take() {
                    carry_out(&mut self.carry, &mut voice);
                }
            }
            self.voice_reset(b);
            return 0;
        }
        let handle = handle as usize;
        self.voice_params(b, handle, true);
        if self.rd8(b + 0xF) != 0 {
            // The words after the parameters: the time left, 0 on a loop,
            // and the time played, in ms at the patch's own rate (1,000 over
            // the rate as an f32, each product stored as an f32 and then
            // rounded). A one-shot module frees itself when the time left
            // reaches 0 (the stitch banks' `N1E8`).
            let after = b + 0x1C + 12 * i32::from(self.rd8(b + 0xE));
            let timing = self
                .voices
                .get(handle)
                .and_then(Option::as_ref)
                .and_then(|voice| {
                    let patch = bank.patch(voice.patch)?;
                    Some((
                        voice.played,
                        patch.count,
                        patch.looped.is_some(),
                        patch.rate,
                    ))
                });
            if let Some((played, count, looped, rate)) = timing {
                let scale = f64::from(1_000.0f32 / rate.max(1) as f32);
                let ms = |samples: f64| fistp(f64::from((samples * scale) as f32));
                self.wr(after + 4, ms(played as f64));
                let left = if looped {
                    0
                } else {
                    ms(count.saturating_sub(played) as f64)
                };
                self.wr(after, left);
            }
        }
        1
    }

    /// The patches its voices play now (`soundsweep`).
    #[allow(dead_code)]
    pub fn patches(&self) -> impl Iterator<Item = usize> + '_ {
        self.voices.iter().flatten().map(|voice| voice.patch)
    }

    /// The instance's voices over one tick, added into `out` (stereo pairs).
    pub fn mix(&mut self, bank: &Bank, out: &mut [f32]) {
        let mut block = Vec::new();
        self.mix_at(bank, out, 1.0, &mut block);
    }

    /// [`Self::mix`] at `level` on top of the voices' own (item 91), each
    /// voice made in `block` first (MIX G8): the original's linear read
    /// between its window's `p0` and `p1` at its step (`0x7337D0`, the
    /// quality 25's, [`crate::aems::lerp32`]) on the 16-bit phase the lane
    /// keeps (`0x72D2FB`), then its pan gains, a change ramped over the first
    /// 16 frames (`0x728957`, [`crate::engine_audio::ramp`]) and held, into
    /// the f32 sum. Until 2026-10-20 each frame was f64, interpolated
    /// linearly, its gain ramped across the whole tick with a division a
    /// frame, and cast to i32 twice: 0.35 ms a voice a tick at 444 MHz; from
    /// then to the push's group 34 the read was the cubic (`0x733388`), on
    /// N72's misreading of `0x729DD2`.
    pub fn mix_at(&mut self, bank: &Bank, out: &mut [f32], level: f32, block: &mut Vec<f32>) {
        let level = level.max(0.0);
        let frames = out.len() / 2;
        for slot in self.voices.iter_mut() {
            let Some(voice) = slot else {
                continue;
            };
            if voice.done {
                continue;
            }
            let Some(patch) = bank.patch(voice.patch) else {
                voice.done = true;
                carry_out(&mut self.carry, voice);
                continue;
            };
            let step = f64::from(voice.pitch) / f64::from(PITCH_ONE) * f64::from(patch.rate)
                / f64::from(OUTPUT_RATE);
            block.clear();
            while block.len() < frames {
                // The lane's 16-bit fraction in the top half of the word, as
                // `0x72D2FB` hands it to the interpolator (`shl eax,0x10`).
                let phase = (voice.frac * 65_536.0) as u32;
                block.push(crate::aems::lerp32(
                    voice.window[1],
                    voice.window[2],
                    phase << 16,
                ));
                voice.frac += step;
                while voice.frac >= 1.0 {
                    voice.frac -= 1.0;
                    voice.played += 1;
                    // `p1` already past the end: the next `p0` would be.
                    if voice.pads >= 2 {
                        voice.done = true;
                        break;
                    }
                    let next = if voice.pads == 0
                        && voice.cursor.advance(&bank.bytes, patch, voice.released)
                    {
                        f32::from(voice.cursor.sample())
                    } else {
                        // Its end: down to 0 (`0x729309` to `0x7292AC`,
                        // the lane stop), the little left of it carried.
                        voice.pads += 1;
                        0.0
                    };
                    let [_, a, b, c] = voice.window;
                    voice.window = [a, b, c, next];
                }
                if voice.done {
                    break;
                }
            }
            let (from, to) = (voice.gains, voice.gains());
            let to = [to[0] * level, to[1] * level];
            let from = [from[0] * level, from[1] * level];
            let ramped = block.len().min(16);
            for (frame, (pair, value)) in out.chunks_exact_mut(2).zip(block.iter()).enumerate() {
                let (left, right) = if frame < ramped {
                    (
                        crate::engine_audio::ramp(from[0], to[0], frame),
                        crate::engine_audio::ramp(from[1], to[1], frame),
                    )
                } else {
                    (to[0], to[1])
                };
                pair[0] += value * left;
                pair[1] += value * right;
            }
            if let Some(value) = block.last() {
                let n = block.len() - 1;
                let gain = if n < 16 {
                    [
                        crate::engine_audio::ramp(from[0], to[0], n),
                        crate::engine_audio::ramp(from[1], to[1], n),
                    ]
                } else {
                    to
                };
                voice.last = [value * gain[0], value * gain[1]];
            }
            voice.gains = voice.gains();
            if voice.done {
                carry_out(&mut self.carry, voice);
            }
        }
    }
}

// ---------------------------------------------------------------- mixer

/// The bank slots a level can be set for (`car_sounds::slot`'s, and room).
pub const LEVEL_SLOTS: usize = 16;

/// Who holds the voice pool's slots (the push's group 54, ours: the pool at
/// 64 of 64 in runs 0200 to 0212, nothing saying which sounds fill it).
/// Each bank slot's instance voices, by `car_sounds::slot`'s numbers: 0
/// GEAR, 1 TURBO, 2 SWEETENER, 3 NITROUS, 4 SKID, 5 COLLISION, 6 WHOOSH, 7
/// MISC, 8 ROAD, 9 WIND, 10 TRAFFIC, 11 ENVIRONMENT, 12 MAIN, 13 SPARK, 14
/// WEATHER; then the streams, the soundtrack's two, and the other sources'
/// voices held by count ([`Mixer::set_held`]): the engine's Ginsu streams at
/// 101, the player's and the racers' AEMS voices at 100, the front end's
/// samples at 90. They sum to the pool's slots in use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Holders {
    pub banks: [u8; LEVEL_SLOTS],
    pub streams: u8,
    pub music: u8,
    pub ginsu: u8,
    pub engine: u8,
    pub front_end: u8,
}

impl Holders {
    fn rest(&self) -> [u8; 5] {
        [
            self.streams,
            self.music,
            self.ginsu,
            self.engine,
            self.front_end,
        ]
    }

    pub fn total(&self) -> usize {
        self.banks
            .iter()
            .chain(&self.rest())
            .map(|&n| usize::from(n))
            .sum()
    }

    /// The sound line's field: `s{slot}:{n}` for each bank slot holding
    /// any, then the rest always; `-` for an empty pool.
    pub fn line(&self) -> String {
        if self.total() == 0 {
            return "-".to_string();
        }
        let mut line = String::new();
        for (slot, &n) in self.banks.iter().enumerate().filter(|(_, &n)| n > 0) {
            line.push_str(&format!("s{slot}:{n} "));
        }
        line.push_str(&format!(
            "streams:{} music:{} ginsu:{} engine:{} fe:{}",
            self.streams, self.music, self.ginsu, self.engine, self.front_end
        ));
        line
    }
}

/// The largest payload an event carries (the engine's 26).
pub const PAYLOAD_MAX: usize = 32;

/// An event's fields.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Payload {
    pub words: [i32; PAYLOAD_MAX],
    pub len: usize,
}

impl Payload {
    pub fn new(words: &[i32]) -> Payload {
        let mut payload = Payload {
            words: [0; PAYLOAD_MAX],
            len: words.len().min(PAYLOAD_MAX),
        };
        payload.words[..payload.len].copy_from_slice(&words[..payload.len]);
        payload
    }

    pub fn as_slice(&self) -> &[i32] {
        &self.words[..self.len]
    }
}

/// What the game asks of the mixer.
pub enum Command {
    /// A bank into slot `slot` (none takes it out, with its instances).
    Bank {
        slot: usize,
        bank: Option<std::sync::Arc<Bank>>,
    },
    /// An event started: bank `slot`'s entry for `event`.
    Start {
        handle: u32,
        slot: usize,
        event: u16,
        payload: Payload,
    },
    Update {
        handle: u32,
        payload: Payload,
    },
    /// The event stopped: the module asked to end (`base + 0x10`).
    Stop {
        handle: u32,
    },
    /// The instance cut where it stands.
    Kill {
        handle: u32,
    },
    /// A decoded stream played once to its end, centred, at `level` (0 to
    /// 1): the game's streamed effects (`nis_audio`, item 128), which are
    /// no bank's.
    Stream {
        handle: u32,
        samples: std::sync::Arc<Vec<i16>>,
        rate: u32,
        level: f32,
    },
    /// The soundtrack's tap (item 170, `music_tap`), pulled every tick
    /// at its own gain; `None` takes it out.
    Music {
        tap: Option<std::sync::Arc<crate::music_tap::Tap>>,
    },
}

/// A stream playing (`Command::Stream`).
struct Streaming {
    handle: u32,
    /// Its slot in the voice pool, at 101 (N81).
    slot: Option<u32>,
    samples: std::sync::Arc<Vec<i16>>,
    /// Source samples an output frame.
    step: f64,
    position: f64,
    /// Each side's gain: the voices' pan law at the centre.
    gain: f32,
    /// Its last output, for the carry when it stops (`0x728FD2`).
    last: f32,
}

impl Streaming {
    /// Its seconds to go at the output rate.
    fn left(&self) -> f32 {
        ((self.samples.len() as f64 - self.position).max(0.0)
            / (self.step * f64::from(OUTPUT_RATE))) as f32
    }

    /// Mixes into `out`'s stereo pairs; false once past its last sample
    /// (what it last gave is carried). The read is the original's linear
    /// for a stream (`0x7231D4` to `0x729DA2`, `0x7337D0` at quality 25), on
    /// an f64 phase where the original's has 16 bits.
    fn mix(&mut self, out: &mut [f32]) -> bool {
        for pair in out.chunks_exact_mut(2) {
            let index = self.position as usize;
            let Some(&s0) = self.samples.get(index) else {
                return false;
            };
            let s1 = self.samples.get(index + 1).copied().unwrap_or(0);
            let frac = (self.position - index as f64) as f32;
            let (a, b) = (f32::from(s0), f32::from(s1));
            let value = (a + (b - a) * frac) * self.gain;
            pair[0] += value;
            pair[1] += value;
            self.last = value;
            self.position += self.step;
        }
        (self.position as usize) < self.samples.len()
    }
}

/// What the sound thread lets go of, handed back to the game's thread to be
/// freed there ([`SoundBus::sweep`]; ours, the push's group 34): whatever
/// the game thread made, the game thread frees. The original frees nothing
/// on its mixer's thread either: its objects go back to the library's own
/// arena (`0x724894`), a bank's unload is the game's (`0x7211AB`, from
/// `0x480D20` and `0x480EB0`) and a reverb program's the game's too
/// (`0x4632C0`, `0x721A3C`). Each is held only to be dropped there.
#[allow(dead_code)]
pub enum Retired {
    /// A bank replaced in its slot (`Command::Bank`), its only copy.
    Bank(std::sync::Arc<Bank>),
    /// A stream's samples, ended, killed or refused (`Command::Stream`).
    Samples(std::sync::Arc<Vec<i16>>),
    /// The soundtrack's tap replaced (`Command::Music`).
    Tap(std::sync::Arc<crate::music_tap::Tap>),
    /// An instance past the kept sizes, or with the pool full.
    Instance(Instance),
}

/// The hand-back's room: what a sound tick lets go of before the game
/// sweeps it (a frame or two).
pub const RETIRED_KEPT: usize = 64;

/// Every bank and instance, run a tick at a time.
pub struct Mixer {
    banks: Vec<Option<std::sync::Arc<Bank>>>,
    instances: Vec<(u32, usize, Instance)>,
    /// The kept instances not playing (the push's group 34, ours: the
    /// arena's stand-in, `0x724792`), made on the game thread by
    /// [`Mixer::with_kept`]; a start takes one, an end gives it back.
    spare: Vec<Instance>,
    /// What this mixer let go of, for the game to free ([`Retired`]).
    retired: Vec<Retired>,
    /// Starts the kept pool could not take (none spare, or an entry past
    /// [`IMAGE_KEPT`] or [`VOICES_KEPT`]), and hand-backs past
    /// [`RETIRED_KEPT`]: each an allocation on the sound thread.
    pub kept_misses: u32,
    streams: Vec<Streaming>,
    /// The handle whose streams are a source of their own ([`Mixer::
    /// mix_apart`]), 0 for none, with its hold and its last outputs.
    apart: u32,
    apart_hold: crate::engine_audio::Hold,
    apart_carry: [f32; 2],
    /// The soundtrack's tap and where the mixer is in it: a source of the
    /// one sum of its own, pulled by [`Mixer::mix_music`] whatever this
    /// mixer's hold.
    music: Option<(
        std::sync::Arc<crate::music_tap::Tap>,
        crate::music_tap::Resampler,
    )>,
    /// The music's tick before it joins the sum, for its own peak.
    music_scratch: Vec<f32>,
    /// The streams set apart, the same way.
    apart_scratch: Vec<f32>,
    seed: u32,
    /// The tick's f32 sum, stereo pairs (MIX G8, the original's one f32
    /// sum a speaker, `0x7292BC`..`0x729573`).
    scratch: Vec<f32>,
    /// One voice's block before its gains (MIX G8).
    block: Vec<f32>,
    /// Each bank slot's level on top of the original's mix (item 91, ours);
    /// 1 where none is set.
    pub levels: [f32; LEVEL_SLOTS],
    /// Starts refused (no bank, no entry).
    pub refused: u32,
    /// The last of them, its bank slot and event (ours, for the log).
    refused_last: Option<(usize, u16)>,
    /// The bus held and let go, a fade at each edge (item 139).
    pub hold: crate::engine_audio::Hold,
    /// The original's 64 voices (N81, `voice_pool`): every bank voice and
    /// stream takes its channels here, the lowest priority stolen first.
    pub pool: crate::voice_pool::Pool,
    /// The soundtrack's two channels in the pool.
    music_slot: Option<u32>,
    /// The other sources' voices held here, each slot with its priority,
    /// and how many of each priority they sound ([`Mixer::set_held`]).
    held_slots: Vec<(u32, i32)>,
    held_wanted: [(i32, u8); 3],
    /// The last rendered tick's largest magnitude at the bus's volume,
    /// before the one clip (MIX G5).
    pub peak: f32,
    /// The pool's steals as the bus last counted them, for the steals a
    /// window (MIX G5).
    stolen_seen: u32,
    /// The stopped voices' last outputs, each speaker's, for the next
    /// block's declick (`0x8B490C`, [`declick`]).
    carry: [f32; 2],
    /// Buffers kept from tick to tick so the audio thread allocates nothing
    /// (MIX G7): the commands taken, the live slots, the handles.
    commands: Vec<Command>,
    live: Vec<u32>,
    pub handles_buf: Vec<u32>,
    /// Each stream's handle and seconds to go, for [`SoundBus::stream_left`].
    pub left_buf: Vec<(u32, f32)>,
}

/// The player's AEMS voices' priority: tag 6 of every `CAR` patch
/// (`n81_patch_census_spec.json`, the 82 `ENG_MB` banks).
pub const ENGINE_PRIORITY: i32 = 100;
/// The front end's samples' priority: tag 6 of every patch of `FE` and
/// `GLOBAL`'s `PlayFrontEndSample` and `PlayCommonSample` banks.
pub const FRONT_END_PRIORITY: i32 = 90;

impl Default for Mixer {
    /// No kept instances: the tests' mixer.
    fn default() -> Self {
        Mixer::with_kept(0)
    }
}

/// The streams a mixer has room for before it grows.
const STREAMS_KEPT: usize = 8;

/// `instance`, ended, back to the kept pool when it holds the kept sizes
/// and the pool has room; else onto the hand-back, a miss when that has no
/// room left.
fn put_back(
    spare: &mut Vec<Instance>,
    retired: &mut Vec<Retired>,
    misses: &mut u32,
    instance: Instance,
) {
    if instance.is_kept() && spare.len() < spare.capacity() {
        spare.push(instance);
    } else {
        hand_back(retired, misses, Retired::Instance(instance));
    }
}

/// `what` onto the hand-back; a miss when it has no room and grows.
fn hand_back(retired: &mut Vec<Retired>, misses: &mut u32, what: Retired) {
    if retired.len() == retired.capacity() {
        *misses += 1;
    }
    retired.push(what);
}

impl Mixer {
    /// A mixer with `count` kept instances (the push's group 34, ours), made
    /// here on the game's thread before the sound thread starts, with room
    /// for that many instances playing, [`STREAMS_KEPT`] streams, the pool's
    /// [`crate::voice_pool::VOICES`] held slots and every bank slot, so its
    /// ticks grow nothing.
    pub fn with_kept(count: usize) -> Mixer {
        let mut spare = Vec::with_capacity(count);
        spare.extend((0..count).map(|_| Instance::kept()));
        let mut banks = Vec::with_capacity(LEVEL_SLOTS);
        banks.resize_with(LEVEL_SLOTS, || None);
        Mixer {
            banks,
            instances: Vec::with_capacity(count),
            spare,
            retired: Vec::with_capacity(RETIRED_KEPT),
            kept_misses: 0,
            streams: Vec::with_capacity(STREAMS_KEPT),
            music: None,
            music_scratch: Vec::with_capacity(2 * TICK_FRAMES),
            apart_scratch: Vec::with_capacity(2 * TICK_FRAMES),
            apart: 0,
            apart_hold: crate::engine_audio::Hold::default(),
            apart_carry: [0.0; 2],
            seed: 0,
            scratch: Vec::with_capacity(2 * TICK_FRAMES),
            block: Vec::with_capacity(TICK_FRAMES),
            levels: [1.0; LEVEL_SLOTS],
            refused: 0,
            refused_last: None,
            hold: crate::engine_audio::Hold::default(),
            pool: crate::voice_pool::Pool::default(),
            music_slot: None,
            held_slots: Vec::with_capacity(crate::voice_pool::VOICES),
            held_wanted: [
                (crate::voice_pool::STREAM_PRIORITY, 0),
                (ENGINE_PRIORITY, 0),
                (FRONT_END_PRIORITY, 0),
            ],
            peak: 0.0,
            stolen_seen: 0,
            carry: [0.0; 2],
            commands: Vec::with_capacity(256),
            live: Vec::with_capacity(crate::voice_pool::VOICES),
            handles_buf: Vec::with_capacity(256),
            left_buf: Vec::with_capacity(8),
        }
    }

    pub fn apply(&mut self, command: Command) {
        match command {
            Command::Bank { slot, bank } => {
                if self.banks.len() <= slot {
                    self.banks.resize_with(slot + 1, || None);
                }
                self.retire(|_, s| s == slot);
                // The old bank's only copy goes back to the game, which
                // unloads banks (`0x7211AB`).
                if let Some(old) = std::mem::replace(&mut self.banks[slot], bank) {
                    hand_back(&mut self.retired, &mut self.kept_misses, Retired::Bank(old));
                }
            }
            Command::Start {
                handle,
                slot,
                event,
                payload,
            } => {
                self.retire(|h, _| h == handle);
                let refused = self.refused;
                let Some(bank) = self.banks.get(slot).and_then(Option::as_ref) else {
                    self.refused += 1;
                    self.refused_last = Some((slot, event));
                    return;
                };
                let Some(entry) = bank.entry(event) else {
                    self.refused += 1;
                    self.refused_last = Some((slot, event));
                    return;
                };
                self.seed = self
                    .seed
                    .wrapping_mul(1_664_525)
                    .wrapping_add(1_013_904_223);
                // `0x721096`: the image cut from the arena and copied in; a
                // kept instance when it fits, else one of its own, a miss.
                let fits = bank.entries[entry].size <= IMAGE_KEPT
                    && bank.entries[entry].voices <= VOICES_KEPT;
                match fits.then(|| self.spare.pop()).flatten() {
                    Some(mut instance) => {
                        if instance.start(bank, entry, payload.as_slice(), self.seed) {
                            self.instances.push((handle, slot, instance));
                        } else {
                            self.spare.push(instance);
                            self.refused += 1;
                        }
                    }
                    None => {
                        self.kept_misses += 1;
                        match Instance::new(bank, entry, payload.as_slice(), self.seed) {
                            Some(instance) => self.instances.push((handle, slot, instance)),
                            None => self.refused += 1,
                        }
                    }
                }
                if self.refused != refused {
                    self.refused_last = Some((slot, event));
                }
            }
            Command::Update { handle, payload } => {
                for (h, slot, instance) in self.instances.iter_mut() {
                    if *h == handle {
                        if let Some(bank) = self.banks.get(*slot).and_then(Option::as_ref) {
                            instance.update(bank, payload.as_slice());
                        }
                    }
                }
            }
            Command::Stop { handle } => {
                for (h, _, instance) in self.instances.iter_mut() {
                    if *h == handle {
                        instance.request_stop();
                    }
                }
            }
            Command::Kill { handle } => {
                self.retire(|h, _| h == handle);
                self.retire_streams(handle);
            }
            Command::Stream {
                handle,
                samples,
                rate,
                level,
            } => {
                self.retire_streams(handle);
                if rate == 0 || samples.is_empty() {
                    self.refused += 1;
                    hand_back(
                        &mut self.retired,
                        &mut self.kept_misses,
                        Retired::Samples(samples),
                    );
                    return;
                }
                // `0x7231D4`: one slot a channel at 101 (`0x7232C0`).
                let slot = match self.pool.take(1, crate::voice_pool::STREAM_PRIORITY) {
                    Ok(handle) => Some(handle),
                    Err(_) => {
                        hand_back(
                            &mut self.retired,
                            &mut self.kept_misses,
                            Retired::Samples(samples),
                        );
                        return;
                    }
                };
                self.streams.push(Streaming {
                    handle,
                    slot,
                    samples,
                    step: f64::from(rate) / f64::from(OUTPUT_RATE),
                    position: 0.0,
                    gain: level.clamp(0.0, 1.0) * std::f32::consts::FRAC_1_SQRT_2,
                    last: 0.0,
                });
            }
            Command::Music { tap } => {
                if let Some(slot) = self.music_slot.take() {
                    self.pool.release(slot);
                }
                // The soundtrack's stereo stream: two slots at 101.
                let mut tap = tap;
                if tap.is_some() {
                    match self.pool.take(2, crate::voice_pool::STREAM_PRIORITY) {
                        Ok(handle) => self.music_slot = Some(handle),
                        Err(_) => {
                            if let Some(refused) = tap.take() {
                                hand_back(
                                    &mut self.retired,
                                    &mut self.kept_misses,
                                    Retired::Tap(refused),
                                );
                            }
                        }
                    }
                }
                let new = tap.map(|tap| (tap, crate::music_tap::Resampler::default()));
                // The tap it replaces goes back to the game, which let its
                // own copy go first or still holds it.
                if let Some((old, _)) = std::mem::replace(&mut self.music, new) {
                    hand_back(&mut self.retired, &mut self.kept_misses, Retired::Tap(old));
                }
            }
        }
    }

    /// The voices the one sum's other sources sound, held in this mixer's
    /// pool by their counts (N81): the player's engine's (`engine_audio`:
    /// its Ginsu streams at 101, its AEMS voices and the racers' at 100) and
    /// the front end's mixer's (its samples at 90). Set by the sound thread
    /// each tick from the sources themselves (MIX G7); until 2026-10-21 the
    /// game sent them as a command a frame, read off two other threads.
    pub fn set_held(&mut self, streams: u8, engine: u8, front_end: u8) {
        self.held_wanted[0].1 = streams;
        self.held_wanted[1].1 = engine;
        self.held_wanted[2].1 = front_end;
    }

    /// The instances `which` picks (by handle and bank slot) taken out,
    /// their voices' last outputs carried (`0x723E1E` to `0x728FD2`), each
    /// moved out whole and back to the pool (`0x71FF15` giving its image back,
    /// `0x720029` to `0x724894`), the others' order kept (N81's steals read
    /// it).
    fn retire(&mut self, which: impl Fn(u32, usize) -> bool) {
        let mut carry = self.carry;
        let Mixer {
            instances,
            spare,
            retired,
            kept_misses,
            ..
        } = self;
        instances.retain_mut(|(h, s, instance)| {
            if !which(*h, *s) {
                return true;
            }
            instance.stop();
            let out = instance.take_carry();
            carry[0] += out[0];
            carry[1] += out[1];
            let ended = std::mem::replace(instance, Instance::empty());
            put_back(spare, retired, kept_misses, ended);
            false
        });
        self.carry = carry;
    }

    /// The stream at `index` taken out, the order of the rest kept, its last
    /// output carried and its samples back to the game.
    fn end_stream(&mut self, index: usize) {
        let stream = self.streams.remove(index);
        let carry = if self.is_apart(stream.handle) {
            &mut self.apart_carry
        } else {
            &mut self.carry
        };
        carry[0] += stream.last;
        carry[1] += stream.last;
        hand_back(
            &mut self.retired,
            &mut self.kept_misses,
            Retired::Samples(stream.samples),
        );
    }

    /// The streams of `handle` taken out, their last outputs carried.
    fn retire_streams(&mut self, handle: u32) {
        let mut index = 0;
        while index < self.streams.len() {
            if self.streams[index].handle == handle {
                self.end_stream(index);
            } else {
                index += 1;
            }
        }
    }

    /// Whether the event's instance, or the stream, still runs.
    pub fn alive(&self, handle: u32) -> bool {
        self.instances
            .iter()
            .any(|(h, _, instance)| *h == handle && instance.alive)
            || self.streams.iter().any(|stream| stream.handle == handle)
    }

    /// `handle`'s stream's seconds to go, none when it has no stream.
    pub fn stream_left(&self, handle: u32) -> Option<f32> {
        self.streams
            .iter()
            .find(|stream| stream.handle == handle)
            .map(Streaming::left)
    }

    /// Each stream's handle and seconds to go, into [`Self::left_buf`].
    pub fn streams_left_into(&mut self) {
        self.left_buf.clear();
        self.left_buf.extend(
            self.streams
                .iter()
                .map(|stream| (stream.handle, stream.left())),
        );
    }

    /// The handles still running, into [`Self::handles_buf`].
    pub fn handles_into(&mut self) {
        self.handles_buf.clear();
        self.handles_buf
            .extend(self.instances.iter().map(|(h, _, _)| *h));
        self.handles_buf
            .extend(self.streams.iter().map(|stream| stream.handle));
    }

    /// The handles still running.
    pub fn handles(&self) -> Vec<u32> {
        self.instances
            .iter()
            .map(|(h, _, _)| *h)
            .chain(self.streams.iter().map(|stream| stream.handle))
            .collect()
    }

    pub fn instances(&self) -> usize {
        self.instances.len()
    }

    /// Each running instance: its handle, its bank's slot, its entry there
    /// and itself (`soundsweep`).
    #[allow(dead_code)]
    pub fn playing(&self) -> impl Iterator<Item = (u32, usize, usize, &Instance)> + '_ {
        self.instances
            .iter()
            .map(|(handle, slot, instance)| (*handle, *slot, instance.entry, instance))
    }

    /// Voices sounding, a stream one.
    pub fn voices(&self) -> usize {
        self.instances
            .iter()
            .map(|(_, _, i)| i.sounding())
            .sum::<usize>()
            + self.streams.len()
    }

    /// The pool's slots each owner holds this tick ([`Holders`]), counted
    /// by what the pool still holds, so a stolen voice is not counted with
    /// its thief; allocates nothing (MIX G7).
    pub fn holders(&self, out: &mut Holders) {
        let pool = &self.pool;
        let held = |slot: Option<u32>| slot.is_some_and(|slot| pool.holds(slot));
        let count = |n: usize| n.min(usize::from(u8::MAX)) as u8;
        *out = Holders::default();
        for (_, slot, instance) in &self.instances {
            let voices = instance
                .voices
                .iter()
                .flatten()
                .filter(|voice| !voice.done && held(voice.slot))
                .count();
            if let Some(total) = out.banks.get_mut(*slot) {
                *total = total.saturating_add(count(voices));
            }
        }
        out.streams = count(
            self.streams
                .iter()
                .filter(|stream| held(stream.slot))
                .count(),
        );
        out.music = if held(self.music_slot) { 2 } else { 0 };
        let by_priority = |k: usize| {
            let priority = self.held_wanted[k].0;
            count(
                self.held_slots
                    .iter()
                    .filter(|&&(slot, p)| p == priority && pool.holds(slot))
                    .count(),
            )
        };
        out.ginsu = by_priority(0);
        out.engine = by_priority(1);
        out.front_end = by_priority(2);
    }

    /// Other threads' slots brought to what they sound: one request a
    /// voice, as each module voice makes its own; a slot stolen is asked for
    /// again (the module's voice restarting), though the other thread plays
    /// its voice on regardless (ours).
    fn hold_others(&mut self) {
        let pool = &self.pool;
        self.held_slots.retain(|(slot, _)| pool.holds(*slot));
        for (priority, wanted) in self.held_wanted {
            let wanted = usize::from(wanted);
            let mut held = self
                .held_slots
                .iter()
                .filter(|(_, p)| *p == priority)
                .count();
            while held > wanted {
                let at = self
                    .held_slots
                    .iter()
                    .rposition(|(_, p)| *p == priority)
                    .unwrap();
                let (slot, _) = self.held_slots.remove(at);
                self.pool.release(slot);
                held -= 1;
            }
            while held < wanted {
                match self.pool.take(1, priority) {
                    Ok(handle) => {
                        self.held_slots.push((handle, priority));
                        held += 1;
                    }
                    Err(_) => break,
                }
            }
        }
    }

    /// One tick: every module run, then its voices mixed into `out`, a
    /// [`TICK_FRAMES`] of stereo pairs, at `volume`, and the music at its
    /// own gain, through its one clip, the original's (N35).
    pub fn render(&mut self, out: &mut [i16], volume: f32) {
        self.mix(out.len(), volume);
        let mut mixed = std::mem::take(&mut self.scratch);
        if self.mix_music(&mut mixed).is_some() {
            self.peak = mixed
                .iter()
                .fold(0.0f32, |most, sample| most.max(sample.abs()));
        }
        self.scratch = mixed;
        saturate(&self.scratch, 1.0, out);
    }

    /// One tick of `samples` (stereo pairs) into the mixer's f32 sum, its
    /// share of the one sum (MIX G7), unclipped: every module run, then its
    /// voices mixed at `volume`; [`Mixer::peak`] its largest magnitude. The
    /// music is not in it ([`Mixer::mix_music`]).
    pub fn mix(&mut self, samples: usize, volume: f32) {
        self.scratch.clear();
        self.scratch.resize(samples, 0.0);
        let mut scratch = std::mem::take(&mut self.scratch);
        let mut block = std::mem::take(&mut self.block);
        // One backend block (`0x721E14`), then the engine's slots.
        self.pool.tick();
        self.hold_others();
        // Every module first, its voices taking slots as they start and
        // stealing as the original's do; then every voice still in its slot
        // mixed, so one stolen this block by a later module is not heard.
        for (_, slot, instance) in self.instances.iter_mut() {
            let Some(bank) = self.banks.get(*slot).and_then(Option::as_ref) else {
                instance.alive = false;
                continue;
            };
            instance.pool = Some(std::mem::replace(
                &mut self.pool,
                crate::voice_pool::Pool::new(0),
            ));
            instance.tick(bank);
            if let Some(pool) = instance.pool.take() {
                self.pool = pool;
            }
        }
        // The voices the modules stopped and the steals carried, then the
        // block's declick before any voice is mixed (`0x7292BC`).
        for (_, _, instance) in self.instances.iter_mut() {
            if instance.alive {
                instance.drop_stolen(&self.pool);
            } else {
                instance.stop();
            }
            let out = instance.take_carry();
            self.carry[0] += out[0];
            self.carry[1] += out[1];
        }
        declick(&mut self.carry, &mut scratch);
        for (_, slot, instance) in self.instances.iter_mut() {
            if !instance.alive {
                continue;
            }
            let Some(bank) = self.banks.get(*slot).and_then(Option::as_ref) else {
                continue;
            };
            let level = self.levels.get(*slot).copied().unwrap_or(1.0);
            instance.mix_at(bank, &mut scratch, level, &mut block);
            // The voices that ended in the mix, for the next block.
            let out = instance.take_carry();
            self.carry[0] += out[0];
            self.carry[1] += out[1];
        }
        // The ended instances back to the pool, moved out whole, the rest in
        // their order (N81's steals read it).
        let Mixer {
            instances,
            spare,
            retired,
            kept_misses,
            ..
        } = self;
        instances.retain_mut(|(_, _, instance)| {
            if instance.alive {
                return true;
            }
            let ended = std::mem::replace(instance, Instance::empty());
            put_back(spare, retired, kept_misses, ended);
            false
        });
        let mut index = 0;
        while index < self.streams.len() {
            if self.is_apart(self.streams[index].handle) || self.streams[index].mix(&mut scratch) {
                index += 1;
            } else {
                self.end_stream(index);
            }
        }
        // The slots of voices that ended this block, or whose instance did,
        // free for the next.
        let mut live = std::mem::take(&mut self.live);
        live.clear();
        for (_, _, instance) in &self.instances {
            instance.slots(&mut live);
        }
        live.extend(self.streams.iter().filter_map(|stream| stream.slot));
        live.extend(self.music_slot);
        live.extend(self.held_slots.iter().map(|(slot, _)| *slot));
        self.pool.keep_only(&live);
        self.live = live;
        // The effects at the bus's volume: full while the mix maps are
        // wired, each voice's channel carrying its options (N35, no option
        // twice); Sound Effects under Master's curve without them, and for
        // the front end's sounds, which no channel carries (ours). The music
        // has its own (MIX G9: the options' own, as the original's music
        // channel). Until 2026-10-20 the bus's volume scaled the music too,
        // its gain divided back up and silent at Effects 0; until the push's
        // group 33 it was Master times Effects over the maps' channels.
        let volume = volume.max(0.0);
        if volume != 1.0 {
            for sample in scratch.iter_mut() {
                *sample *= volume;
            }
        }
        // The sum's peak before the clip, for the run log (MIX G5).
        self.peak = scratch
            .iter()
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        self.scratch = scratch;
        self.block = block;
    }

    fn is_apart(&self, handle: u32) -> bool {
        self.apart != 0 && handle == self.apart
    }

    /// The streams of the handle set apart ([`SoundBus::hold_apart`]) added
    /// into `out` at `volume`, under a hold of their own: the career's
    /// speech, which the original pauses in one menu and not with the world
    /// (`0x4810F0`, `music_runtime::Overlay::holds_speech`). Their voices
    /// stay in the pool with the rest.
    pub fn mix_apart(&mut self, out: &mut [f32], volume: f32, held: bool) {
        let silent =
            self.apart_carry == [0.0; 2] && !self.streams.iter().any(|s| self.is_apart(s.handle));
        if silent || !self.apart_hold.renders(held) {
            self.apart_hold.finish_f32(held, &mut [], 2);
            return;
        }
        let mut speech = std::mem::take(&mut self.apart_scratch);
        speech.clear();
        speech.resize(out.len(), 0.0);
        declick(&mut self.apart_carry, &mut speech);
        let mut index = 0;
        while index < self.streams.len() {
            if !self.is_apart(self.streams[index].handle) || self.streams[index].mix(&mut speech) {
                index += 1;
            } else {
                self.end_stream(index);
            }
        }
        self.apart_hold.finish_f32(held, &mut [&mut speech[..]], 2);
        let volume = volume.max(0.0);
        for (total, value) in out.iter_mut().zip(&speech) {
            *total += value * volume;
        }
        self.apart_scratch = speech;
    }

    /// The soundtrack's tick added into `out`, the one sum's stereo pairs
    /// (MIX G7): a source of its own, at its own gain (MIX G9) and under its
    /// own hold, the director's (the tap's: the pause menu, a movie, a
    /// load), never the effects' (the world's), so a shop's front end
    /// music plays while the world is held. Its largest magnitude, none
    /// without a tap. Until 2026-10-21 it was summed inside the effects'
    /// tick and their hold silenced it in every shop and menu.
    pub fn mix_music(&mut self, out: &mut [f32]) -> Option<f32> {
        let (tap, resampler) = self.music.as_mut()?;
        let mut music = std::mem::take(&mut self.music_scratch);
        music.clear();
        music.resize(out.len(), 0.0);
        tap.mix(resampler, &mut music, OUTPUT_RATE);
        let peak = music
            .iter()
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        for (total, value) in out.iter_mut().zip(&music) {
            *total += value;
        }
        self.music_scratch = music;
        Some(peak)
    }
}

/// Options > Audio > Audio Mode (`0x83AA50`): Mono when set. The original
/// asks its sound library for output 1, mono, or 2, stereo (`0x721681`,
/// `0x724CD0`) at its start and its restarts; the Vita's port stays stereo
/// and each pair takes the half of both, the game's sum and the movies'
/// alike. Set by the game's thread, read by the sound threads.
static MONO: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Audio Mode from the settings (`pause_menu::Key::AudioMode`, Mono 0).
pub fn set_mono(mono: bool) {
    MONO.store(mono, std::sync::atomic::Ordering::Relaxed);
}

pub fn mono() -> bool {
    MONO.load(std::sync::atomic::Ordering::Relaxed)
}

/// Audio Mode's Mono on a sum of stereo pairs: each channel the mean of
/// both, so a sound panned to one side comes from both at half.
pub fn downmix(mixed: &mut [f32]) {
    for pair in mixed.chunks_exact_mut(2) {
        let mean = 0.5 * (pair[0] + pair[1]);
        pair[0] = mean;
        pair[1] = mean;
    }
}

/// [`downmix`] on 16-bit stereo pairs, the movies' sound.
pub fn downmix_i16(out: &mut [i16]) {
    for pair in out.chunks_exact_mut(2) {
        let mean = ((i32::from(pair[0]) + i32::from(pair[1])) / 2) as i16;
        pair[0] = mean;
        pair[1] = mean;
    }
}

/// The original's last step (N35, `0x729309` to its converter): the voices'
/// sum at `volume` rounded to the nearest, ties to even, and saturated to
/// 16 bits once; no compressor and no division by the voices.
pub fn saturate(mixed: &[f32], volume: f32, out: &mut [i16]) {
    for (sample, value) in out.iter_mut().zip(mixed.iter()) {
        *sample = crate::engine_audio::clip(value * volume);
    }
}

/// The most a sample of the sum may be after [`Limiter::run`]: one under
/// the 16 bits' end, so a held peak is not counted as clipped.
pub const LIMIT: f32 = 32766.0;
/// The frames a gain falls over ahead of a peak it can see in its tick:
/// 1 ms at [`OUTPUT_RATE`].
const LIMIT_ATTACK_FRAMES: f32 = 48.0;
/// The frames a gain takes back to 1 from 0: 0.2 s.
const LIMIT_RELEASE_FRAMES: f32 = 9600.0;

/// The sum's hold under full scale (ours, items 91 and 144; runs 0461 to
/// 0475: 2 to 1,251 samples a window past the 16 bits at the race starts,
/// to +5.3 dBFS, heard). The original saturates its sum and so does the
/// port ([`saturate`]); this turns the sum down for the moment it would
/// pass [`LIMIT`], both sides alike, and leaves every sample of a sum that
/// stays under it as it was, bit for bit. The gain falls over a
/// millisecond ahead of a peak in the same tick and comes back over 0.2 s
/// at most.
pub struct Limiter {
    /// The gain the last tick ended at.
    gain: f32,
    /// The tick's gain a frame, kept so the sound thread allocates nothing.
    need: Vec<f32>,
}

impl Default for Limiter {
    fn default() -> Self {
        Limiter {
            gain: 1.0,
            need: Vec::with_capacity(TICK_FRAMES),
        }
    }
}

impl Limiter {
    /// One tick of stereo pairs held under [`LIMIT`]: the frames turned
    /// down and the least gain among them (1 with none).
    pub fn run(&mut self, mixed: &mut [f32]) -> (u32, f32) {
        let peak = mixed
            .iter()
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        if peak <= LIMIT && self.gain >= 1.0 {
            return (0, 1.0);
        }
        self.need.clear();
        self.need.extend(mixed.chunks_exact(2).map(|pair| {
            let most = pair[0].abs().max(pair[1].abs());
            if most > LIMIT {
                LIMIT / most
            } else {
                1.0
            }
        }));
        // The fall ahead of each peak, from the tick's end back.
        let attack = 1.0 / LIMIT_ATTACK_FRAMES;
        for at in (0..self.need.len().saturating_sub(1)).rev() {
            self.need[at] = self.need[at].min(self.need[at + 1] + attack);
        }
        let release = 1.0 / LIMIT_RELEASE_FRAMES;
        let mut gain = self.gain;
        let (mut limited, mut least) = (0u32, 1.0f32);
        for (pair, need) in mixed.chunks_exact_mut(2).zip(self.need.iter()) {
            gain = (gain + release).min(1.0).min(*need);
            if gain < 1.0 {
                pair[0] *= gain;
                pair[1] *= gain;
                limited += 1;
                least = least.min(gain);
            }
        }
        self.gain = gain;
        (limited, least)
    }
}

#[cfg(test)]
mod tests {
    /// A sum under full scale leaves the limiter as it came, and a sum past
    /// it comes out under the 16 bits' end with no sample clipped.
    #[test]
    fn the_limiter_holds_the_sum_under_full_scale() {
        let mut limiter = super::Limiter::default();
        let quiet: Vec<f32> = (0..1920)
            .map(|at| ((at as f32) * 0.37).sin() * 32766.0)
            .collect();
        let mut mixed = quiet.clone();
        assert_eq!(limiter.run(&mut mixed), (0, 1.0));
        assert!(mixed
            .iter()
            .zip(&quiet)
            .all(|(a, b)| a.to_bits() == b.to_bits()));
        // +5.3 dBFS, run 0465's peak, for 2 ms in the tick's middle.
        let mut loud = quiet.clone();
        for sample in &mut loud[900..1092] {
            *sample = if *sample < 0.0 { -60_300.0 } else { 60_300.0 };
        }
        let (limited, least) = limiter.run(&mut loud);
        assert!(
            limited >= 96 && least < 0.55 && least > 0.54,
            "{limited} {least}"
        );
        let mut out = vec![0i16; loud.len()];
        super::saturate(&loud, 1.0, &mut out);
        assert!(out.iter().all(|&s| s != i16::MAX && s != i16::MIN));
        assert!(loud.iter().all(|s| s.abs() <= super::LIMIT + 0.01));
        // The frames well before the peak are untouched: the fall is the
        // last millisecond's.
        assert!(loud[..700].iter().zip(&quiet).all(|(a, b)| a == b));
    }

    /// The gain comes back to 1 within 0.2 s and the sum is then its own
    /// again, bit for bit.
    #[test]
    fn the_limiter_lets_go() {
        let mut limiter = super::Limiter::default();
        let mut loud = vec![65_532.0f32; 1920];
        let (_, least) = limiter.run(&mut loud);
        assert!((least - 0.5).abs() < 1e-4);
        let quiet = vec![1000.0f32; 1920];
        let mut ticks = 0;
        loop {
            let mut mixed = quiet.clone();
            let (limited, _) = limiter.run(&mut mixed);
            ticks += 1;
            if limited == 0 {
                assert!(mixed.iter().all(|&s| s == 1000.0));
                break;
            }
            assert!(mixed.iter().all(|&s| s <= 1000.0 && s >= 499.0));
        }
        // Half the way back: 4,800 frames, five ticks of 960, and the sixth
        // untouched.
        assert_eq!(ticks, 6);
    }

    /// Audio Mode's Mono: each pair the mean of its two, a side's sound at
    /// half on both.
    #[test]
    fn mono_takes_the_half_of_both_sides() {
        let mut mixed = [1.0f32, 0.0, -0.5, 0.5, 0.25, 0.75];
        super::downmix(&mut mixed);
        assert_eq!(mixed, [0.5, 0.5, 0.0, 0.0, 0.5, 0.5]);
        let mut out = [32767i16, -32768, 1000, 0];
        super::downmix_i16(&mut out);
        assert_eq!(out, [0, 0, 500, 500]);
    }

    use super::*;

    const SOUND: &str = "../nfsu2/SOUND";

    fn bank(path: &str) -> Option<Bank> {
        let bytes = std::fs::read(format!("{SOUND}/{path}")).ok()?;
        Some(Bank::parse(path, bytes).expect(path))
    }

    /// The push's group 54: the pool's holders at a new peak, each owner's
    /// slots summing to the slots in use: two instances on two bank slots,
    /// the soundtrack's two, and the Ginsu's and the engine's held by count;
    /// taken once, then nothing.
    #[test]
    fn the_pool_names_its_holders_at_its_peak() {
        let (Some(wind), Some(traffic)) = (
            bank("IG_GLOBAL/WIND_00_MB.abk"),
            bank("IG_GLOBAL/WIND_00_MB.abk"),
        ) else {
            return;
        };
        let event = wind.entries[wind.entry_named("FX_WIND").unwrap()].event;
        let payload = [16_384; 7];
        let mut mixer = Mixer::with_kept(2);
        for (slot, bank) in [(4, wind), (10, traffic)] {
            mixer.apply(Command::Bank {
                slot,
                bank: Some(std::sync::Arc::new(bank)),
            });
            mixer.apply(Command::Start {
                handle: slot as u32,
                slot,
                event,
                payload: Payload::new(&payload),
            });
        }
        mixer.apply(Command::Music {
            tap: Some(crate::music_tap::Tap::new()),
        });
        mixer.set_held(2, 5, 0);
        let bus = SoundBus::default();
        let mut sum = vec![0.0f32; 2 * TICK_FRAMES];
        for _ in 0..100 {
            bus.tick_into(&mut mixer, &mut sum, false);
            if mixer.instances.iter().all(|(_, _, i)| i.sounding() > 0) {
                break;
            }
        }
        // A tick past the window's peak stores them.
        bus.stats[4].store(0, std::sync::atomic::Ordering::Relaxed);
        bus.tick_into(&mut mixer, &mut sum, false);
        let mut now = Holders::default();
        mixer.holders(&mut now);
        assert_eq!(now.total(), mixer.pool.active());
        let holders = bus.take_holders();
        assert_eq!(holders, now);
        assert!(holders.banks[4] > 0 && holders.banks[10] > 0, "{holders:?}");
        assert_eq!(
            (
                holders.streams,
                holders.music,
                holders.ginsu,
                holders.engine,
                holders.front_end
            ),
            (0, 2, 2, 5, 0)
        );
        let line = holders.line();
        assert!(line.starts_with("s4:"), "{line}");
        assert!(
            line.ends_with("streams:0 music:2 ginsu:2 engine:5 fe:0"),
            "{line}"
        );
        assert_eq!(bus.take_holders(), Holders::default());
        assert_eq!(Holders::default().line(), "-");
    }

    /// A start with no bank to play from is named in the line by its slot
    /// and its event, not only counted.
    #[test]
    fn a_refused_start_is_named() {
        let output = Output::new(crate::engine_audio::VOLUME_MAX);
        let mut sum = Sum::default();
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        output.tick(&mut sum, &mut out);
        assert!(!output.report_line(None).contains("last refused"));
        output.effects.send(&mut vec![Command::Start {
            handle: 1,
            slot: 13,
            event: 0x2D15,
            payload: Payload::new(&[0]),
        }]);
        output.tick(&mut sum, &mut out);
        let line = output.report_line(None);
        assert!(line.contains(" refused 1 "), "{line}");
        assert!(line.contains("  last refused s13:0x2D15"), "{line}");
    }

    /// MIX G5, G7: the one line keeps the bus's older fields where they
    /// were, the sound thread's timing in them, and adds each source's
    /// render: the effects', the front end's and the engine's.
    #[test]
    fn the_one_line_keeps_the_bus_fields_and_adds_each_source() {
        let output = Output::new(crate::engine_audio::VOLUME_MAX);
        let mut sum = Sum::default();
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        output.tick(&mut sum, &mut out);
        let line = output.report_line(None);
        assert!(
            line.starts_with("instances 0 voices 0 refused 0 ticks 1  pool peak 0 of "),
            "{line}"
        );
        assert!(line.contains(" late 0 clipped 0  render mean "), "{line}");
        assert!(
            line.contains("dry 0 peak -inf dBFS voices at peak 0 steals 0  effects render mean "),
            "{line}"
        );
        assert!(
            line.contains("  front end instances 0 voices 0 render mean "),
            "{line}"
        );
        assert!(
            line.contains(" voices at peak 0  music render mean 0.00 ms p99 "),
            "{line}"
        );
        assert!(
            line.ends_with(
                "  engine none  kept misses 0 front end 0  holders -  limited 0 frames least gain 0.0 dB"
            ),
            "{line}"
        );
        output.tick(&mut sum, &mut out);
        let voice = crate::engine_audio::EngineVoice::new(800.0, 7_000.0);
        voice.timing.record(0, 3_000, 21_333, &[]);
        voice.note_racers(3, true);
        let line = output.report_line(Some(&voice));
        assert!(line.contains("  engine render mean 3.00 ms p99 "), "{line}");
        assert!(
            line.ends_with(
                "racers 3 lock misses 1 ring dry 0 least ahead -  kept misses 0 front end 0  holders -  limited 0 frames least gain 0.0 dB"
            ),
            "{line}"
        );
    }

    /// A stream of `value` throughout, played once at the port's rate,
    /// centred at its full level.
    fn steady(handle: u32, value: i16) -> Command {
        Command::Stream {
            handle,
            samples: std::sync::Arc::new(vec![value; 480_000]),
            rate: OUTPUT_RATE,
            level: 1.0,
        }
    }

    /// What [`steady`] gives a side.
    fn centred(value: i16) -> f32 {
        f32::from(value) * std::f32::consts::FRAC_1_SQRT_2
    }

    /// MIX G7: the sources summed in f32 and clamped once (`0x72CAC7`): the
    /// engine and the effects at 0.6 of full scale each, in phase, hold
    /// under 32,767 and never wrap; the engine past full scale against the effects
    /// in opposition comes back in range, which a clip a source (each port
    /// clipped alone, until 2026-10-21) could not give.
    #[test]
    fn two_sources_at_0_6_clamp_once() {
        let side = 0.6 * 32_767.0f32;
        let level = (side / std::f32::consts::FRAC_1_SQRT_2).round() as i16;
        let run = |engine: f32, effects: i16| {
            let output = Output::new(crate::engine_audio::VOLUME_MAX);
            let mut sum = Sum::default();
            output.effects.send(&mut vec![steady(1, effects)]);
            let grain = vec![engine; crate::engine_audio::GRAIN_FRAMES];
            output.engine.push(&grain, &grain);
            output.engine.push(&grain, &grain);
            output.engine.set_active(true);
            let mut out = vec![0i16; 2 * TICK_FRAMES];
            output.tick(&mut sum, &mut out);
            (out, engine + centred(effects))
        };
        let (out, want) = run(side, level);
        assert!(want > 1.19 * 32_767.0, "{want}");
        // Past full scale the sum is held just under it, never wrapped and
        // never at the 16 bits' end (the limiter, 2026-12-27; until then
        // every sample was 32,767).
        assert!(
            out.iter().all(|&s| s == 32_766 || s == 32_765),
            "{}",
            out[0]
        );
        let (out, want) = run(2.0 * side, -level);
        assert!((want - side).abs() < 1.0, "{want}");
        assert!(
            out.iter().all(|&s| s == crate::engine_audio::clip(want)),
            "{} for {want}",
            out[0]
        );
        assert!(
            (f32::from(out[0]) - (32_767.0 - side)).abs() > 1_000.0,
            "not clipped a source first"
        );
    }

    /// MIX G7: the front end plays through a held world: the effects' own
    /// hold fades them out over a tick and silences them after, the front
    /// end's sound going on at its level in the same sum; let go, the
    /// effects come back from where they stood.
    #[test]
    fn the_front_end_plays_through_a_held_world() {
        let output = Output::new(crate::engine_audio::VOLUME_MAX);
        let mut sum = Sum::default();
        output.effects.send(&mut vec![steady(1, 10_000)]);
        output.front_end.send(&mut vec![steady(2, 5_000)]);
        let both = crate::engine_audio::clip(centred(5_000) + centred(10_000));
        let front = crate::engine_audio::clip(centred(5_000));
        let last = 2 * TICK_FRAMES - 1;
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (both, both));
        output.effects.set_paused(true);
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (both, front), "the effects fade out");
        for _ in 0..3 {
            output.tick(&mut sum, &mut out);
            assert!(out.iter().all(|&s| s == front));
        }
        assert!(output.effects.is_alive(1), "held where it stood");
        output.effects.set_paused(false);
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (front, both), "and back in");
    }

    /// The career's line set apart plays on while the world is held, at its
    /// level and with no edge, and ends there: a shop's notice was held
    /// under the shop until it was left or the next one cut it. Its own hold
    /// (the pause menu's) fades it out and keeps its place, and a cut under
    /// it leaves nothing for later.
    #[test]
    fn a_line_set_apart_plays_through_a_held_world() {
        let output = Output::new(crate::engine_audio::VOLUME_MAX);
        let mut sum = Sum::default();
        let line = |ticks: usize| Command::Stream {
            handle: 7,
            samples: std::sync::Arc::new(vec![5_000i16; ticks * TICK_FRAMES]),
            rate: OUTPUT_RATE,
            level: 1.0,
        };
        output.effects.hold_apart(7, false);
        output.effects.send(&mut vec![steady(1, 10_000), line(20)]);
        let speech = crate::engine_audio::clip(centred(5_000));
        let both = crate::engine_audio::clip(centred(5_000) + centred(10_000));
        let last = 2 * TICK_FRAMES - 1;
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (both, both));
        output.effects.set_paused(true);
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (both, speech), "the world fades out");
        for _ in 0..5 {
            output.tick(&mut sum, &mut out);
            assert!(out.iter().all(|&s| s == speech), "{:?}", &out[..4]);
        }
        let left = output.effects.stream_left(7).unwrap();
        assert!((left - 13.0 * 0.02).abs() < 1e-3, "{left}");
        // The pause menu's hold: faded out, its place kept, and back.
        output.effects.hold_apart(7, true);
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (speech, 0));
        let left = output.effects.stream_left(7);
        output.tick(&mut sum, &mut out);
        assert!(out.iter().all(|&s| s == 0));
        assert_eq!(output.effects.stream_left(7), left);
        output.effects.hold_apart(7, false);
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (0, speech));
        // It ends with the world still held.
        for _ in 0..20 {
            output.tick(&mut sum, &mut out);
        }
        assert!(!output.effects.is_alive(7) && output.effects.is_alive(1));
        // Cut under the hold: its last output's declick there, no click as
        // the world comes back.
        output.effects.send(&mut vec![line(20)]);
        output.tick(&mut sum, &mut out);
        output.effects.send(&mut vec![Command::Kill { handle: 7 }]);
        output.tick(&mut sum, &mut out);
        assert!(out[0] > 0 && out[last] == 0);
        output.tick(&mut sum, &mut out);
        assert!(out.iter().all(|&s| s == 0));
        output.effects.set_paused(false);
        output.tick(&mut sum, &mut out);
        assert_eq!(out[0], 0);
    }

    /// MIX G7: the soundtrack is a source of its own with its own hold, the
    /// director's (the tap's): the effects held (a shop, the car lot, the
    /// pause menu) fade out and leave it playing, at its level and with no
    /// edge; the tap held takes it away whatever the effects do. Until the
    /// review of 2026-10-21 it was summed inside the effects' tick, and a
    /// shop's front end music was never heard.
    #[test]
    fn the_music_plays_through_a_held_world() {
        let output = Output::new(crate::engine_audio::VOLUME_MAX);
        let mut sum = Sum::default();
        let tap = crate::music_tap::Tap::new();
        tap.flush();
        tap.set_gain(1.0);
        tap.push(&vec![8_000i16; 2 * crate::music_tap::SOURCE_RATE as usize]);
        output.effects.send(&mut vec![
            Command::Music {
                tap: Some(std::sync::Arc::clone(&tap)),
            },
            steady(1, 10_000),
        ]);
        let both = crate::engine_audio::clip(8_000.0 + centred(10_000));
        let last = 2 * TICK_FRAMES - 1;
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        for _ in 0..2 {
            output.tick(&mut sum, &mut out);
        }
        assert_eq!((out[0], out[last]), (both, both));
        output.effects.set_paused(true);
        output.tick(&mut sum, &mut out);
        assert_eq!((out[0], out[last]), (both, 8_000), "the effects fade out");
        let played = tap.position();
        for _ in 0..20 {
            output.tick(&mut sum, &mut out);
            assert!(out.iter().all(|&s| s == 8_000), "{:?}", &out[..4]);
        }
        assert!(!tap.held());
        assert!(tap.position() > played, "the stream moves on");
        // The director's hold: the music taken away over 16 frames, the
        // stream standing where it was.
        tap.set_held(true);
        output.tick(&mut sum, &mut out);
        assert!(out[0] > 0 && out[2 * 16..].iter().all(|&s| s == 0));
        let stood = tap.position();
        output.tick(&mut sum, &mut out);
        assert_eq!(tap.position(), stood);
        assert!(out.iter().all(|&s| s == 0));
        // Its own part of the one line: 8,000 is -12.2 dBFS.
        let line = output.report_line(None);
        assert!(line.contains("  music render mean "), "{line}");
        assert!(
            line.contains(" peak -12.2 dBFS voices at peak 1  engine none"),
            "{line}"
        );
    }

    /// MIX G7 with G9: the soundtrack is a source of the one sum at its own
    /// gain, so at Effects Volume 0 (the bus's volume 0) the effects are
    /// silent and the music plays on in the one sum.
    #[test]
    fn the_music_still_plays_at_effects_0() {
        let output = Output::new(0);
        let mut sum = Sum::default();
        let tap = crate::music_tap::Tap::new();
        tap.flush();
        tap.set_gain(1.0);
        tap.push(&vec![8_000i16; 2 * crate::music_tap::SOURCE_RATE as usize]);
        output.effects.send(&mut vec![
            Command::Music {
                tap: Some(std::sync::Arc::clone(&tap)),
            },
            steady(1, 10_000),
        ]);
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        for _ in 0..3 {
            output.tick(&mut sum, &mut out);
        }
        assert!(out.iter().all(|&s| s == 8_000), "{:?}", &out[..4]);
        assert!(output.effects.is_alive(1), "the effects play, at no level");
    }

    /// MIX G7: the engine's grains through its ring, out as the sum's
    /// 960-frame ticks, are the 1,024-frame path's sample for sample over
    /// 4,096 frames: a rev with the throttle on and off, the AEMS voices and
    /// the Ginsu both sounding, so the levels move; the ring short only on
    /// the tick past the last grain.
    #[test]
    fn the_engine_in_960_frame_ticks_is_its_1024_frame_path() {
        use crate::engine_audio::{fill_stereo, tests as engine, EngineSound, Mix, GRAIN_FRAMES};
        let sound = EngineSound {
            aems: Some(engine::flat_layer(12_000)),
            ..engine::sound(engine::sweep(60), None)
        };
        let plan = |k: usize| {
            (
                1_500.0 + 1_200.0 * k as f32,
                if k % 2 == 0 { 1.0 } else { 0.2 },
            )
        };
        let (mut l, mut r) = (vec![0.0f32; GRAIN_FRAMES], vec![0.0f32; GRAIN_FRAMES]);
        let mut direct = Mix::new(&sound);
        let mut want = Vec::new();
        for k in 0..4 {
            let (rpm, throttle) = plan(k);
            fill_stereo(&sound, &mut direct, rpm, throttle, None, &mut l, &mut r);
            want.extend(l.iter().zip(&r).flat_map(|(a, b)| [*a, *b]));
        }
        assert_eq!(want.len(), 2 * 4_096);
        let ring = EngineRing::new();
        let mut puller = EnginePuller::default();
        let mut ringed = Mix::new(&sound);
        let (mut got, mut k) = (Vec::new(), 0);
        while got.len() < want.len() {
            // The engine thread: a grain whenever one fits.
            while k < 4 && ring.room() >= GRAIN_FRAMES {
                let (rpm, throttle) = plan(k);
                fill_stereo(&sound, &mut ringed, rpm, throttle, None, &mut l, &mut r);
                assert_eq!(ring.push(&l, &r), GRAIN_FRAMES);
                ring.set_active(true);
                k += 1;
            }
            let mut tick = vec![0.0f32; 2 * TICK_FRAMES];
            puller.pull(&ring, &mut tick);
            got.extend(tick);
        }
        assert!(want.iter().any(|v| v.abs() > 1_000.0), "the engine sounds");
        assert!(got[..want.len()] == want[..], "sample for sample");
        assert_eq!(ring.take_window(), (1, Some(256)));
    }

    /// MIX G7: a short ring never stops the engine dead: the last frame
    /// given is taken away over 16 frames at the original's carry
    /// ([`DECLICK`]), then silence, a dry tick counted while an engine feeds
    /// it; frames coming again fade in over 16. A ring never fed is silence
    /// and no dry tick, and one whose engine has gone (a car switch) carries
    /// its last frame away uncounted.
    #[test]
    fn a_short_engine_ring_carries_and_fades_back_in() {
        let ring = EngineRing::new();
        let mut puller = EnginePuller::default();
        let mut tick = vec![0.0f32; 2 * TICK_FRAMES];
        assert_eq!(puller.pull(&ring, &mut tick), 0);
        assert!(tick.iter().all(|&v| v == 0.0));
        assert_eq!(ring.take_window(), (0, None));
        ring.push(&[10_000.0; 100], &[-10_000.0; 100]);
        ring.set_active(true);
        let mut tick = vec![0.0f32; 2 * TICK_FRAMES];
        assert_eq!(puller.pull(&ring, &mut tick), 100);
        assert_eq!((tick[198], tick[199]), (10_000.0, -10_000.0));
        for (i, c) in DECLICK.iter().enumerate() {
            assert_eq!(
                (tick[200 + 2 * i], tick[201 + 2 * i]),
                (10_000.0 * c, -10_000.0 * c)
            );
        }
        assert!(tick[2 * 116..].iter().all(|&v| v == 0.0));
        ring.push(&[10_000.0; 960], &[10_000.0; 960]);
        let mut tick = vec![0.0f32; 2 * TICK_FRAMES];
        assert_eq!(puller.pull(&ring, &mut tick), 960);
        for k in 0..16 {
            assert_eq!(tick[2 * k], 10_000.0 * ((k + 1) as f32 / 17.0), "{k}");
        }
        assert!(tick[32..].iter().all(|&v| v == 10_000.0));
        assert_eq!(ring.take_window(), (1, Some(960)));
        ring.set_active(false);
        let mut tick = vec![0.0f32; 2 * TICK_FRAMES];
        assert_eq!(puller.pull(&ring, &mut tick), 0);
        assert_eq!(tick[0], 10_000.0 * DECLICK[0]);
        assert_eq!(ring.take_window(), (0, None));
    }

    /// MIX G7: the engine's and the front end's voices are held in the
    /// effects' pool by their counts each tick (N81, one pool of 64), read
    /// off the sources by the sound thread: the engine's two streams at
    /// 101, its five voices at 100 and the front end's one at 90; gone, let
    /// go.
    #[test]
    fn the_other_sources_voices_are_held_by_count() {
        let output = Output::new(crate::engine_audio::VOLUME_MAX);
        let mut sum = Sum::default();
        output.engine.set_sounding(2, 5);
        output.front_end.send(&mut vec![steady(1, 1_000)]);
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        output.tick(&mut sum, &mut out);
        assert_eq!(sum.effects().pool.active(), 8);
        output.engine.set_sounding(0, 0);
        output
            .front_end
            .send(&mut vec![Command::Kill { handle: 1 }]);
        output.tick(&mut sum, &mut out);
        assert_eq!(sum.effects().pool.active(), 0);
    }

    /// A stream plays once at its own rate, centred at its level, and ends:
    /// 24,000 samples at 32 kHz are 0.75 s, 36 ticks of 20 ms and part of a
    /// 38th; a kill cuts it.
    #[test]
    fn a_stream_plays_once_and_ends() {
        let mut mixer = Mixer::default();
        mixer.apply(Command::Stream {
            handle: 7,
            samples: std::sync::Arc::new(vec![10_000; 24_000]),
            rate: 32_000,
            level: 1.0,
        });
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        mixer.render(&mut out, 1.0);
        let side = (10_000.0 * std::f32::consts::FRAC_1_SQRT_2) as i16;
        assert_eq!(
            (out[0], out[1], out[2 * TICK_FRAMES - 1]),
            (side, side, side)
        );
        assert!(mixer.alive(7) && mixer.handles() == [7]);
        let mut ticks = 1;
        while mixer.alive(7) {
            mixer.render(&mut out, 1.0);
            ticks += 1;
            assert!(ticks < 100);
        }
        assert_eq!(ticks, 38);
        assert_eq!(out[2 * TICK_FRAMES - 1], 0, "silent past its end");
        // Its last output carried into the next block (`0x72886C`), then
        // nothing.
        mixer.render(&mut out, 1.0);
        assert!(out[2 * 16..].iter().all(|&v| v == 0), "the carry is spent");
        mixer.apply(Command::Stream {
            handle: 8,
            samples: std::sync::Arc::new(vec![10_000; 24_000]),
            rate: 32_000,
            level: 0.5,
        });
        mixer.render(&mut out, 1.0);
        // The one converter rounds (`0x72CAC7`): 3,535.5 is 3,536.
        assert_eq!(
            out[0],
            (5_000.0 * std::f32::consts::FRAC_1_SQRT_2).round() as i16
        );
        assert_eq!(mixer.voices(), 1);
        mixer.apply(Command::Kill { handle: 8 });
        assert!(mixer.handles().is_empty() && mixer.voices() == 0);
    }

    /// MIX G8: a looped patch through the voices' read (the linear,
    /// `0x7337D0`) stays continuous across its loop and its decoder's frame
    /// seams: no step past what its own slope makes, tick after tick (the
    /// engine bank's first looped patch).
    #[test]
    fn a_looped_patch_stays_continuous() {
        let Some(engine) = bank("ENGINE/CAR_18_ENG_MB_EE.abk") else {
            return;
        };
        let Some((id, patch)) = (0..engine.patch_count())
            .filter_map(|id| engine.patch(id).map(|patch| (id, patch)))
            .find(|(_, patch)| patch.looped.is_some())
        else {
            return;
        };
        let mut instance = Instance::new(&engine, 0, &[0; 26], 1).unwrap();
        let cursor = Cursor::new(&engine.bytes, patch).unwrap();
        let first = f32::from(cursor.sample());
        instance.voices.push(Some(Playing {
            patch: id,
            cursor,
            window: [first; 4],
            pads: 0,
            frac: 0.0,
            done: false,
            released: false,
            pitch: PITCH_ONE,
            level: 32_767,
            level8: 127,
            pan: 32_768,
            gains: [0.0; 2],
            played: 0,
            slot: None,
            last: [0.0; 2],
            carried: false,
        }));
        let mut block = Vec::new();
        let (mut previous, mut largest_step, mut largest) = (None::<f32>, 0.0f32, 0.0f32);
        for _ in 0..200 {
            let mut out = vec![0.0f32; 2 * TICK_FRAMES];
            instance.mix_at(&engine, &mut out, 1.0, &mut block);
            for pair in out.chunks_exact(2).skip(16) {
                if let Some(last) = previous {
                    largest_step = largest_step.max((pair[0] - last).abs());
                }
                largest = largest.max(pair[0].abs());
                previous = Some(pair[0]);
            }
            previous = None;
        }
        assert!(largest > 1_000.0, "it sounds: {largest}");
        assert!(
            largest_step < largest,
            "a step of {largest_step} against a peak of {largest}"
        );
    }

    /// MIX G8's cost: ns a voice-frame through the linear read (`0x7337D0`)
    /// and the gains, for the worklog (run with `--ignored --nocapture`; the
    /// device's target is under 0.1 ms a voice a 960-frame tick).
    #[test]
    #[ignore]
    fn the_voices_cost() {
        let Some(gear) = bank("SHIFTING/GEAR_SML_Base.abk") else {
            return;
        };
        let mut instances: Vec<Instance> = (0..20)
            .map(|k| {
                let mut instance =
                    Instance::new(&gear, 0, &[1, 32_767, 4_096, 0, 0, 1], k).unwrap();
                instance.tick(&gear);
                instance
            })
            .collect();
        let mut block = Vec::new();
        let mut out = vec![0.0f32; 2 * TICK_FRAMES];
        let started = std::time::Instant::now();
        let mut frames = 0u64;
        for _ in 0..50 {
            for instance in instances.iter_mut() {
                frames += (instance.sounding() * TICK_FRAMES) as u64;
                instance.mix_at(&gear, &mut out, 1.0, &mut block);
            }
        }
        let ns = started.elapsed().as_nanos() as f64 / frames.max(1) as f64;
        println!("MIX G8: {ns:.1} ns a voice-frame, the linear read, over {frames} voice-frames");
    }

    /// A 22,050 Hz patch's first block at pitch 4,096 is the original's
    /// linear read of its decoded samples (`0x7337D0`): frame `k` at the
    /// position `mix_at` reaches, `k` additions of 22,050 / 48,000 in f64 with
    /// the whole samples taken off, the fraction cut to 16 bits and shifted
    /// up (`0x72D2FB`). Not at `k` x 22,050 / 48,000: that product can land a
    /// 16-bit step away from the sum.
    #[test]
    fn a_patchs_first_block_is_the_linear_read() {
        let Some(source) = [
            "SHIFTING/GEAR_SML_Base.abk",
            "IG_GLOBAL/WIND_00_MB.abk",
            "IG_GLOBAL/TRAFFIC_MB.abk",
            "IG_GLOBAL/ROADNOISE_00_MB.abk",
            "SKIDS/SKID_PAV_MB.abk",
        ]
        .into_iter()
        .filter_map(bank)
        .find(|bank| {
            bank.patches
                .iter()
                .flatten()
                .any(|patch| patch.rate == 22_050 && patch.count > 2 * TICK_FRAMES)
        }) else {
            return;
        };
        let (id, patch) = (0..source.patches.len())
            .filter_map(|id| source.patch(id).map(|patch| (id, patch)))
            .find(|(_, patch)| patch.rate == 22_050 && patch.count > 2 * TICK_FRAMES)
            .expect("a 22,050 Hz patch");
        let whole = crate::aems::decode(&source.bytes, patch.data, patch.count).unwrap();
        // The voice as `voice_start` makes it: its first sample twice, the
        // cursor two ahead.
        let mut cursor = Cursor::new(&source.bytes, patch).unwrap();
        let first = f32::from(cursor.sample());
        assert!(cursor.advance(&source.bytes, patch, false));
        let second = f32::from(cursor.sample());
        assert!(cursor.advance(&source.bytes, patch, false));
        let third = f32::from(cursor.sample());
        let mut instance = Instance::new(&source, 0, &[0; 6], 1).unwrap();
        instance.voices.push(Some(Playing {
            patch: id,
            cursor,
            window: [first, first, second, third],
            pads: 0,
            frac: 0.0,
            done: false,
            released: false,
            pitch: PITCH_ONE,
            level: 32_767,
            level8: 127,
            pan: 0,
            gains: [0.0; 2],
            played: 0,
            slot: None,
            last: [0.0; 2],
            carried: false,
        }));
        let mut block = Vec::new();
        let mut out = vec![0.0f32; 2 * TICK_FRAMES];
        instance.mix_at(&source, &mut out, 1.0, &mut block);
        assert_eq!(block.len(), TICK_FRAMES);
        let step = f64::from(PITCH_ONE) / f64::from(PITCH_ONE) * 22_050.0 / f64::from(OUTPUT_RATE);
        let (mut frac, mut index) = (0.0f64, 0usize);
        let mut between = 0;
        for (k, got) in block.iter().enumerate() {
            let phase = (frac * 65_536.0) as u32;
            let want = crate::aems::lerp32(
                f32::from(whole[index]),
                f32::from(whole[index + 1]),
                phase << 16,
            );
            assert_eq!(
                got.to_bits(),
                want.to_bits(),
                "frame {k}: {got} against {want}"
            );
            if phase != 0 && whole[index] != whole[index + 1] {
                between += 1;
            }
            frac += step;
            while frac >= 1.0 {
                frac -= 1.0;
                index += 1;
            }
        }
        assert!(
            between > TICK_FRAMES / 2,
            "{between} frames between samples"
        );
    }

    /// The push's group 34: a start takes a kept instance and an end gives
    /// it back, so the next start reuses its buffers (the same image's
    /// memory), with nothing of the sound before it left: its random state,
    /// its carry, its stop, its faults and its lent pool all set afresh, its
    /// image and inputs what a fresh instance of the entry has.
    #[test]
    fn a_start_reuses_an_ended_instances_buffers() {
        let Some(wind) = bank("IG_GLOBAL/WIND_00_MB.abk") else {
            return;
        };
        let entry = wind.entry_named("FX_WIND").unwrap();
        let event = wind.entries[entry].event;
        let payload = [16_384; 7];
        let mut mixer = Mixer::with_kept(1);
        mixer.apply(Command::Bank {
            slot: 0,
            bank: Some(std::sync::Arc::new(wind)),
        });
        let start = |handle| Command::Start {
            handle,
            slot: 0,
            event,
            payload: Payload::new(&payload),
        };
        mixer.apply(start(1));
        assert!(mixer.spare.is_empty());
        let memory = mixer.instances[0].2.memory.as_ptr();
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        for _ in 0..100 {
            mixer.render(&mut out, 1.0);
            if mixer.instances[0].2.sounding() > 0 {
                break;
            }
        }
        assert!(mixer.instances[0].2.sounding() > 0, "it sounds");
        mixer.apply(Command::Kill { handle: 1 });
        assert_eq!((mixer.instances.len(), mixer.spare.len()), (0, 1));
        // The cut voices' carry spent, so the two mixers below start level.
        mixer.render(&mut out, 1.0);
        // Whatever a sound could leave on it.
        {
            let kept = &mut mixer.spare[0];
            kept.rng = 0xDEAD_BEEF;
            kept.faults = 5;
            kept.stopping = true;
            kept.stopping_ticks = 7;
            kept.carry = [1.0, -2.0];
            kept.pool = Some(crate::voice_pool::Pool::new(0));
            kept.memory.iter_mut().for_each(|byte| *byte = 0xAA);
        }
        mixer.apply(start(2));
        let (handle, _, reused) = &mixer.instances[0];
        assert_eq!(*handle, 2);
        assert_eq!(reused.memory.as_ptr(), memory, "the same buffers");
        let bank = mixer.banks[0].as_ref().unwrap();
        let fresh = Instance::new(bank, entry, &payload, mixer.seed).unwrap();
        assert_eq!(reused.memory, fresh.memory);
        assert_eq!(reused.rng, fresh.rng);
        assert_eq!(
            (
                reused.entry,
                reused.alive,
                reused.faults,
                reused.stopping,
                reused.stopping_ticks
            ),
            (entry, true, 0, false, 0)
        );
        assert_eq!(reused.carry, [0.0; 2]);
        assert!(reused.pool.is_none() && reused.voices.is_empty());
        assert_eq!(mixer.kept_misses, 0);
        // It sounds as a fresh one would, tick for tick.
        let mut alone = Mixer::default();
        alone.seed = mixer.seed;
        alone.banks = mixer.banks.clone();
        alone.instances.push((2, 0, fresh));
        let mut theirs = vec![0i16; 2 * TICK_FRAMES];
        let mut heard = false;
        for _ in 0..100 {
            mixer.render(&mut out, 1.0);
            alone.render(&mut theirs, 1.0);
            assert_eq!(out, theirs);
            heard |= out.iter().any(|&v| v != 0);
        }
        assert!(heard, "the reused one sounds");
    }

    /// The push's group 34: a start past the kept count, or of an entry past
    /// [`IMAGE_KEPT`] (the 240SX's `CAR`, 4,544 bytes and 8 voices), takes an
    /// instance of its own, counts one kept miss, and still sounds; it ends
    /// onto the hand-back, not the pool.
    #[test]
    fn a_start_past_the_kept_pool_counts_a_miss_and_sounds() {
        let (Some(engine), Some(gear)) = (
            bank("ENGINE/CAR_18_ENG_MB_EE.abk"),
            bank("SHIFTING/GEAR_SML_Base.abk"),
        ) else {
            return;
        };
        let car = engine.entry_named("CAR").unwrap();
        assert_eq!(
            (engine.entries[car].size, engine.entries[car].voices),
            (4_544, 8)
        );
        let mut mixer = Mixer::with_kept(1);
        mixer.apply(Command::Bank {
            slot: 0,
            bank: Some(std::sync::Arc::new(engine)),
        });
        mixer.apply(Command::Bank {
            slot: 1,
            bank: Some(std::sync::Arc::new(gear)),
        });
        let mut payload = [0i32; 26];
        payload[0] = 18;
        payload[1] = 4_000;
        payload[3] = 1_024;
        payload[5] = 18_000 - 32_767;
        payload[12] = 1;
        payload[17] = 150;
        payload[21] = 24_000;
        mixer.apply(Command::Start {
            handle: 1,
            slot: 0,
            event: 0x198B,
            payload: Payload::new(&payload),
        });
        assert_eq!((mixer.kept_misses, mixer.spare.len()), (1, 1));
        let gear_event = |handle| Command::Start {
            handle,
            slot: 1,
            event: 0x7937,
            payload: Payload::new(&[1, 32_767, 4_096, 0, 0, 1]),
        };
        mixer.apply(gear_event(2));
        assert_eq!((mixer.kept_misses, mixer.spare.len()), (1, 0));
        mixer.apply(gear_event(3));
        assert_eq!(mixer.kept_misses, 2, "past the kept count");
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        for _ in 0..25 {
            mixer.render(&mut out, 1.0);
        }
        assert!(mixer.instances[0].2.sounding() > 0, "the engine sounds");
        assert!(out.iter().any(|&v| v != 0));
        // The gear's own instance (292 bytes, exact) is not the kept size:
        // onto the hand-back; the kept one back to the pool; then the
        // engine's own, kept-sized and over, onto the hand-back too, the
        // pool's room taken.
        mixer.apply(Command::Kill { handle: 3 });
        assert!(matches!(mixer.retired.last(), Some(Retired::Instance(_))));
        mixer.apply(Command::Kill { handle: 2 });
        assert_eq!(mixer.spare.len(), 1, "the kept one back");
        mixer.apply(Command::Kill { handle: 1 });
        assert_eq!((mixer.spare.len(), mixer.retired.len()), (1, 2));
    }

    /// The push's group 34's census: every module entry of the 94 banks a
    /// mixer is handed (every bank under `SOUND/` but the engine thread's
    /// `*_ENG_MB_*`) fits [`IMAGE_KEPT`] and [`VOICES_KEPT`]: 142 entries,
    /// the largest `SKID_PAV_MB`'s `FX_SKID` at 2,844 bytes, 7 voices at most.
    #[test]
    fn every_bank_a_mixer_is_handed_fits_the_kept_sizes() {
        let Ok(folders) = std::fs::read_dir(SOUND) else {
            return;
        };
        let (mut banks, mut entries, mut most) = (0, 0, 0);
        let mut largest = (0, String::new());
        for folder in folders.flatten() {
            let Ok(files) = std::fs::read_dir(folder.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                if path.extension().and_then(|e| e.to_str()) != Some("abk")
                    || name.contains("_ENG_MB_")
                {
                    continue;
                }
                let bank = Bank::parse(&name, std::fs::read(&path).unwrap()).expect(&name);
                banks += 1;
                for entry in &bank.entries {
                    entries += 1;
                    assert!(
                        entry.size <= IMAGE_KEPT,
                        "{name} {}: {}",
                        entry.name,
                        entry.size
                    );
                    assert!(entry.voices <= VOICES_KEPT, "{name} {}", entry.name);
                    if entry.size > largest.0 {
                        largest = (entry.size, format!("{name} {}", entry.name));
                    }
                    most = most.max(entry.voices);
                }
            }
        }
        assert_eq!((banks, entries), (94, 142));
        assert_eq!(largest, (2_844, "SKID_PAV_MB.abk FX_SKID".to_string()));
        assert_eq!(IMAGE_KEPT, largest.0.next_multiple_of(16));
        assert_eq!(most, 7);
    }

    /// MIX G9: the music plays at its own level whatever the bus's
    /// volume: Effects at 0 silences the effects, not the soundtrack.
    #[test]
    fn the_music_is_not_under_the_effects_volume() {
        let tap = crate::music_tap::Tap::new();
        tap.flush();
        tap.set_gain(0.5);
        tap.push(&vec![10_000i16; 2 * 4_000]);
        let mut mixer = Mixer::default();
        mixer.apply(Command::Music {
            tap: Some(std::sync::Arc::clone(&tap)),
        });
        mixer.apply(Command::Stream {
            handle: 9,
            samples: std::sync::Arc::new(vec![20_000; 48_000]),
            rate: 32_000,
            level: 1.0,
        });
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        mixer.render(&mut out, 0.0);
        assert_eq!(out[2 * 100], 5_000, "the music alone, at its gain");
        mixer.render(&mut out, 1.0);
        let stream = (20_000.0 * std::f32::consts::FRAC_1_SQRT_2).round() as i16;
        assert_eq!(out[2 * 100], 5_000 + stream, "both at full");
    }

    /// `0x72886C`'s coefficients, 16/17 down to 1/17, as the original's
    /// f32s.
    #[test]
    fn the_carry_coefficients_are_the_originals() {
        for (k, c) in DECLICK.iter().enumerate() {
            let want = (16 - k) as f64 / 17.0;
            assert!((f64::from(*c) - want).abs() < 1e-7, "{k}: {c}");
        }
        assert_eq!(DECLICK[0].to_bits(), 0x3F70_F0F1);
        assert_eq!(DECLICK[15].to_bits(), 0x3D70_F0F1);
    }

    /// A stream cut where it stands (`Command::Kill`): the next block's
    /// first 16 frames take its last output away at 16/17 down to 1/17
    /// (`0x72886C`), the 17th is silent; one that plays to its end holds
    /// its last sample and is carried the same.
    #[test]
    fn a_stopped_voice_decays_over_sixteen_frames() {
        let level = 20_000.0 * std::f32::consts::FRAC_1_SQRT_2;
        let mut mixer = Mixer::default();
        mixer.apply(Command::Stream {
            handle: 3,
            samples: std::sync::Arc::new(vec![20_000; 48_000]),
            rate: 32_000,
            level: 1.0,
        });
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        mixer.render(&mut out, 1.0);
        assert_eq!(out[2 * TICK_FRAMES - 2], level as i16);
        mixer.apply(Command::Kill { handle: 3 });
        mixer.render(&mut out, 1.0);
        for (k, c) in DECLICK.iter().enumerate() {
            let want = (level * c).round() as i32;
            assert!((i32::from(out[2 * k]) - want).abs() <= 1, "{k}");
            assert_eq!(out[2 * k], out[2 * k + 1]);
        }
        assert_eq!((out[32], out[33]), (0, 0), "the 17th frame is silent");
        mixer.render(&mut out, 1.0);
        assert!(out.iter().all(|&v| v == 0), "the carry is spent");
    }

    /// A gear change's voice stolen or its instance cut leaves no step past
    /// a sixteenth of its level: the carry takes it away.
    #[test]
    fn a_cut_voice_leaves_no_step() {
        let Some(gear) = bank("SHIFTING/GEAR_SML_Base.abk") else {
            return;
        };
        let event = gear.entries[0].event;
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: 0,
            bank: Some(std::sync::Arc::new(gear)),
        });
        mixer.apply(Command::Start {
            handle: 1,
            slot: 0,
            event,
            payload: Payload::new(&[1, 32_767, 4_096, 0, 0, 1]),
        });
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        let mut tail = 0i16;
        for _ in 0..40 {
            mixer.render(&mut out, 1.0);
            tail = out[2 * TICK_FRAMES - 2];
            if tail.unsigned_abs() > 1_000 {
                break;
            }
        }
        assert!(
            tail.unsigned_abs() > 1_000,
            "the gear change sounds: {tail}"
        );
        mixer.apply(Command::Kill { handle: 1 });
        mixer.render(&mut out, 1.0);
        let first = i32::from(out[0]);
        let step = (first - i32::from(tail)).abs();
        assert!(
            step <= i32::from(tail.unsigned_abs()) / 16 + 2,
            "{tail} to {first}"
        );
        assert!(
            out[2 * 20..].iter().all(|&v| v == 0),
            "silent past the carry"
        );
    }

    /// Every bank's every module decodes, and the exports come out as the
    /// events the CSI files name.
    #[test]
    fn every_module_decodes() {
        let Ok(folders) = std::fs::read_dir(SOUND) else {
            return;
        };
        let mut modules = 0;
        let mut skipped = Vec::new();
        for folder in folders.flatten() {
            let Ok(files) = std::fs::read_dir(folder.path()) else {
                continue;
            };
            for file in files.flatten() {
                let path = file.path();
                if path.extension().and_then(|e| e.to_str()) != Some("abk") {
                    continue;
                }
                let name = path.file_name().unwrap().to_string_lossy().to_string();
                let bytes = std::fs::read(&path).unwrap();
                let bank = Bank::parse(&name, bytes).expect(&name);
                modules += bank.entries.len();
                skipped.extend(bank.skipped.iter().map(|s| format!("{name} {s}")));
            }
        }
        assert!(modules >= 150, "{modules} modules");
        // Only the sweeteners' output exports are not modules.
        assert!(
            skipped.iter().all(|s| s.contains("CAR_SputOutput")),
            "{skipped:?}"
        );
        let nitrous = bank("NOS/Nitrous_00_MB.abk").unwrap();
        assert_eq!(nitrous.entries[0].name, "FX_NITROUS");
        assert_eq!(nitrous.entries[1].name, "FX_PURGE");
        assert_eq!(nitrous.entry(0x1AD1), Some(1));
        assert_eq!(nitrous.entries[0].inputs, 4);
        let gear = bank("SHIFTING/GEAR_SML_Base.abk").unwrap();
        assert_eq!(gear.entries[0].inputs, 6);
        let skid = bank("SKIDS/SKID_PAV_MB.abk").unwrap();
        assert_eq!(skid.entries[0].inputs, 17);
    }

    /// A patch decoded as it plays is the whole patch decoded at once.
    #[test]
    fn a_patch_streams_as_it_decodes() {
        let Some(gear) = bank("SHIFTING/GEAR_SML_Base.abk") else {
            return;
        };
        let patch = gear.patch(1).unwrap().clone();
        let whole = crate::aems::decode(&gear.bytes, patch.data, patch.count).unwrap();
        let mut cursor = Cursor::new(&gear.bytes, &patch).unwrap();
        let mut streamed = vec![cursor.sample()];
        while cursor.advance(&gear.bytes, &patch, false) {
            streamed.push(cursor.sample());
        }
        assert_eq!(streamed, whole);
    }

    /// Run a payload through an instance for `ticks`, rendering its voices.
    fn run(bank: &Bank, entry: usize, payload: &[i32], ticks: usize) -> (Instance, Vec<i32>) {
        let mut instance = Instance::new(bank, entry, payload, 1).unwrap();
        let mut peaks = Vec::new();
        for _ in 0..ticks {
            instance.tick(bank);
            let mut out = vec![0.0f32; 2 * TICK_FRAMES];
            if instance.alive {
                instance.mix(bank, &mut out);
            }
            peaks.push(out.iter().fold(0.0f32, |most, v| most.max(v.abs())) as i32);
            if !instance.alive {
                break;
            }
        }
        (instance, peaks)
    }

    /// A gear change: an upshift (`IN0` 1) plays sample 2 at the event's
    /// level, and the instance ends itself when the sample does
    /// (`GEAR_SML_Base.abk`: the window on the voice's return, then kill).
    #[test]
    fn a_gear_change_plays_once_and_ends() {
        let Some(gear) = bank("SHIFTING/GEAR_SML_Base.abk") else {
            return;
        };
        let (instance, peaks) = run(&gear, 0, &[1, 32_767, 4_096, 0, 0, 1], 400);
        assert!(!instance.alive, "the instance outlives its sample");
        let length = gear.patch(2).unwrap().count as f64 / f64::from(gear.patch(2).unwrap().rate);
        let ticks = peaks.len() as f64 * f64::from(TICK_MS) / 1_000.0;
        assert!((ticks - length).abs() < 0.1, "{ticks} s against {length} s");
        assert!(peaks.iter().any(|&p| p > 1_000), "silent: {peaks:?}");
        // A downshift plays the first sample, at the lower gain table's
        // 15,720 when IN5 is 0.
        let (_, quiet) = run(&gear, 0, &[0, 32_767, 4_096, 0, 0, 0], 400);
        let (_, loud) = run(&gear, 0, &[0, 32_767, 4_096, 0, 0, 1], 400);
        let (q, l) = (
            quiet.iter().max().copied().unwrap(),
            loud.iter().max().copied().unwrap(),
        );
        let ratio = f64::from(q) / f64::from(l);
        assert!((ratio - 15_720.0 / 32_767.0).abs() < 0.02, "{ratio}");
    }

    /// The engine's bank through the same runtime gives the engine
    /// research's first check (`AEMS_PORT.md` 5.1, which the port's own
    /// engine layer plays on the device): at 4,000 rpm of `IN1`, full load
    /// and a master of 18,000, slot 6 at a pitch of 5,461 and a level of
    /// 18,057, slot 7 at 2,730 and 2,250, nothing else.
    #[test]
    fn the_engine_bank_runs_as_the_engine_layer() {
        let Some(engine) = bank("ENGINE/CAR_18_ENG_MB_EE.abk") else {
            return;
        };
        let mut payload = [0i32; 26];
        payload[0] = 18;
        payload[1] = 4_000;
        payload[3] = 1_024;
        payload[5] = 18_000 - 32_767;
        payload[12] = 1;
        payload[17] = 150;
        payload[21] = 24_000;
        let mut instance = Instance::new(&engine, 0, &payload, 1).unwrap();
        for _ in 0..25 {
            instance.tick(&engine);
            let mut out = vec![0.0f32; 2 * TICK_FRAMES];
            instance.mix(&engine, &mut out);
        }
        let mut sounding: Vec<(usize, i32, i32)> = instance
            .voices
            .iter()
            .flatten()
            .filter(|voice| !voice.done)
            .map(|voice| (voice.patch, voice.pitch, voice.level))
            .collect();
        sounding.sort();
        assert_eq!(sounding, [(6, 5_461, 18_057), (7, 2_730, 2_250)]);
        assert_eq!(instance.faults, 0);
    }

    /// N81: every voice takes a slot of the 64. Forty gear changes (their
    /// patches 90) sound together; twenty engines (two voices each at 100)
    /// then take twenty-four free slots and steal sixteen gear voices; a
    /// stream (101) steals one more, and so does another gear change.
    #[test]
    fn the_pool_holds_the_original_sixty_four() {
        let (Some(engine), Some(gear)) = (
            bank("ENGINE/CAR_18_ENG_MB_EE.abk"),
            bank("SHIFTING/GEAR_SML_Base.abk"),
        ) else {
            return;
        };
        assert_eq!(engine.patch(6).unwrap().priority, 100);
        assert_eq!(gear.patch(2).unwrap().priority, 90);
        let mut mixer = Mixer::default();
        mixer.apply(Command::Bank {
            slot: 0,
            bank: Some(std::sync::Arc::new(engine)),
        });
        mixer.apply(Command::Bank {
            slot: 1,
            bank: Some(std::sync::Arc::new(gear)),
        });
        let mut out = vec![0i16; 2 * TICK_FRAMES];
        let sounding = |mixer: &Mixer, slot: usize| -> usize {
            mixer
                .instances
                .iter()
                .filter(|(_, s, _)| *s == slot)
                .map(|(_, _, i)| i.sounding())
                .sum()
        };
        let gear_event = |handle: u32| Command::Start {
            handle,
            slot: 1,
            event: 0x7937,
            payload: Payload::new(&[1, 32_767, 4_096, 0, 0, 1]),
        };
        for handle in 0..40 {
            mixer.apply(gear_event(1_000 + handle));
        }
        mixer.render(&mut out, 1.0);
        assert_eq!((sounding(&mixer, 1), mixer.pool.active()), (40, 40));
        let mut payload = [0i32; 26];
        payload[0] = 18;
        payload[1] = 4_000;
        payload[3] = 1_024;
        payload[5] = 18_000 - 32_767;
        payload[12] = 1;
        payload[17] = 150;
        payload[21] = 24_000;
        for handle in 0..20 {
            mixer.apply(Command::Start {
                handle: 2_000 + handle,
                slot: 0,
                event: 0x198B,
                payload: Payload::new(&payload),
            });
        }
        for _ in 0..3 {
            mixer.render(&mut out, 1.0);
        }
        assert_eq!(sounding(&mixer, 0), 40, "every engine voice");
        assert_eq!(sounding(&mixer, 1), 24, "the gears left");
        assert_eq!((mixer.pool.active(), mixer.pool.stolen), (64, 16));
        mixer.apply(Command::Stream {
            handle: 7,
            samples: std::sync::Arc::new(vec![1_000; 48_000]),
            rate: 48_000,
            level: 1.0,
        });
        mixer.render(&mut out, 1.0);
        assert_eq!(sounding(&mixer, 1), 23);
        assert_eq!(mixer.pool.active(), 64);
        // Every slot at 90 or more: a new gear change steals the oldest gear
        // (a request may take its own priority, `0x8B44D4`), refusing none.
        let refused = mixer.pool.refused;
        mixer.apply(gear_event(3_000));
        mixer.render(&mut out, 1.0);
        assert!(mixer.pool.active() <= 64);
        assert_eq!(
            mixer.pool.refused, refused,
            "equal priority steals the oldest gear"
        );
        assert_eq!(mixer.pool.stolen, 18);
    }

    /// The primitives against the vectors the research derived from their
    /// instructions (`tools/research-sound/primitive_vectors.json`).
    #[test]
    fn the_primitives_match_their_vectors() {
        let mut instance = Instance {
            entry: 0,
            memory: vec![0; 0x200],
            voices: Vec::new(),
            alive: true,
            rng: 1,
            faults: 0,
            stopping: false,
            stopping_ticks: 0,
            pool: None,
            carry: [0.0; 2],
        };
        let empty = Bank {
            name: String::new(),
            bytes: Vec::new(),
            entries: Vec::new(),
            patches: Vec::new(),
            skipped: Vec::new(),
        };
        // Import 6, lo 0, hi 2, cached 2, step 1, enabled.
        let b = 0x20;
        instance.wr(b, 0);
        instance.wr(b + 4, 2);
        instance.wr(b + 8, 2);
        instance.wr8(b + 0xC, 1);
        instance.wr(b + 0x10, 1);
        let mut out = Vec::new();
        for x in [1, 9, 9, -1] {
            instance.wr(b + 0x14, x);
            out.push(instance.call(&empty, 6, b));
        }
        assert_eq!(out, [1, 0, 1, 2]);
        // Import 11: duration 20 at 20 a tick: reset, then pulses 0, 1, 0.
        let b = 0x60;
        instance.wr(b + 0xC, 20);
        instance.wr(b + 8, 1);
        let first = instance.call(&empty, 11, b);
        instance.wr(b + 8, 0);
        let rest: Vec<i32> = (0..3).map(|_| instance.call(&empty, 11, b)).collect();
        assert_eq!((first, rest), (0, vec![1, 0, 0]));
        // Import 22 wraps.
        let b = 0x80;
        instance.wr8(b, 2);
        instance.wr(b + 4, i32::MAX);
        instance.wr(b + 8, 1);
        assert_eq!(instance.call(&empty, 22, b), i32::MIN);
        // Import 16: five slots, a delay of 40 ms is two ticks.
        let b = 0xA0;
        instance.wr16(b, 0x60);
        instance.wr16(b + 2, 5);
        instance.wr(b + 8, -1);
        let mut delayed = Vec::new();
        for signal in [10, 20, 30, 40] {
            instance.wr(b + 0x60, signal);
            instance.wr(b + 0x64, 40);
            delayed.push(instance.call(&empty, 16, b));
        }
        assert_eq!(delayed, [0, 0, 10, 20]);
        // Import 29: to 100 over 100 ms at speed one, from 0: five ticks.
        let b = 0x140;
        instance.wr(b + 0x18, 100);
        instance.wr(b + 0x10, 100);
        instance.wr(b + 0x14, 4_096);
        let glide: Vec<i32> = (0..6).map(|_| instance.call(&empty, 29, b)).collect();
        assert_eq!(glide, [20, 40, 60, 80, 100, 100]);
        assert_eq!(instance.faults, 0);
    }
}

// ---------------------------------------------------------------- the bus

/// What the game thread and the sound thread share for one mixer: the
/// commands one way, the live instances the other. Since the one sum (MIX
/// G7) each is a source of the [`Output`]: the effects' or the front end's.
#[derive(Default)]
pub struct SoundBus {
    commands: std::sync::Mutex<Vec<Command>>,
    alive: std::sync::Mutex<Vec<u32>>,
    /// Each stream's handle and seconds to go at the last tick.
    stream_left: std::sync::Mutex<Vec<(u32, f32)>>,
    paused: std::sync::atomic::AtomicBool,
    /// The handle whose streams [`SoundBus::paused`] does not hold, and
    /// their own hold ([`SoundBus::hold_apart`]).
    apart: std::sync::atomic::AtomicU32,
    apart_held: std::sync::atomic::AtomicBool,
    volume: std::sync::atomic::AtomicI32,
    /// Each slot's level (item 91), as `f32` bits; 0 reads as not set.
    levels: [std::sync::atomic::AtomicU32; LEVEL_SLOTS],
    /// Instances, voices sounding, starts refused, ticks run; the pool's
    /// most slots in use since the log took it, groups stolen and requests
    /// it refused (N81); the kept pool's misses (the push's group 34).
    /// The last start refused, `slot + 1 << 16 | event`, 0 for none.
    pub stats: [std::sync::atomic::AtomicU32; 9],
    /// What the mixer let go of, swapped in whole by the sound thread when
    /// this is empty and freed by the game ([`SoundBus::sweep`]).
    retired: std::sync::Mutex<Vec<Retired>>,
    /// The source's renders (item 91), a tick each: since the one sum its
    /// share of the sound thread's tick, with no port of its own.
    pub timing: crate::engine_audio::Timing,
    /// Since the log last read them (MIX G5, ours): the pool's steals.
    steals: std::sync::atomic::AtomicU32,
    /// The pool's holders at the window's peak (the push's group 54): each
    /// bank slot's, then [`Holders`]' rest in its order; stored by the sound
    /// thread when a tick passes the window's peak, taken by the line. A
    /// snapshot torn by a take between two stores is a log's (ours).
    holders: [std::sync::atomic::AtomicU8; LEVEL_SLOTS + 5],
}

impl SoundBus {
    pub fn new(volume: i32) -> std::sync::Arc<SoundBus> {
        let bus = SoundBus {
            alive: std::sync::Mutex::new(Vec::with_capacity(256)),
            stream_left: std::sync::Mutex::new(Vec::with_capacity(8)),
            retired: std::sync::Mutex::new(Vec::with_capacity(RETIRED_KEPT)),
            ..SoundBus::default()
        };
        bus.volume
            .store(volume, std::sync::atomic::Ordering::Relaxed);
        std::sync::Arc::new(bus)
    }

    /// The game's side of the hand-back: what the sound thread let go of
    /// freed here, on the game's thread, the list's room kept for the next.
    pub fn sweep(&self) {
        if let Ok(mut retired) = self.retired.lock() {
            retired.clear();
        }
    }

    /// The sound thread's side: the mixer's hand-back swapped in whole when
    /// the game has swept the last, else left for the next tick; never an
    /// append, which would grow the list (the push's group 34).
    fn retire_from(&self, mixer: &mut Mixer) {
        if mixer.retired.is_empty() {
            return;
        }
        if let Ok(mut retired) = self.retired.try_lock() {
            if retired.is_empty() {
                std::mem::swap(&mut *retired, &mut mixer.retired);
            }
        }
    }

    pub fn send(&self, commands: &mut Vec<Command>) {
        self.sweep();
        if commands.is_empty() {
            return;
        }
        if let Ok(mut queue) = self.commands.lock() {
            queue.append(commands);
        }
    }

    pub fn take(&self) -> Vec<Command> {
        self.commands
            .lock()
            .map(|mut queue| std::mem::take(&mut *queue))
            .unwrap_or_default()
    }

    /// The queue swapped for `into`, which must be empty: the audio thread's
    /// take, which never waits (busy, the commands wait a tick) and hands its
    /// buffer's room back to the game, so neither side frees a vector the
    /// other keeps filling (MIX G7).
    pub fn take_into(&self, into: &mut Vec<Command>) {
        if let Ok(mut queue) = self.commands.try_lock() {
            std::mem::swap(&mut *queue, into);
        }
    }

    pub fn set_alive(&self, handles: &[u32]) {
        if let Ok(mut alive) = self.alive.try_lock() {
            alive.clear();
            alive.extend_from_slice(handles);
        }
    }

    pub fn set_stream_left(&self, rows: &[(u32, f32)]) {
        if let Ok(mut left) = self.stream_left.try_lock() {
            left.clear();
            left.extend_from_slice(rows);
        }
    }

    /// `handle`'s stream's seconds to go at the last tick, none with no
    /// stream: the stream library's time left that `0x46C790` reads
    /// (`0x722DB5`).
    pub fn stream_left(&self, handle: u32) -> Option<f32> {
        self.stream_left
            .lock()
            .ok()
            .and_then(|left| left.iter().find(|(h, _)| *h == handle).map(|(_, s)| *s))
    }

    /// Whether `handle`'s instance was running at the last tick.
    pub fn is_alive(&self, handle: u32) -> bool {
        self.alive
            .lock()
            .map(|alive| alive.contains(&handle))
            .unwrap_or(false)
    }

    pub fn set_paused(&self, paused: bool) {
        self.paused
            .store(paused, std::sync::atomic::Ordering::Relaxed);
    }

    /// The streams of `handle` held or let go by themselves, whatever holds
    /// the rest of the bus.
    pub fn hold_apart(&self, handle: u32, held: bool) {
        use std::sync::atomic::Ordering::Relaxed;
        self.apart_held.store(held, Relaxed);
        self.apart.store(handle, Relaxed);
    }

    pub fn paused(&self) -> bool {
        self.paused.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn set_volume(&self, volume: i32) {
        self.volume
            .store(volume, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn volume(&self) -> i32 {
        self.volume.load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Slot `slot`'s level on top of the original's mix (item 91).
    pub fn set_level(&self, slot: usize, level: f32) {
        if let Some(stored) = self.levels.get(slot) {
            stored.store(
                level.max(0.0).to_bits() | 1,
                std::sync::atomic::Ordering::Relaxed,
            );
        }
    }

    /// Every slot's level, 1 where none is set.
    pub fn levels(&self) -> [f32; LEVEL_SLOTS] {
        std::array::from_fn(|slot| {
            match self.levels[slot].load(std::sync::atomic::Ordering::Relaxed) {
                0 => 1.0,
                bits => f32::from_bits(bits & !1),
            }
        })
    }

    /// The sound thread's tick of this source (MIX G7): its commands in, a
    /// tick mixed at the bus's volume and added into `sum`, the one f32
    /// sum's stereo pairs, faded at the edges of `held` (its own hold: the
    /// effects' while the world is held, never the front end's), the live
    /// handles out; its render timed as a source's. The music its commands
    /// bring is not in it ([`Mixer::mix_music`], the [`Output`]'s). Until
    /// 2026-10-21 each bus ran on a thread and a port of its own, clipped
    /// alone.
    pub fn tick_into(&self, mixer: &mut Mixer, sum: &mut [f32], held: bool) {
        let started = std::time::Instant::now();
        let mut commands = std::mem::take(&mut mixer.commands);
        self.take_into(&mut commands);
        for command in commands.drain(..) {
            mixer.apply(command);
        }
        mixer.commands = commands;
        mixer.levels = self.levels();
        mixer.apart = self.apart.load(std::sync::atomic::Ordering::Relaxed);
        // Held, the instances stand where they are: one tick fades out and
        // silence follows; let go, they play on from there, faded in.
        let rendered = mixer.hold.renders(held);
        if rendered {
            let volume = self.volume() as f32 / crate::engine_audio::VOLUME_MAX as f32;
            mixer.mix(sum.len(), volume);
            let mut mixed = std::mem::take(&mut mixer.scratch);
            mixer.hold.finish_f32(held, &mut [&mut mixed[..]], 2);
            for (total, value) in sum.iter_mut().zip(&mixed) {
                *total += value;
            }
            mixer.scratch = mixed;
        } else {
            mixer.hold.finish_f32(held, &mut [], 2);
        }
        let volume = self.volume() as f32 / crate::engine_audio::VOLUME_MAX as f32;
        let apart_held = self.apart_held.load(std::sync::atomic::Ordering::Relaxed);
        mixer.mix_apart(sum, volume, apart_held);
        mixer.handles_into();
        self.set_alive(&mixer.handles_buf);
        mixer.streams_left_into();
        self.set_stream_left(&mixer.left_buf);
        use std::sync::atomic::Ordering::Relaxed;
        self.stats[0].store(mixer.instances() as u32, Relaxed);
        self.stats[1].store(mixer.voices() as u32, Relaxed);
        self.stats[2].store(mixer.refused, Relaxed);
        self.stats[3].fetch_add(1, Relaxed);
        let active = mixer.pool.active() as u32;
        if active > self.stats[4].load(Relaxed) {
            let mut holders = Holders::default();
            mixer.holders(&mut holders);
            for (stored, n) in self
                .holders
                .iter()
                .zip(holders.banks.iter().chain(&holders.rest()))
            {
                stored.store(*n, Relaxed);
            }
        }
        self.stats[4].fetch_max(active, Relaxed);
        self.stats[5].store(mixer.pool.stolen, Relaxed);
        self.stats[6].store(mixer.pool.refused, Relaxed);
        self.stats[7].store(mixer.kept_misses, Relaxed);
        let last = mixer.refused_last.map_or(0, |(slot, event)| {
            (slot as u32 + 1) << 16 | u32::from(event)
        });
        self.stats[8].store(last, Relaxed);
        self.steals
            .fetch_add(mixer.pool.stolen.wrapping_sub(mixer.stolen_seen), Relaxed);
        mixer.stolen_seen = mixer.pool.stolen;
        self.retire_from(mixer);
        if rendered {
            self.timing.peak(mixer.peak, mixer.voices() as u32);
        }
        let budget = (sum.len() / 2) as u64 * 1_000_000 / u64::from(OUTPUT_RATE);
        self.timing
            .record(0, started.elapsed().as_micros() as u32, budget as u32, &[]);
    }

    /// The pool's holders at the window's peak, reset ([`Holders`]); read
    /// before [`SoundBus::line`] starts the next window.
    pub fn take_holders(&self) -> Holders {
        use std::sync::atomic::Ordering::Relaxed;
        let mut n = self.holders.iter().map(|stored| stored.swap(0, Relaxed));
        let mut holders = Holders::default();
        for bank in holders.banks.iter_mut() {
            *bank = n.next().unwrap_or(0);
        }
        for rest in [
            &mut holders.streams,
            &mut holders.music,
            &mut holders.ginsu,
            &mut holders.engine,
            &mut holders.front_end,
        ] {
            *rest = n.next().unwrap_or(0);
        }
        holders
    }

    /// The bus's counts for the run log's line (item 91, N81), the window's
    /// reset: the mixer's counts, the pool's, `thread`'s timing (the sound
    /// thread's, since the one sum the whole tick's) and since MIX G5 (ours,
    /// after the older fields, which stay where the logs' readers find them)
    /// the renders' mean and 99th percentile, the dry gaps, the sum's peak
    /// before the clip and the voices it sounded and the window's steals.
    pub fn line(&self, thread: crate::engine_audio::TimingReport) -> String {
        use std::sync::atomic::Ordering::Relaxed;
        let stat = |k: usize| self.stats[k].load(Relaxed);
        let steals = self.steals.swap(0, Relaxed);
        let last = match stat(8) {
            0 => String::new(),
            last => format!(
                "  last refused s{}:{:#06X}",
                (last >> 16) - 1,
                last & 0xFFFF
            ),
        };
        format!(
            "instances {} voices {} refused {} ticks {}  pool peak {} of {} stolen {} refused {}  worst gap {:.1} ms render {:.1} ms late {} clipped {}  {} voices at peak {} steals {}{last}",
            stat(0),
            stat(1),
            stat(2),
            stat(3),
            self.stats[4].swap(0, Relaxed),
            crate::voice_pool::VOICES,
            stat(5),
            stat(6),
            thread.worst_gap_ms,
            thread.worst_render_ms,
            thread.late,
            thread.clipped,
            thread.line(),
            thread.peak_voices,
            steals,
        )
    }
}

// ------------------------------------------------------------ the one sum

/// The engine ring's frames: two of the engine's grains.
pub const ENGINE_RING_FRAMES: usize = 2 * crate::engine_audio::GRAIN_FRAMES;
/// Its samples, interleaved stereo: a power of two, for the wrap.
const ENGINE_RING_SAMPLES: usize = 2 * ENGINE_RING_FRAMES;
const _: () = assert!(ENGINE_RING_SAMPLES.is_power_of_two());

/// The engine's grains on their way to the one sum (MIX G7; the ring and
/// the engine's thread of its own are ours, ruling 38, the CPU split across
/// cores 1 and 2): the engine thread renders its 1,024-frame grains as it
/// did for its own port, unclipped, and pushes one whenever one fits; the
/// sound thread pulls them a 960-frame tick at a time ([`EnginePuller`]).
/// The grains are the old port's, cut at other places: the engine sounds
/// sample for sample as it did. One producer and one consumer, neither ever
/// waiting on the other: the f32s' bits in atomics, the write and read
/// counts running on and wrapping, each written by its own side (as
/// `music_tap`'s ring). Two grains deep: a tick finds between one and two
/// grains waiting while the engine keeps up.
pub struct EngineRing {
    samples: Box<[std::sync::atomic::AtomicU32]>,
    /// Samples written, the engine thread's.
    head: std::sync::atomic::AtomicUsize,
    /// Samples read, the sound thread's.
    tail: std::sync::atomic::AtomicUsize,
    /// An engine thread feeds it: set after its first grain, cleared as it
    /// ends, so a car switch's gap is not counted dry.
    active: std::sync::atomic::AtomicBool,
    /// What the last grain sounded, for the voice pool (N81): the Ginsu
    /// streams in the low byte, the AEMS voices playing (the racers' with
    /// them) in the next.
    sounding: std::sync::atomic::AtomicU32,
    /// Since the log last read them (MIX G5's dry, for the engine, ours):
    /// the ticks that found less than a tick waiting while an engine fed
    /// the ring, and the fewest frames a tick found (`u32::MAX` for none).
    dry: std::sync::atomic::AtomicU32,
    least: std::sync::atomic::AtomicU32,
}

impl EngineRing {
    pub fn new() -> std::sync::Arc<EngineRing> {
        use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize};
        std::sync::Arc::new(EngineRing {
            samples: (0..ENGINE_RING_SAMPLES)
                .map(|_| AtomicU32::new(0))
                .collect(),
            head: AtomicUsize::new(0),
            tail: AtomicUsize::new(0),
            active: AtomicBool::new(false),
            sounding: AtomicU32::new(0),
            dry: AtomicU32::new(0),
            least: AtomicU32::new(u32::MAX),
        })
    }

    /// Frames waiting.
    pub fn queued(&self) -> usize {
        use std::sync::atomic::Ordering::Acquire;
        self.head
            .load(Acquire)
            .wrapping_sub(self.tail.load(Acquire))
            .min(ENGINE_RING_SAMPLES)
            / 2
    }

    /// Frames free: the engine renders a grain whenever one fits.
    pub fn room(&self) -> usize {
        ENGINE_RING_FRAMES - self.queued()
    }

    /// The engine thread's: a grain's two sides in, as many frames as fit;
    /// the frames pushed.
    pub fn push(&self, left: &[f32], right: &[f32]) -> usize {
        use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let head = self.head.load(Relaxed);
        let waiting = head
            .wrapping_sub(self.tail.load(Acquire))
            .min(ENGINE_RING_SAMPLES);
        let frames = left
            .len()
            .min(right.len())
            .min((ENGINE_RING_SAMPLES - waiting) / 2);
        for (k, (l, r)) in left.iter().zip(right).take(frames).enumerate() {
            let at = head.wrapping_add(2 * k);
            self.samples[at & (ENGINE_RING_SAMPLES - 1)].store(l.to_bits(), Relaxed);
            self.samples[at.wrapping_add(1) & (ENGINE_RING_SAMPLES - 1)]
                .store(r.to_bits(), Relaxed);
        }
        self.head.store(head.wrapping_add(2 * frames), Release);
        frames
    }

    pub fn set_active(&self, active: bool) {
        self.active
            .store(active, std::sync::atomic::Ordering::Release);
    }

    pub fn active(&self) -> bool {
        self.active.load(std::sync::atomic::Ordering::Acquire)
    }

    /// The engine thread's voices: its Ginsu streams and the AEMS voices
    /// playing, the racers' with them.
    pub fn set_sounding(&self, streams: u8, voices: u8) {
        self.sounding.store(
            u32::from(streams) | u32::from(voices) << 8,
            std::sync::atomic::Ordering::Relaxed,
        );
    }

    pub fn sounding(&self) -> (u8, u8) {
        let packed = self.sounding.load(std::sync::atomic::Ordering::Relaxed);
        (packed as u8, (packed >> 8) as u8)
    }

    /// The dry ticks and the fewest frames a tick found since the last
    /// call, none if no engine fed it; each reset.
    pub fn take_window(&self) -> (u32, Option<u32>) {
        use std::sync::atomic::Ordering::Relaxed;
        let least = self.least.swap(u32::MAX, Relaxed);
        (
            self.dry.swap(0, Relaxed),
            (least != u32::MAX).then_some(least),
        )
    }
}

/// The sound thread's side of the [`EngineRing`]: the last frame given,
/// for the carry when the ring runs short, and the fade back in.
#[derive(Clone, Copy, Debug, Default)]
pub struct EnginePuller {
    given: [f32; 2],
    /// Frames of `given` taken away since the ring ran short.
    decaying: u8,
    /// The ring ran short: its next frame fades in.
    starved: bool,
    fade_in: Option<u8>,
    /// A frame has come.
    primed: bool,
}

impl EnginePuller {
    /// One tick of the engine added into `out`, the one sum's stereo pairs:
    /// as many frames as wait; then, short (the engine thread late, ended
    /// at a car switch or not yet started), the last frame given taken away
    /// over 16 frames as the original's carry ([`DECLICK`], `0x72886C`),
    /// never a dead stop, and the frames coming again faded in over 16 (ours,
    /// as `music_tap`'s). The frames taken.
    pub fn pull(&mut self, ring: &EngineRing, out: &mut [f32]) -> usize {
        use std::sync::atomic::Ordering::{Acquire, Relaxed, Release};
        let head = ring.head.load(Acquire);
        let mut tail = ring.tail.load(Relaxed);
        let waiting = head.wrapping_sub(tail).min(ENGINE_RING_SAMPLES) / 2;
        let active = ring.active();
        if self.primed && active {
            ring.least.fetch_min(waiting as u32, Relaxed);
        }
        let mut taken = 0usize;
        for pair in out.chunks_exact_mut(2) {
            if taken < waiting {
                let left = ring.samples[tail & (ENGINE_RING_SAMPLES - 1)].load(Relaxed);
                let right =
                    ring.samples[tail.wrapping_add(1) & (ENGINE_RING_SAMPLES - 1)].load(Relaxed);
                tail = tail.wrapping_add(2);
                taken += 1;
                if std::mem::take(&mut self.starved) {
                    self.fade_in = Some(0);
                }
                let fade = match self.fade_in {
                    Some(k) => {
                        self.fade_in = (k + 1 < 16).then_some(k + 1);
                        f32::from(k + 1) / 17.0
                    }
                    None => 1.0,
                };
                let frame = [f32::from_bits(left) * fade, f32::from_bits(right) * fade];
                pair[0] += frame[0];
                pair[1] += frame[1];
                self.given = frame;
                self.decaying = 0;
                self.primed = true;
                continue;
            }
            self.starved |= self.primed;
            if let Some(c) = DECLICK.get(usize::from(self.decaying)) {
                pair[0] += self.given[0] * c;
                pair[1] += self.given[1] * c;
                self.decaying += 1;
            } else {
                self.given = [0.0; 2];
            }
        }
        ring.tail.store(tail, Release);
        if taken < out.len() / 2 && active && self.primed {
            ring.dry.fetch_add(1, Relaxed);
        }
        taken
    }
}

/// The one sum (MIX G7; canon: `0x7292BC`..`0x729573` sums every voice,
/// every stream and the reverb's return in f32 a speaker, no limiter and no
/// division by the voices, and `0x72CAC7` converts it to 16 bits once): the
/// sound thread's sources, each at its own options, channel gains and hold,
/// summed in f32, saturated once and handed to the one MAIN port at
/// 32,768. The sources are the
/// effects (every bank instance and stream), the front end's two banks,
/// never held, the soundtrack (its tap sent on the effects' bus, its two
/// channels in their pool, at its own gain, MIX G9, and under the
/// director's hold alone), and the engine's grains (the player's, its
/// reverb's return and the racers'), made on the engine's own thread into
/// the [`EngineRing`]. The movies keep their own port. Until 2026-10-21 the
/// effects, the front end and the engine each had a port (the engine's a
/// BGM port, which the Vita mutes for the owner's own music), each clipped
/// alone, and the Vita's mixer summed them, that sum's clipping never
/// measured.
/// Since 2026-12-27 the sum is turned down for the moment it would pass
/// full scale ([`Limiter`], ours): a sum under it is the original's.
pub struct Output {
    /// The car's and the world's sounds; the soundtrack's tap comes on its
    /// commands.
    pub effects: std::sync::Arc<SoundBus>,
    /// The front end's banks (`fe_sounds`).
    pub front_end: std::sync::Arc<SoundBus>,
    /// The engine's grains.
    pub engine: std::sync::Arc<EngineRing>,
    running: std::sync::atomic::AtomicBool,
    /// The sound thread's timing (item 91, MIX G5): the whole tick, every
    /// source and the one clip, and the port's dropouts.
    pub timing: crate::engine_audio::Timing,
    /// The soundtrack's pulls as a source's (MIX G5, G7): its render and
    /// its peak before the sum.
    pub music_timing: crate::engine_audio::Timing,
    /// The window's frames the limiter turned down and its least gain in
    /// thousandths ([`Limiter`]).
    limited: [std::sync::atomic::AtomicU32; 2],
}

/// What the sound thread keeps from tick to tick for the [`Output`].
pub struct Sum {
    effects: Mixer,
    front_end: Mixer,
    engine: EnginePuller,
    /// The tick's one f32 sum, stereo pairs.
    mixed: Vec<f32>,
    /// When the last tick started, for the timing (item 91).
    ticked: Option<std::time::Instant>,
    /// The sum's hold under full scale.
    limiter: Limiter,
}

impl Default for Sum {
    /// No kept instances: the tests' sum.
    fn default() -> Self {
        Sum::with_kept(0, 0)
    }
}

/// The world's mixer's kept instances (the push's group 34, ours): the
/// original's caps over the world's eight banks sum to 78 and over a car's
/// five to 48 (each entry's `+0x1E`, `0x7210A0`), and the port's most at once
/// was 74 (run 0085). At about 4 KiB an instance that is about half a MiB,
/// held for the thread's life.
pub const EFFECTS_KEPT: usize = 128;
/// The front end's: the caps of `FE_MB` (4 and 8) and `FE_COMMON_MB` (8).
pub const FRONT_END_KEPT: usize = 20;

impl Sum {
    /// The sound thread's state, its two mixers with `effects` and
    /// `front_end` kept instances ([`Mixer::with_kept`]), made on the game's
    /// thread before the sound thread starts.
    pub fn with_kept(effects: usize, front_end: usize) -> Sum {
        Sum {
            effects: Mixer::with_kept(effects),
            front_end: Mixer::with_kept(front_end),
            engine: EnginePuller::default(),
            mixed: Vec::with_capacity(2 * TICK_FRAMES),
            ticked: None,
            limiter: Limiter::default(),
        }
    }

    /// The effects' mixer, its pool the one every sound's voices are held
    /// in (N81).
    pub fn effects(&self) -> &Mixer {
        &self.effects
    }

    /// The same, to change (`soundsweep`).
    #[allow(dead_code)]
    pub fn effects_mut(&mut self) -> &mut Mixer {
        &mut self.effects
    }
}

impl Output {
    /// The output's sources, the effects and the front end at `volume` (of
    /// [`crate::engine_audio::VOLUME_MAX`]: the options where no channel
    /// carries them, as at the start before the mix maps are wired).
    pub fn new(volume: i32) -> std::sync::Arc<Output> {
        use std::sync::atomic::AtomicBool;
        std::sync::Arc::new(Output {
            effects: SoundBus::new(volume),
            front_end: SoundBus::new(volume),
            engine: EngineRing::new(),
            running: AtomicBool::new(true),
            timing: crate::engine_audio::Timing::default(),
            music_timing: crate::engine_audio::Timing::default(),
            limited: [
                std::sync::atomic::AtomicU32::new(0),
                std::sync::atomic::AtomicU32::new(1000),
            ],
        })
    }

    pub fn running(&self) -> bool {
        self.running.load(std::sync::atomic::Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.running
            .store(false, std::sync::atomic::Ordering::Relaxed);
    }

    /// The sound thread's tick: every source into the one f32 sum, at its
    /// own levels and hold, then one saturation into `out` (stereo pairs,
    /// [`TICK_FRAMES`] of them for the port).
    pub fn tick(&self, sum: &mut Sum, out: &mut [i16]) {
        let started = std::time::Instant::now();
        let gap = sum
            .ticked
            .replace(started)
            .map_or(0, |last| started.duration_since(last).as_micros() as u32);
        let mut mixed = std::mem::take(&mut sum.mixed);
        mixed.clear();
        mixed.resize(out.len(), 0.0);
        // The engine's grains at its levels and through its own hold, its
        // reverb's return in them (`0x729309`'s FX bus out, `0x72655A`).
        let (streams, engine) = self.engine.sounding();
        sum.engine.pull(&self.engine, &mut mixed);
        let mut voices = u32::from(streams) + u32::from(engine);
        {
            // The front end, never held: the menus and the shops hold the
            // world, not it.
            self.front_end
                .tick_into(&mut sum.front_end, &mut mixed, false);
            let front_end = sum.front_end.voices();
            // The engine's and the front end's voices in the effects' pool
            // by their counts: the original's 64 are one pool (N81).
            sum.effects
                .set_held(streams, engine, front_end.min(255) as u8);
            self.effects
                .tick_into(&mut sum.effects, &mut mixed, self.effects.paused());
            voices += (front_end + sum.effects.voices()) as u32;
            // The soundtrack, a source of its own: at its own gain and the
            // director's hold alone, so a shop's or the car lot's music
            // plays while the effects are held.
            let pulled = std::time::Instant::now();
            if let Some(peak) = sum.effects.mix_music(&mut mixed) {
                // One stream, as the mixer counts its others.
                self.music_timing.peak(peak, 1);
                let budget = (out.len() / 2) as u64 * 1_000_000 / u64::from(OUTPUT_RATE);
                self.music_timing.record(
                    0,
                    pulled.elapsed().as_micros() as u32,
                    budget as u32,
                    &[],
                );
            }
        }
        // Audio Mode's Mono (`0x721681`), before the peak and the clip.
        if mono() {
            downmix(&mut mixed);
        }
        // The sum's peak before its one clip (MIX G5).
        let peak = mixed
            .iter()
            .fold(0.0f32, |most, sample| most.max(sample.abs()));
        // Held under full scale for the moment it would pass it (ours).
        let (limited, least) = sum.limiter.run(&mut mixed);
        if limited > 0 {
            use std::sync::atomic::Ordering::Relaxed;
            self.limited[0].fetch_add(limited, Relaxed);
            self.limited[1].fetch_min((least * 1000.0) as u32, Relaxed);
        }
        saturate(&mixed, 1.0, out);
        sum.mixed = mixed;
        self.timing.peak(peak, voices);
        let budget = (out.len() / 2) as u64 * 1_000_000 / u64::from(OUTPUT_RATE);
        self.timing.record(
            gap,
            started.elapsed().as_micros() as u32,
            budget as u32,
            out,
        );
    }

    /// The one sound line (MIX G5, G7), the window's counters reset: the
    /// effects' counts and the pool's, the sound thread's timing, then each
    /// source's render: the effects', the front end's (with its counts), the
    /// music's and the engine's on its own thread (`engine`, its voice, with
    /// the racers', the ring's dry ticks and the fewest milliseconds a tick
    /// found waiting); last, the kept pools' misses, the effects' and the
    /// front end's; last of all the pool's holders at the window's peak
    /// ([`Holders`]). On the game's thread, it sweeps both buses' hand-backs.
    pub fn report_line(&self, engine: Option<&crate::engine_audio::EngineVoice>) -> String {
        use std::fmt::Write;
        use std::sync::atomic::Ordering::Relaxed;
        // The game's thread: what the sound thread let go of freed here too.
        self.effects.sweep();
        self.front_end.sweep();
        let holders = self.effects.take_holders();
        let mut line = self.effects.line(self.timing.take());
        let effects = self.effects.timing.take();
        let front_end = self.front_end.timing.take();
        let music = self.music_timing.take();
        let _ = write!(
            line,
            "  effects {}  front end instances {} voices {} {}  music {}",
            source_line(&effects),
            self.front_end.stats[0].load(Relaxed),
            self.front_end.stats[1].load(Relaxed),
            source_line(&front_end),
            source_line(&music),
        );
        let (dry, least) = self.engine.take_window();
        match engine {
            Some(voice) => {
                let timing = voice.timing.take();
                let (racers, misses) = voice.take_racers();
                let _ = write!(
                    line,
                    "  engine {} racers {racers} lock misses {misses} ring dry {dry} least ahead {}",
                    source_line(&timing),
                    match least {
                        Some(frames) =>
                            format!("{:.1} ms", frames as f32 * 1000.0 / OUTPUT_RATE as f32),
                        None => "-".to_string(),
                    },
                );
            }
            None => line.push_str("  engine none"),
        }
        // The kept pools' misses, each an allocation on the sound thread
        // (the push's group 34), after every older field (MIX G5's rule).
        let _ = write!(
            line,
            "  kept misses {} front end {}",
            self.effects.stats[7].load(Relaxed),
            self.front_end.stats[7].load(Relaxed),
        );
        // The pool's holders at the window's peak (the push's group 54).
        let _ = write!(line, "  holders {}", holders.line());
        // The limiter's window (ours), after every older field.
        let frames = self.limited[0].swap(0, Relaxed);
        let least = self.limited[1].swap(1000, Relaxed).max(1) as f32 / 1000.0;
        let _ = write!(
            line,
            "  limited {frames} frames least gain {:.1} dB",
            20.0 * least.log10()
        );
        line
    }
}

/// A source's part of the one line: its renders and its peak before the
/// sum.
fn source_line(timing: &crate::engine_audio::TimingReport) -> String {
    format!(
        "render mean {:.2} ms p99 {:.1} ms worst {:.1} ms late {} peak {} dBFS voices at peak {}",
        timing.mean_render_ms,
        timing.p99_render_ms,
        timing.worst_render_ms,
        timing.late,
        match timing.peak_dbfs() {
            Some(db) => format!("{db:+.1}"),
            None => "-inf".to_string(),
        },
        timing.peak_voices,
    )
}
