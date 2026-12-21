//! The reverb's effect programs and their bus (item 38; research note N24,
//! `tools/research-next/NEXT.md` and `n24_handover_spec.json`, components
//! `n24_fx_decoder_spec.json`, `n24_dsp_spec.json` and `n24_bus_spec.json`).
//!
//! **A file** (`SOUND/FXEDIT/*.fx`, twelve of them, loaded by `0x721A3C`,
//! `0x727133`, `0x726DB3`): a 56-byte header of big-endian words, the magic
//! `46 58 0B 00`, the length, six node counts and six connection counts, one
//! pair a channel program 1 to 6; then each program's nodes and its 12-byte
//! connections in order. A node is its opcode, its output tag and big-endian
//! 16-bit words, its size the opcode's (`0x818A08`). A connection is the
//! source and destination node (big-endian 32-bit), the source's output port,
//! the destination's input port and two bytes kept. Only programs 1 and 2 are
//! authored.
//!
//! **A program** (`0x726DB3`, `0x7268BF`): the device's channel count picks
//! the program, falling back to the first lower one with nodes. Each node is
//! set from its words at the output rate (`0x727133` passes `[0x8B44C6]`),
//! each connection fills the destination's input once (`0x72A26D` refuses an
//! occupied one), and a node's tag registers it as an output by
//! `0x8188DD`'s table; a split's tag is two, its low and high nibble.
//!
//! **The nodes** (`0x726CC6`'s switch), every arithmetic step wide (`f64`,
//! the x87's register) and an `f32` stored where the instructions store:
//! 0 the bus's input, read on from where the last read stopped; 1 a one-pole
//! low-pass whose history stays wide through a block (`0x72D8B0`); 3 a
//! symmetric nine-tap filter (`0x72D616`) from the executable's own sine and
//! cosine series (`0x72A032`, `0x72A0AE`); 5 a two-pole resonator with a
//! copy bypass (`0x72A6F8`); 6 a gain; 7 an all-pass delay on a ring of 16
//! times a prime (`0x72D567`, `0x7339E9`), four samples unrolled with lanes
//! 2 and 3 stored (`0x72A481`); 8 a sum of two inputs; 9 a split that runs
//! its input once for two readers (`0x72A2F3`).
//!
//! **The bus** (`0x72655A`): its activity count goes up a block and the bus
//! rests from 3,000; a voice's nonzero send sets it to 0 (`0x729499`) and a
//! program's install to 3,000 (`0x726C6E`). Each output node is run once,
//! mixed into its channel at its level and copied to the channels the
//! duplicate table names (`0x8183F8`); the levels are six ones (`0x7268BF`)
//! with a 16-sample ramp when they change (`0x728957`); then the input is
//! cleared. The sum is `0x72C3E0`'s on an SSE machine, the product stored
//! before it is added, or `0x72C360`'s wide product.
//!
//! The executable's tables and constants are read from `SPEED2.EXE`; the
//! twelve files are the original's, from `nfsu2/`.

/// `0x818A08`: each opcode's record size in a file.
pub const RECORD_SIZE: [usize; 10] = [4, 8, 4, 4, 8, 8, 4, 8, 4, 4];
/// `0x8189E0`: each opcode's state size (kept for the decoder's check).
pub const STATE_SIZE: [usize; 10] = [32, 40, 88, 88, 88, 64, 32, 52, 36, 40];
/// A file's header, bytes.
pub const HEADER_BYTES: usize = 56;
/// A connection, bytes.
pub const CONNECTION_BYTES: usize = 12;
/// The bus's activity count a fresh program starts at and rests from
/// (`0x726C6E`, `0x72655A`).
pub const RESTING: i32 = 3_000;

/// A constant of the executable, by its bits.
const fn c(bits: u32) -> f64 {
    f32::from_bits(bits) as f64
}

/// `0x7A0700`: 1/256.
const SCALE_256: f64 = c(0x3B80_0000);
/// `0x78A94C`: about 1/127.
pub const SCALE_127: f64 = c(0x3C01_0204);
/// `0x7C6A34`: the tiny number the resonator and the delay add.
const TINY: f64 = c(0x1E3C_E508);
/// `0x7C6A38`: 2/pi, the resonator's width gate.
const WIDTH_GATE: f64 = c(0x3F22_F983);
/// `0x7850EC`: the nine-tap filter's highest cutoff, 0.8.
const CUT_LIMIT: f64 = c(0x3F4C_CCCD);
/// `0x786D98`, `0x786D9C`: pi and 2 pi.
const PI: f64 = c(0x4049_0FDB);
const TAU: f64 = c(0x40C9_0FDB);
/// `0x78D9B4`, `0x7C6A7C`: the window's 0.54 and 0.46.
const WINDOW_A: f64 = c(0x3F0A_3D71);
const WINDOW_B: f64 = c(0x3EEB_851F);
/// `0x78449C`: pi/4, the window's step.
const QUARTER_PI: f64 = c(0x3F49_0FDB);
/// `0x784260`: 0.5.
const HALF: f64 = c(0x3F00_0000);
/// `0x786DB0`, `0x786DAC`, `0x786DA8`, `0x786DA4`, `0x7C6A24`: the cosine's
/// terms from x^4.
const COS: [f64; 5] = [
    c(0x3D2A_AAAB),
    c(0x3AB6_0B61),
    c(0x37D0_0D01),
    c(0x3493_F27E),
    c(0x310F_76C8),
];
/// `0x786D94`, `0x7C6A30`, `0x786D8C`, `0x786D88`, `0x7C6A2C`, `0x7C6A28`:
/// the sine's terms from x^3.
const SIN: [f64; 6] = [
    c(0x3E2A_AAAB),
    c(0x3C08_8885),
    c(0x3950_0D01),
    c(0x3638_EF1D),
    c(0x32D7_322B),
    c(0x2F30_9211),
];
/// `0x785B6C`, `0x787B5C`, `0x7C6A78`, `0x7C6A74`, `0x7C6A70`, `0x7C6A6C`:
/// the square root's series.
const ROOT: [f64; 6] = [
    c(0xBE80_0000),
    c(0xBF00_0000),
    c(0xBF20_0000),
    c(0xBF33_3333),
    c(0xBF40_0000),
    c(0xBF49_23A3),
];
/// `0x7C69E4`: about 1/17, the level ramp's step.
const RAMP_STEP: f64 = c(0x3D70_F0F1);

/// `x` as an `f32` stores it, held wide.
#[inline]
fn f(x: f64) -> f64 {
    x as f32 as f64
}

/// `s` plus [`TINY`] as the x87 stores it in an `f32`. The tiny number
/// moves a store only off an exact tie, and the x87's 64-bit significand
/// keeps it only under 0.25; a wide `f64` loses it, so a tie under 0.25 is
/// broken upward here.
#[inline]
fn store_plus_tiny(s: f64) -> f32 {
    let z = s + TINY;
    if z == s && s.abs() < 0.25 && s.to_bits() & 0x1FFF_FFFF == 0x1000_0000 {
        let r = s as f32;
        if f64::from(r) > s {
            return r;
        }
        let up = if r > 0.0 {
            r.to_bits() + 1
        } else {
            r.to_bits() - 1
        };
        return f32::from_bits(up);
    }
    z as f32
}

// ---------------------------------------------------------------- the file

/// One node's record.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub opcode: u8,
    /// Byte 1: the output it feeds, 0 none; a split's two nibbles.
    pub tag: u8,
    /// Its bytes, the opcode and tag included.
    pub raw: Vec<u8>,
    /// Where it starts in the file.
    pub offset: usize,
}

impl Record {
    /// The signed big-endian word at byte `at` of the record, 0 past it.
    pub fn word(&self, at: usize) -> i32 {
        match self.raw.get(at..at + 2) {
            Some(b) => i32::from(i16::from_be_bytes([b[0], b[1]])),
            None => 0,
        }
    }
}

/// One connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Connection {
    pub source: i32,
    pub destination: i32,
    pub source_port: u8,
    pub destination_port: u8,
    pub tail: [u8; 2],
    pub offset: usize,
}

/// One channel program.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Program {
    pub records: Vec<Record>,
    pub connections: Vec<Connection>,
    pub record_start: usize,
    pub connection_start: usize,
}

/// A whole `.fx` file.
#[derive(Clone, Debug, PartialEq)]
pub struct FxFile {
    /// The header's fourteen words, signed big-endian (`0x72A195`).
    pub header: [i32; 14],
    /// Programs 1 to 6.
    pub programs: Vec<Program>,
}

impl FxFile {
    /// The file read to its end, or why not.
    pub fn parse(bytes: &[u8]) -> Result<FxFile, String> {
        if bytes.len() < HEADER_BYTES {
            return Err(format!("{} bytes, under the header", bytes.len()));
        }
        if bytes[..4] != [0x46, 0x58, 0x0B, 0x00] {
            return Err(format!("magic {:02X?}", &bytes[..4]));
        }
        let mut header = [0i32; 14];
        for (i, word) in header.iter_mut().enumerate() {
            let at = 4 * i;
            *word = i32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
        }
        if header[1] as usize != bytes.len() {
            return Err(format!(
                "length word {} of {} bytes",
                header[1],
                bytes.len()
            ));
        }
        let mut at = HEADER_BYTES;
        let mut programs = Vec::with_capacity(6);
        for p in 0..6 {
            let commands = header[2 + p];
            let links = header[8 + p];
            if commands < 0 || links < 0 {
                return Err(format!("program {} counts {commands} {links}", p + 1));
            }
            let mut program = Program {
                record_start: at,
                ..Program::default()
            };
            for _ in 0..commands {
                let opcode = *bytes.get(at).ok_or("records past the end")?;
                let size = *RECORD_SIZE
                    .get(usize::from(opcode))
                    .ok_or_else(|| format!("opcode {opcode} at {at}"))?;
                let raw = bytes
                    .get(at..at + size)
                    .ok_or("a record past the end")?
                    .to_vec();
                program.records.push(Record {
                    opcode,
                    tag: raw[1],
                    raw,
                    offset: at,
                });
                at += size;
            }
            program.connection_start = at;
            for _ in 0..links {
                let b = bytes
                    .get(at..at + CONNECTION_BYTES)
                    .ok_or("a connection past the end")?;
                program.connections.push(Connection {
                    source: i32::from_be_bytes([b[0], b[1], b[2], b[3]]),
                    destination: i32::from_be_bytes([b[4], b[5], b[6], b[7]]),
                    source_port: b[8],
                    destination_port: b[9],
                    tail: [b[10], b[11]],
                    offset: at,
                });
                at += CONNECTION_BYTES;
            }
            programs.push(program);
        }
        if at != bytes.len() {
            return Err(format!("{at} of {} bytes read", bytes.len()));
        }
        Ok(FxFile { header, programs })
    }

    /// `0x726DB3`: the program for `channels` outputs, else the first lower
    /// one with nodes; its number, 1 to 6.
    pub fn select(&self, channels: usize) -> Option<usize> {
        (1..=channels.min(6))
            .rev()
            .find(|&p| !self.programs[p - 1].records.is_empty())
    }
}

// ---------------------------------------------------------------- tables

/// `0x8188DD + 36 program + 6 channels + tag`, tags 0 to 6, for the
/// programs and channel counts the original's files and devices use: the
/// output slot a tag feeds. Slot 0 is written and never read; tag 0 of
/// program 1 on one channel reads the byte before the row, 255.
pub fn output_slot(program: usize, channels: usize, tag: u8) -> Option<usize> {
    let row: [u8; 7] = match (program, channels) {
        (1, 1) => [255, 1, 0, 0, 0, 0, 0],
        (1, 2) | (1, 6) => [0, 1, 0, 0, 0, 0, 0],
        (2, 1) => [0; 7],
        (2, 2) => [0, 1, 2, 0, 0, 0, 0],
        (2, 6) => [0, 1, 4, 0, 0, 0, 0],
        _ => return None,
    };
    row.get(usize::from(tag)).map(|&slot| usize::from(slot))
}

/// `0x8183F8 + 216 (program - 1) + 36 (channels - 1) + 6 source`: the
/// channels an output's waveform is copied to, -1 none.
pub fn duplicates(program: usize, channels: usize, source: usize) -> [i8; 6] {
    const NONE: [i8; 6] = [-1; 6];
    match (program, channels, source) {
        (1, 2, 0) => [1, -1, -1, -1, -1, -1],
        (1, 6, 0) => [1, 2, 3, 4, 5, -1],
        (2, 6, 0) => [1, 2, -1, -1, -1, -1],
        (2, 6, 3) => [4, -1, -1, -1, -1, -1],
        _ => NONE,
    }
}

// ---------------------------------------------------------------- the series

/// `0x72A032`'s and `0x72A0AE`'s reduction: the stored argument less 2 pi
/// while over it.
fn reduce(x: f64) -> f64 {
    let mut x = f(x);
    while x > TAU {
        x -= TAU;
    }
    x
}

/// `0x72A032`: the cosine series, wide.
pub fn cosine(x: f64) -> f64 {
    let x = reduce(x);
    let x2 = x * x;
    let x4 = x2 * x2;
    let x6 = x4 * x2;
    let x8 = x4 * x4;
    let mut y = 1.0 - x2 * HALF;
    y += x4 * COS[0];
    y -= x6 * COS[1];
    y += x8 * COS[2];
    y -= (x8 * x2) * COS[3];
    y += (x6 * x6) * COS[4];
    y
}

/// `0x72A0AE`: the sine series, wide; x^11 is stored.
pub fn sine(x: f64) -> f64 {
    let x = reduce(x);
    let x2 = x * x;
    let x3 = x2 * x;
    let x5 = x3 * x2;
    let x7 = x5 * x2;
    let x9 = x7 * x2;
    let x11 = f(x9 * x2);
    let mut y = x - x3 * SIN[0];
    y += x5 * SIN[1];
    y -= x7 * SIN[2];
    y += x9 * SIN[3];
    y -= x11 * SIN[4];
    y += (x11 * x2) * SIN[5];
    y
}

/// `0x72D581`: the square root's series of the stored argument, its terms
/// added from the last.
pub fn root_series(x: f64) -> f64 {
    let x = f(x);
    let mut terms = [0.0f64; 7];
    terms[0] = HALF * x;
    for (i, k) in ROOT.iter().enumerate() {
        terms[i + 1] = (terms[i] * x) * k;
    }
    let mut y = terms[6];
    for t in terms[..6].iter().rev() {
        y += t;
    }
    y + 1.0
}

/// `0x72D567`, `0x7339E9`: a delay's ring, samples: 16 times the first
/// prime at or over `max(3, rate * (delay / 16) / 1000)`, the product kept
/// to 32 bits and both divisions truncated.
pub fn delay_length(rate: i32, delay: i32) -> usize {
    let q = delay / 16;
    let product = rate.wrapping_mul(q);
    let mut n = (product / 1000).max(3);
    while !prime(n) {
        n += 1;
    }
    n as usize * 16
}

fn prime(n: i32) -> bool {
    let mut d = 2;
    while d * d <= n {
        if n % d == 0 {
            return false;
        }
        d += 1;
    }
    true
}

// ---------------------------------------------------------------- the nodes

/// A node's arithmetic and what it keeps.
#[derive(Clone, Debug, PartialEq)]
pub enum Kernel {
    /// 0: the bus's input.
    Input,
    /// 1: `+0x20` the history's weight, `+0x24` the input's, `+0x1C` the
    /// history as stored at a block's end.
    OnePole { a: f32, b: f32, history: f32 },
    /// 3: the five coefficients outermost first, the centre last
    /// (`+0x3C`..), the cutoff (`+0x50`), the eight inputs before, newest
    /// first (`+0x1C`..).
    Fir {
        coefficients: [f32; 5],
        cutoff: f32,
        history: [f32; 8],
    },
    /// 5: the rate (`+0x1C`), the centre and width (`+0x20`, `+0x24`), the
    /// pole's radius and cosine term (`+0x28`, `+0x2C`), the gain
    /// (`+0x30`) and the last two outputs (`+0x38`, `+0x3C`).
    Resonant {
        rate: i32,
        centre: f32,
        width: f32,
        radius: f32,
        pole: f32,
        gain: f32,
        history: [f32; 2],
    },
    /// 6: the gain (`+0x1C`).
    Gain { gain: f32 },
    /// 7: the feedback and its negative (`+0x2C`, `+0x30`), the ring and
    /// where it stands (`+0x24`).
    Delay {
        feedback: f32,
        negative: f32,
        ring: Vec<f32>,
        cursor: usize,
    },
    /// 8: two inputs summed.
    Sum,
    /// 9: the cached block and the phase words (`+0x24` reset next,
    /// `+0x26` fresh needed).
    Split { reset: bool, fresh: bool },
}

/// A node's parameter words as the graph's initializer hands them to its
/// setter (`0x726977`, `0x7269FD`, `0x726A86`, `0x726AE4`, `0x726B14`).
pub fn parameters(record: &Record, rate: i32) -> Vec<i32> {
    let w = |at| record.word(at);
    match record.opcode {
        1 => vec![w(4) << 8, rate << 8, w(6)],
        3 => vec![w(2) << 8, rate << 8],
        5 => vec![w(2) << 8, rate << 8, w(4) << 8, w(6)],
        6 => vec![w(2)],
        7 => vec![w(2), rate << 8, w(4) << 8],
        _ => Vec::new(),
    }
}

impl Kernel {
    /// The node set from its record at `rate` (the initializer and the
    /// setter, `0x72AABE`, `0x72A981`, `0x72A817`, `0x72A6E4`, `0x72A602`).
    pub fn new(record: &Record, rate: i32) -> Option<Kernel> {
        let p = parameters(record, rate);
        Some(match record.opcode {
            0 => Kernel::Input,
            1 => {
                let q = f64::from(2 * p[0]) / f64::from(p[1]);
                let b = f(q);
                let a = f(1.0 - q);
                let gain = f64::from(p[2]);
                Kernel::OnePole {
                    a: ((gain * a) * SCALE_256) as f32,
                    b: ((gain * b) * SCALE_256) as f32,
                    history: 0.0,
                }
            }
            3 => {
                let (coefficients, cutoff) = fir(p[0], p[1]);
                Kernel::Fir {
                    coefficients,
                    cutoff,
                    history: [0.0; 8],
                }
            }
            5 => {
                let (freq, rate, width) = (p[0] >> 8, p[1] >> 8, p[2] >> 8);
                let gain = f(f64::from(p[3]) * SCALE_256);
                let r = 1.0 - (f64::from(width) * PI) / f64::from(rate);
                let r2 = f(r * r);
                let pole = ((f(r) + f(r)) / (r2 + 1.0))
                    * cosine(f((f64::from(freq) * TAU) / f64::from(rate)));
                let scale = f((root_series(f(-(pole * pole))) * (1.0 - r2)) * gain);
                Kernel::Resonant {
                    rate,
                    centre: freq as f32,
                    width: width as f32,
                    radius: r as f32,
                    pole: pole as f32,
                    gain: scale as f32,
                    history: [0.0; 2],
                }
            }
            6 => Kernel::Gain {
                gain: (f64::from(p[0]) * SCALE_256) as f32,
            },
            7 => {
                let g = f(f64::from(p[0] >> 1) * SCALE_127);
                Kernel::Delay {
                    feedback: g as f32,
                    // Stored as 0 - g: a zero feedback's is +0.
                    negative: (0.0 - g) as f32,
                    ring: vec![0.0; delay_length(p[1] >> 8, p[2] >> 8)],
                    cursor: 0,
                }
            }
            8 => Kernel::Sum,
            9 => Kernel::Split {
                reset: false,
                fresh: true,
            },
            _ => return None,
        })
    }

    /// One block of `input` into `out` (the sample kernels behind
    /// `0x72AA55`, `0x72A8C5`, `0x72A7A1`, `0x72A672`, `0x72A541`).
    fn process(&mut self, input: &[f32], out: &mut [f32]) {
        match self {
            Kernel::OnePole { a, b, history } => {
                let (a, b) = (f64::from(*a), f64::from(*b));
                let mut h = f64::from(*history);
                for (x, y) in input.iter().zip(out.iter_mut()) {
                    h = h * a + b * f64::from(*x);
                    *y = h as f32;
                }
                *history = h as f32;
            }
            Kernel::Fir {
                coefficients,
                history,
                ..
            } => {
                let c = coefficients.map(f64::from);
                for (x, y) in input.iter().zip(out.iter_mut()) {
                    let v = f64::from(*x);
                    let h = history.map(f64::from);
                    let mut z = (h[7] + v) * c[0];
                    z += (h[2] + h[4]) * c[3];
                    z += (h[5] + h[1]) * c[2];
                    z += (h[0] + h[6]) * c[1];
                    z += h[3] * c[4];
                    *y = z as f32;
                    history.copy_within(0..7, 1);
                    history[0] = *x;
                }
            }
            Kernel::Resonant {
                rate,
                centre,
                width,
                radius,
                pole,
                gain,
                history,
            } => {
                let open = f64::from(*rate) * WIDTH_GATE > f64::from(*width)
                    && *centre > 0.0
                    && f64::from(*rate >> 1) > f64::from(*centre);
                if !open {
                    out.copy_from_slice(input);
                    return;
                }
                let (r, b, g) = (f64::from(*radius), f64::from(*pole), f64::from(*gain));
                let (mut h1, mut h2) = (f64::from(history[0]), f64::from(history[1]));
                for (x, y) in input.iter().zip(out.iter_mut()) {
                    let mut z = (f64::from(*x) + TINY) * g;
                    let q = r * b;
                    z += (q + q) * h1;
                    let z = f(z - (r * r) * h2);
                    *y = z as f32;
                    h2 = h1;
                    h1 = z;
                }
                *history = [h1 as f32, h2 as f32];
            }
            Kernel::Gain { gain } => {
                let g = f64::from(*gain);
                for (x, y) in input.iter().zip(out.iter_mut()) {
                    *y = (f64::from(*x) * g) as f32;
                }
            }
            Kernel::Delay {
                feedback,
                negative,
                ring,
                cursor,
            } => {
                let (g, ng) = (f64::from(*feedback), f64::from(*negative));
                let n = ring.len();
                if *cursor >= n {
                    *cursor = 0;
                }
                for (i, (x, y)) in input.iter().zip(out.iter_mut()).enumerate() {
                    if *cursor >= n {
                        *cursor = 0;
                    }
                    let d = f64::from(ring[*cursor]);
                    let s = g * d + f64::from(*x);
                    let stored = store_plus_tiny(s);
                    // Lanes 2 and 3 store it before it is used.
                    let z = if i % 4 >= 2 {
                        f64::from(stored)
                    } else {
                        s + TINY
                    };
                    *y = (z * ng + d) as f32;
                    ring[*cursor] = stored;
                    *cursor += 1;
                }
            }
            Kernel::Input | Kernel::Sum | Kernel::Split { .. } => {}
        }
    }
}

/// `0x72A981` into `0x72D697`'s mode 3: the nine-tap high-pass's five
/// coefficients and its stored cutoff.
fn fir(p0: i32, p1: i32) -> ([f32; 5], f32) {
    let cut = f(f64::from(p0 >> 7) / f64::from(p1 >> 8)).min(CUT_LIMIT);
    let mut a = [0.0f64; 5];
    a[4] = cut;
    for k in 1..=4 {
        // `0x72D75F`: k pi stored for the divisor, wide for the argument.
        let z = f64::from(k) * PI;
        a[4 - k as usize] = f(sine(f(z * cut)) / f(z));
    }
    let mut total = 0.0f64;
    for (k, value) in a.iter_mut().enumerate() {
        let window = WINDOW_A - cosine(f(k as f64 * QUARTER_PI)) * WINDOW_B;
        // Negated as 0 - x: a zero coefficient stays +0.
        *value = f(0.0 - window * *value);
        total = f(if k % 2 == 0 {
            total + *value
        } else {
            total - *value
        });
    }
    a[4] = f(a[4] + 1.0);
    total = f(total + 1.0);
    let inverse = 1.0 / ((total + total) - a[4]).abs();
    (a.map(|x| (inverse * x) as f32), cut as f32)
}

// ---------------------------------------------------------------- the graph

/// One node of an installed program.
#[derive(Clone, Debug)]
pub struct Node {
    pub opcode: u8,
    pub kernel: Kernel,
    /// Input ports 1 and 2 (`+0x8`, `+0xC`): the upstream node.
    pub inputs: [Option<usize>; 2],
    /// Its block's output (a split's is its cache).
    out: Vec<f32>,
}

/// A program installed on the bus (`0x7268BF`): its nodes, outputs and
/// levels.
#[derive(Clone, Debug)]
pub struct Graph {
    /// The program's number, 1 to 6.
    pub program: usize,
    pub channels: usize,
    pub rate: i32,
    pub nodes: Vec<Node>,
    /// Output slots 0 to 6 (`+0x40`); 1 to 6 are read.
    pub outputs: [Option<usize>; 7],
    /// The input node the bus rebinds (`+0x4C`).
    pub source: Option<usize>,
    /// The six levels before (`+0x50`) and now (`+0x68`), and whether they
    /// changed (`+0x80`).
    pub previous: [f32; 6],
    pub current: [f32; 6],
    pub change: bool,
    /// Where the input node reads on from in this block.
    cursor: usize,
}

impl Graph {
    /// `0x726DB3` and `0x7268BF`: `file`'s program for `channels` outputs
    /// built at `rate`, or `None` when it has none, a node is not one of
    /// the original's or the links loop.
    pub fn new(file: &FxFile, rate: i32, channels: usize) -> Option<Graph> {
        let program = file.select(channels)?;
        output_slot(program, channels, 1)?;
        let records = &file.programs[program - 1].records;
        let mut nodes = Vec::with_capacity(records.len());
        for record in records {
            nodes.push(Node {
                opcode: record.opcode,
                kernel: Kernel::new(record, rate)?,
                inputs: [None; 2],
                out: Vec::new(),
            });
        }
        for link in &file.programs[program - 1].connections {
            let (Ok(source), Ok(destination)) = (
                usize::try_from(link.source),
                usize::try_from(link.destination),
            ) else {
                continue;
            };
            if source >= nodes.len() || destination >= nodes.len() {
                continue;
            }
            // `0x72A26D`: ports 1 and 2 only, and an occupied input refused.
            let port = match link.destination_port {
                1 => 0,
                2 => 1,
                _ => continue,
            };
            if !matches!(link.source_port, 1 | 2) {
                continue;
            }
            if nodes[destination].inputs[port].is_none() {
                nodes[destination].inputs[port] = Some(source);
            }
        }
        let mut outputs = [None; 7];
        for (index, record) in records.iter().enumerate() {
            if record.tag == 0 {
                continue;
            }
            let split = [record.tag & 15, record.tag >> 4];
            let tags: &[u8] = if record.opcode == 9 {
                &split
            } else {
                std::slice::from_ref(&record.tag)
            };
            for &tag in tags {
                // A split's nibble of 0 lands in slot 0, which is never read.
                if let Some(slot @ 0..=6) = output_slot(program, channels, tag) {
                    outputs[slot] = Some(index);
                }
            }
        }
        let graph = Graph {
            program,
            channels,
            rate,
            source: nodes.iter().position(|node| node.opcode == 0),
            nodes,
            outputs,
            previous: [1.0; 6],
            current: [1.0; 6],
            change: false,
            cursor: 0,
        };
        (!graph.cycles()).then_some(graph)
    }

    /// Whether a node reaches itself through its inputs (the original's
    /// files never do; a pull would not end).
    fn cycles(&self) -> bool {
        fn visit(graph: &Graph, node: usize, mark: &mut [u8]) -> bool {
            match mark[node] {
                1 => return true,
                2 => return false,
                _ => {}
            }
            mark[node] = 1;
            for input in graph.nodes[node].inputs.into_iter().flatten() {
                if visit(graph, input, mark) {
                    return true;
                }
            }
            mark[node] = 2;
            false
        }
        let mut mark = vec![0u8; self.nodes.len()];
        (0..self.nodes.len()).any(|node| visit(self, node, &mut mark))
    }

    /// Every node's block buffer sized for `frames`, on the game's thread as
    /// the original builds a program from its arena there (`0x727133` to
    /// `0x726DB3`), so the bus's first block grows nothing on the engine's
    /// (the push's group 34).
    pub fn prepare(&mut self, frames: usize) {
        for node in &mut self.nodes {
            if node.out.len() < frames {
                node.out.resize(frames, 0.0);
            }
        }
    }

    /// Bytes its rings and buffers hold.
    pub fn bytes(&self) -> usize {
        self.nodes
            .iter()
            .map(|node| {
                4 * node.out.capacity()
                    + match &node.kernel {
                        Kernel::Delay { ring, .. } => 4 * ring.len(),
                        _ => 0,
                    }
            })
            .sum()
    }

    /// Node `index`'s block of `n` into its own buffer, its inputs first:
    /// the recursive callbacks.
    fn pull(&mut self, index: usize, n: usize, input: &[f32]) {
        // A guard: a prepared graph ([`Self::prepare`]) never grows here.
        if self.nodes[index].out.len() < n {
            self.nodes[index].out.resize(n, 0.0);
        }
        match self.nodes[index].opcode {
            0 => {
                // `0x72A138`: from where the last read stopped, on by n.
                let start = self.cursor;
                let out = &mut self.nodes[index].out[..n];
                for (i, y) in out.iter_mut().enumerate() {
                    *y = input.get(start + i).copied().unwrap_or(0.0);
                }
                self.cursor += n;
            }
            8 => {
                // `0x72A3D9`: the first input into the result, the second
                // into a temporary, then each pair summed and stored.
                let [first, second] = self.nodes[index].inputs;
                let mut out = std::mem::take(&mut self.nodes[index].out);
                match first {
                    Some(up) => {
                        self.pull(up, n, input);
                        out[..n].copy_from_slice(&self.nodes[up].out[..n]);
                    }
                    None => out[..n].fill(0.0),
                }
                if let Some(up) = second {
                    self.pull(up, n, input);
                    for (y, x) in out[..n].iter_mut().zip(&self.nodes[up].out[..n]) {
                        *y = (f64::from(*y) + f64::from(*x)) as f32;
                    }
                }
                self.nodes[index].out = out;
            }
            9 => {
                // `0x72A2F3`: the first of a pair runs the input and caches
                // it; the second hands the cache back.
                let Kernel::Split { reset, fresh } = &mut self.nodes[index].kernel else {
                    return;
                };
                if *reset {
                    *reset = false;
                    *fresh = true;
                }
                if !*fresh {
                    *reset = true;
                    return;
                }
                *fresh = false;
                let up = self.nodes[index].inputs[0];
                let mut out = std::mem::take(&mut self.nodes[index].out);
                match up {
                    Some(up) => {
                        self.pull(up, n, input);
                        out[..n].copy_from_slice(&self.nodes[up].out[..n]);
                    }
                    None => out[..n].fill(0.0),
                }
                self.nodes[index].out = out;
            }
            _ => {
                let mut out = std::mem::take(&mut self.nodes[index].out);
                match self.nodes[index].inputs[0] {
                    Some(up) => {
                        self.pull(up, n, input);
                        let upstream = std::mem::take(&mut self.nodes[up].out);
                        self.nodes[index]
                            .kernel
                            .process(&upstream[..n], &mut out[..n]);
                        self.nodes[up].out = upstream;
                    }
                    None => out[..n].fill(0.0),
                }
                self.nodes[index].out = out;
            }
        }
    }

    /// One block on the bus (`0x72655A`'s walk of an instance): the input
    /// rebound once, each output run once and mixed into `outputs`, with
    /// its copies. Each dispatch as (output, node, its copies).
    pub fn run(
        &mut self,
        input: &[f32],
        n: usize,
        outputs: &mut [&mut [f32]],
        sse: bool,
    ) -> Vec<(usize, usize, [i8; 6])> {
        let mut dispatch = Vec::new();
        self.run_into(input, n, outputs, sse, Some(&mut dispatch));
        dispatch
    }

    /// [`Self::run`] without the record (the audio thread's).
    pub fn run_into(
        &mut self,
        input: &[f32],
        n: usize,
        outputs: &mut [&mut [f32]],
        sse: bool,
        mut dispatch: Option<&mut Vec<(usize, usize, [i8; 6])>>,
    ) {
        // `0x72A164`: once a block, before every output.
        self.cursor = 0;
        let channels = self.channels.min(outputs.len());
        let mut visited = [false; 6];
        for source in 0..channels {
            if visited[source] {
                continue;
            }
            let Some(node) = self.outputs[source + 1] else {
                continue;
            };
            self.pull(node, n, input);
            let signal = std::mem::take(&mut self.nodes[node].out);
            let copies = duplicates(self.program, self.channels, source);
            mix(
                &mut outputs[source][..n],
                &signal[..n],
                self.current[source],
                self.previous[source],
                self.change,
                sse,
            );
            visited[source] = true;
            for (j, destination) in copies.iter().take(self.channels).enumerate() {
                let Ok(destination) = usize::try_from(*destination) else {
                    continue;
                };
                if destination >= channels {
                    continue;
                }
                let gain = if self.change {
                    self.current[source]
                } else {
                    self.current[j]
                };
                mix(
                    &mut outputs[destination][..n],
                    &signal[..n],
                    gain,
                    self.previous[source],
                    self.change,
                    sse,
                );
                visited[destination] = true;
            }
            if self.change {
                self.previous[source] = self.current[source];
            }
            self.nodes[node].out = signal;
            if let Some(dispatch) = dispatch.as_deref_mut() {
                dispatch.push((source, node, copies));
            }
        }
        self.change = false;
    }
}

/// One output's waveform into a channel at `gain` (`0x728957`'s ramp over
/// the first 16 samples from `prior` when the levels changed, then
/// `0x72C3E0` or `0x72C360`).
pub fn mix(destination: &mut [f32], signal: &[f32], gain: f32, prior: f32, ramp: bool, sse: bool) {
    let (gain, prior) = (f64::from(gain), f64::from(prior));
    let delta = (gain - prior) * RAMP_STEP;
    for (i, (y, v)) in destination.iter_mut().zip(signal).enumerate() {
        let v = f64::from(*v);
        let product = if ramp && i < 16 {
            ((i + 1) as f64 * delta + prior) * v
        } else if sse {
            f(gain * v)
        } else {
            gain * v
        };
        *y = (product + f64::from(*y)) as f32;
    }
}

/// `0x72C3E0` (SSE, the product stored) or `0x72C360` (x87): `source` at
/// `gain` added into `destination`.
pub fn accumulate(destination: &mut [f32], source: &[f32], gain: f32, sse: bool) {
    let g = f64::from(gain);
    for (y, x) in destination.iter_mut().zip(source) {
        let product = f64::from(*x) * g;
        let product = if sse { f(product) } else { product };
        *y = (product + f64::from(*y)) as f32;
    }
}

// ---------------------------------------------------------------- the bus

/// FX bus 0: its input, its activity count and the program on it.
#[derive(Debug)]
pub struct Bus {
    pub input: Vec<f32>,
    /// `0x8B47C8`.
    pub counter: i32,
    /// Boxed, so a program changes hands whole and is freed where it was
    /// made, the game's thread (the push's group 34).
    pub graph: Option<Box<Graph>>,
    /// `0x8B460F` bit 2: the SSE sums (every machine the port stands for).
    pub sse: bool,
}

impl Bus {
    /// A bus for blocks of `frames`, resting, no program.
    pub fn new(frames: usize) -> Bus {
        Bus {
            input: vec![0.0; frames],
            counter: RESTING,
            graph: None,
            sse: true,
        }
    }

    /// `0x721A3C`: the old program removed and `graph` installed; the bus
    /// rests until a send (`0x726C6E`). The old program comes back, to be
    /// freed on the game's thread.
    pub fn install(&mut self, graph: Box<Graph>) -> Option<Box<Graph>> {
        self.counter = RESTING;
        self.graph.replace(graph)
    }

    /// `0x7219EC`: the program removed, and handed back.
    pub fn remove(&mut self) -> Option<Box<Graph>> {
        self.graph.take()
    }

    /// A voice's block at its wet `gain` onto the input (`0x729449`..
    /// `0x7294A8`): only to a bus with a program, and a nonzero gain wakes
    /// it.
    pub fn send(&mut self, samples: &[f32], gain: f32) {
        if self.graph.is_none() || gain == 0.0 {
            return;
        }
        let n = samples.len().min(self.input.len());
        accumulate(&mut self.input[..n], &samples[..n], gain, self.sse);
        self.counter = 0;
    }

    /// One sample of a voice's send (the port's voices are summed a sample
    /// at a time): [`Self::send`] for one.
    #[inline]
    pub fn send_sample(&mut self, index: usize, sample: f32, gain: f32) {
        if gain == 0.0 || self.graph.is_none() {
            return;
        }
        if let Some(y) = self.input.get_mut(index) {
            let product = f64::from(sample) * f64::from(gain);
            let product = if self.sse { f(product) } else { product };
            *y = (product + f64::from(*y)) as f32;
            self.counter = 0;
        }
    }

    /// `0x72655A`: one block of `n` into the channels; false while the bus
    /// rests (its input then kept).
    pub fn process(&mut self, n: usize, outputs: &mut [&mut [f32]]) -> bool {
        self.counter = self.counter.wrapping_add(1);
        if self.counter >= RESTING {
            return false;
        }
        let n = n.min(self.input.len());
        let Some(graph) = self.graph.as_mut() else {
            return false;
        };
        graph.run_into(&self.input[..n], n, outputs, self.sse, None);
        self.input[..n].fill(0.0);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An original file named as the research names it (`nfsu2/...`).
    pub(crate) fn original(path: &str) -> Option<Vec<u8>> {
        [".."]
            .iter()
            .find_map(|root| std::fs::read(format!("{root}/{path}")).ok())
    }

    fn samples(case: usize, n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| match case {
                0 => {
                    if i == 0 {
                        1.0
                    } else {
                        0.0
                    }
                }
                1 => ((i % 9) as f32 - 4.0) / 8.0,
                _ => {
                    if i % 2 == 1 {
                        -0.375
                    } else {
                        0.375
                    }
                }
            })
            .collect()
    }

    /// A fresh bus rests until a nonzero send, runs while sent to, and
    /// rests again 3,000 blocks after the last.
    #[test]
    fn the_bus_wakes_on_a_send_and_rests_after() {
        let Some(bytes) = original("nfsu2/SOUND/FXEDIT/City_Open.fx") else {
            return;
        };
        let file = FxFile::parse(&bytes).unwrap();
        let mut bus = Bus::new(64);
        bus.install(Box::new(Graph::new(&file, 48_000, 2).unwrap()));
        let (mut l, mut r) = (vec![0.0f32; 64], vec![0.0f32; 64]);
        assert!(!bus.process(64, &mut [&mut l, &mut r]));
        bus.send(&[0.0; 64], 0.0);
        assert!(!bus.process(64, &mut [&mut l, &mut r]));
        bus.send(&samples(0, 64), 0.5);
        assert!(bus.process(64, &mut [&mut l, &mut r]));
        assert!(bus.input.iter().all(|&v| v == 0.0));
        for _ in 0..RESTING - 2 {
            assert!(bus.process(64, &mut [&mut l, &mut r]));
        }
        assert!(!bus.process(64, &mut [&mut l, &mut r]));
    }

    /// The push's group 34: a graph prepared on the game's thread grows no
    /// node in its first block (every node's buffer the same and as long),
    /// and the bus hands the program it replaces, or removes, back whole.
    #[test]
    fn a_prepared_graph_grows_nothing_and_comes_back() {
        let (Some(tunnel), Some(open)) = (
            original("nfsu2/SOUND/FXEDIT/Simple_Tunnel.fx"),
            original("nfsu2/SOUND/FXEDIT/City_Open.fx"),
        ) else {
            return;
        };
        let (tunnel, open) = (
            FxFile::parse(&tunnel).unwrap(),
            FxFile::parse(&open).unwrap(),
        );
        let mut graph = Graph::new(&tunnel, 48_000, 2).unwrap();
        graph.prepare(1_024);
        let before: Vec<(*const f32, usize, usize)> = graph
            .nodes
            .iter()
            .map(|node| (node.out.as_ptr(), node.out.len(), node.out.capacity()))
            .collect();
        assert!(before.iter().all(|&(_, len, _)| len == 1_024));
        let program = graph.program;
        let mut bus = Bus::new(1_024);
        assert!(bus.install(Box::new(graph)).is_none());
        let (mut l, mut r) = (vec![0.0f32; 1_024], vec![0.0f32; 1_024]);
        bus.send(&samples(0, 1_024), 0.5);
        assert!(bus.process(1_024, &mut [&mut l, &mut r]));
        assert!(l.iter().any(|&v| v != 0.0), "the program runs");
        let after: Vec<(*const f32, usize, usize)> = bus
            .graph
            .as_ref()
            .unwrap()
            .nodes
            .iter()
            .map(|node| (node.out.as_ptr(), node.out.len(), node.out.capacity()))
            .collect();
        assert_eq!(after, before, "no node grew");
        let next = Graph::new(&open, 48_000, 2).unwrap();
        let next_program = next.program;
        let old = bus.install(Box::new(next)).expect("the old program back");
        assert_eq!(old.program, program);
        assert_eq!(old.nodes[0].out.as_ptr(), before[0].0, "the same program");
        let removed = bus.remove().expect("the removed program back");
        assert_eq!(removed.program, next_program);
        assert!(bus.graph.is_none() && bus.remove().is_none());
    }
}
