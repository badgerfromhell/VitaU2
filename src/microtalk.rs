//! EA's MicroTalk, the speech set's codec (group 41 A,
//! `tools/research-push/plan/group-41-tutorial-speech.md`): every stream of
//! `speech/UG2_Speech` (857 of 857) carries the `SCHl` tags version 2
//! (`0x80`), codec `0xA0 = 0x16`, mono, 22,050 Hz. The original decodes it
//! in `.text` at `0x733A33..0x734798`, registered in the sound library's
//! codec slots by `0x72CB4B`; the streamed path is `0x732B10` through
//! `0x732980`.
//!
//! - **A block** (`0x723699`, `0x7346DB`): its data's first byte is never
//!   read; with the `0xEE` variant (version 2 and up, `0x732A0C`) the next
//!   byte equal to `0xEE` means raw PCM follows the first frame. The bit
//!   reader starts on the byte after it. Only a stream's first block reads
//!   the header (`0x73476D`, the submit's top bit, `0x722980..0x7229A0`);
//!   the state carries across blocks.
//! - **The header** (`0x73432C`): reduced bandwidth (1 bit), the multipulse
//!   threshold `32 - n` (4), the base gain `8 (n + 1)` (4, `0x7881F4`) and
//!   the ratio `1.04 + 0.001 n` (6, `0x7D1F0C`, `0x78435C`) between the 64
//!   fixed gains.
//! - **A frame** (`0x7343F3`) of 432 samples: 12 reflection indices (four of
//!   6 bits into [`RC`], eight of 5 bits into its upper half), each delta
//!   taken a quarter at a time (`0x784D28`); multipulse when the first is
//!   under the threshold; four subframes of 108, each a lag (8 bits), a
//!   pitch gain (4 bits, `/15`, `0x7844EC`) and a fixed gain (6 bits), with
//!   reduced bandwidth an align and a zero bit and the excitation at stride
//!   2, its other half zero or the 6-tap interpolation (`0x7D1F00..08`) at
//!   half the gain (`0x784260`). The excitation frame goes into the adaptive
//!   codebook before the synthesis, then four rounds of the reflection
//!   deltas, the LPC (`0x733BC8`) and the 12-tap synthesis (`0x733C54`) over
//!   1, 1, 1 and 33 blocks of 12.
//! - **The excitation** (`0x733A9E`): not multipulse, 0 (1 bit), -2 or +2 (2
//!   bits); multipulse, [`CODEBOOK`] and [`COMMANDS`]: a value, a pulse of 7
//!   or more, or a run of 7 + 6 bits of zeros.
//! - **After a frame** (`0x734798`): the last loaded byte is the next field;
//!   a pending patch is a big-endian offset and count and that many
//!   big-endian `i16` over the frame; a following `0xEE` marks the next
//!   frame's patch, and the bit reader restarts after it.
//!
//! Ours: the original mixes the floats; this rounds and clamps them to
//! `i16`. It refuses a patch past its frame and a lag that would read before
//! the codebook (the original reads the bytes before it; the set never
//! does), where the original checks neither.

/// The samples a frame makes.
pub const FRAME: usize = 432;
/// A subframe's.
const SUBFRAME: usize = 108;
/// The adaptive codebook's floats before the frame being built (`+0x174`).
const HISTORY: usize = 324;

/// The bit reader (`0x733A33`): LSB first, a byte refilled whenever fewer
/// than 8 bits are left; past the slice's end it reads 0, as the original
/// reads on into its buffer.
struct Bits<'a> {
    bytes: &'a [u8],
    at: usize,
    buffer: u32,
    count: u32,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a [u8], at: usize) -> Bits<'a> {
        Bits {
            bytes,
            at: at + 1,
            buffer: u32::from(bytes.get(at).copied().unwrap_or(0)),
            count: 8,
        }
    }

    fn peek(&self) -> u32 {
        self.buffer
    }

    fn consume(&mut self, n: u32) {
        self.buffer >>= n;
        self.count -= n;
        if self.count < 8 {
            let byte = u32::from(self.bytes.get(self.at).copied().unwrap_or(0));
            self.buffer |= byte << self.count;
            self.at += 1;
            self.count += 8;
        }
    }

    fn read(&mut self, n: u32) -> u32 {
        let value = self.buffer & ((1 << n) - 1);
        self.consume(n);
        value
    }
}

/// The state the original keeps across a stream's blocks.
struct Decoder {
    reduced: bool,
    threshold: u32,
    gains: [f32; 64],
    rc: [f32; 12],
    history: [f32; 12],
    /// The adaptive codebook, then the frame being built.
    line: [f32; HISTORY + FRAME],
}

impl Decoder {
    fn new() -> Decoder {
        Decoder {
            reduced: false,
            threshold: 0,
            gains: [0.0; 64],
            rc: [0.0; 12],
            history: [0.0; 12],
            line: [0.0; HISTORY + FRAME],
        }
    }

    /// `0x73432C` with its header flag set.
    fn header(&mut self, bits: &mut Bits) {
        self.reduced = bits.read(1) == 1;
        self.threshold = 32 - bits.read(4);
        self.gains[0] = 8.0 * (bits.read(4) + 1) as f32;
        let ratio = bits.read(6) as f32 * 0.001 + 1.04;
        for i in 1..64 {
            self.gains[i] = ratio * self.gains[i - 1];
        }
        self.rc = [0.0; 12];
        self.history = [0.0; 12];
        self.line = [0.0; HISTORY + FRAME];
    }

    /// `0x733A9E`: 108 samples' excitation at `stride` from `at`.
    fn excitation(
        bits: &mut Bits,
        multipulse: bool,
        out: &mut [f32; 118],
        at: usize,
        stride: usize,
    ) {
        let mut i = 0;
        if !multipulse {
            while i < SUBFRAME {
                match bits.peek() & 3 {
                    1 => {
                        out[at + i] = -2.0;
                        bits.consume(2);
                    }
                    3 => {
                        out[at + i] = 2.0;
                        bits.consume(2);
                    }
                    _ => {
                        out[at + i] = 0.0;
                        bits.consume(1);
                    }
                }
                i += stride;
            }
            return;
        }
        let mut model = 0usize;
        while i < SUBFRAME {
            let command = usize::from(CODEBOOK[model][(bits.peek() & 0xFF) as usize]);
            let (next, size, value) = COMMANDS[command];
            model = usize::from(next);
            bits.consume(u32::from(size));
            if command >= 4 {
                out[at + i] = value;
                i += stride;
            } else if command < 2 {
                let mut pulse = 7.0;
                while bits.read(1) == 1 {
                    pulse += 1.0;
                }
                out[at + i] = if bits.read(1) == 1 { pulse } else { -pulse };
                i += stride;
            } else {
                let mut run = bits.read(6) as usize + 7;
                if run * stride + i > SUBFRAME {
                    run = (SUBFRAME - i) / stride;
                }
                for _ in 0..run {
                    out[at + i] = 0.0;
                    i += stride;
                }
            }
        }
    }

    /// `0x733BC8`: the reflection coefficients as 12 LPC coefficients.
    fn lpc(&self) -> [f32; 12] {
        let rc = &self.rc;
        let mut t2 = [0.0f32; 12];
        let mut t1 = [0.0f32; 12];
        let mut lpc = [0.0f32; 12];
        t2[1..12].copy_from_slice(&rc[..11]);
        t2[0] = 1.0;
        for i in 0..12 {
            let mut x = -t2[11] * rc[11];
            for j in (0..11).rev() {
                x -= t2[j] * rc[j];
                t2[j + 1] = x * rc[j] + t2[j];
            }
            t2[0] = x;
            t1[i] = x;
            for j in 0..i {
                x -= t1[i - 1 - j] * lpc[j];
            }
            lpc[i] = x;
        }
        lpc
    }

    /// `0x7343F3`: one frame, `None` for a lag before the codebook.
    fn frame(&mut self, bits: &mut Bits) -> Option<[f32; FRAME]> {
        let mut delta = [0.0f32; 12];
        let first = bits.read(6) as usize;
        let multipulse = (first as u32) < self.threshold;
        delta[0] = (RC[first] - self.rc[0]) * 0.25;
        for k in 1..4 {
            delta[k] = (RC[bits.read(6) as usize] - self.rc[k]) * 0.25;
        }
        for k in 4..12 {
            delta[k] = (RC[16 + bits.read(5) as usize] - self.rc[k]) * 0.25;
        }
        for s in 0..4 {
            let lag = (216 + SUBFRAME * s).checked_sub(bits.read(8) as usize)?;
            let pitch = bits.read(4) as f32 * (1.0 / 15.0);
            let mut fixed = self.gains[bits.read(6) as usize];
            let mut excitation = [0.0f32; 118];
            if !self.reduced {
                Self::excitation(bits, multipulse, &mut excitation, 5, 1);
            } else {
                let align = bits.read(1) as usize;
                let zero = bits.read(1) == 1;
                Self::excitation(bits, multipulse, &mut excitation, 5 + align, 2);
                let p = 5 + (1 - align);
                if zero {
                    for j in 0..54 {
                        excitation[p + 2 * j] = 0.0;
                    }
                } else {
                    for j in (0..SUBFRAME).step_by(2) {
                        let q = p + j;
                        excitation[q] = (excitation[q - 1] + excitation[q + 1]) * 0.597_385_94
                            + ((excitation[q - 5] + excitation[q + 5]) * 0.018_032_68
                                - (excitation[q - 3] + excitation[q + 3]) * 0.114_591_56);
                    }
                    fixed *= 0.5;
                }
            }
            for j in 0..SUBFRAME {
                self.line[HISTORY + SUBFRAME * s + j] =
                    pitch * self.line[lag + j] + fixed * excitation[5 + j];
            }
        }
        let mut out = [0.0f32; FRAME];
        out.copy_from_slice(&self.line[HISTORY..]);
        self.line
            .copy_within(HISTORY + SUBFRAME..HISTORY + FRAME, 0);
        let mut at = 0;
        for blocks in [1, 1, 1, 33] {
            for k in 0..12 {
                self.rc[k] += delta[k];
            }
            let lpc = self.lpc();
            for _ in 0..blocks {
                for j in 0..12 {
                    let mut x = out[at];
                    for (k, coefficient) in lpc.iter().enumerate() {
                        x += coefficient * self.history[(k + 12 - j) % 12];
                    }
                    self.history[11 - j] = x;
                    out[at] = x;
                    at += 1;
                }
            }
        }
        Some(out)
    }
}

fn u32_le(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u16_be(bytes: &[u8], at: usize) -> Option<usize> {
    Some(usize::from(u16::from_be_bytes(
        bytes.get(at..at + 2)?.try_into().ok()?,
    )))
}

/// A mono stream's `SCDl` blocks from `size`, the end of its `PT` header,
/// decoded to `count` samples (the `0x85` tag; 0 takes every block's).
/// They go into `samples`, which the caller reserved, so that a heap without
/// the room is refused there.
/// `None` for an unknown block, a short block, a patch past its frame or a
/// lag before the codebook.
pub fn decode(bytes: &[u8], size: usize, count: usize, mut samples: Vec<i16>) -> Option<Vec<i16>> {
    let mut decoder = Decoder::new();
    let mut block = size;
    let mut first = true;
    loop {
        let tag = bytes.get(block..block + 4)?;
        let length = u32_le(bytes, block + 4)? as usize;
        if tag == b"SCEl" {
            break;
        }
        if length < 8 {
            return None;
        }
        if tag == b"SCDl" {
            let wanted = u32_le(bytes, block + 8)? as usize;
            let data = block + 16 + u32_le(bytes, block + 12)? as usize;
            let mut pending = *bytes.get(data + 1)? == 0xEE;
            let mut bits = Bits::new(bytes, data + 2);
            if first {
                decoder.header(&mut bits);
                first = false;
            }
            let mut done = 0;
            while done < wanted {
                let mut frame = decoder.frame(&mut bits)?;
                let mut q = bits.at - 1;
                if pending {
                    let offset = u16_be(bytes, q)?;
                    let n = u16_be(bytes, q + 2)?;
                    if offset + n > FRAME {
                        return None;
                    }
                    for i in 0..n {
                        let at = q + 4 + 2 * i;
                        let raw = i16::from_be_bytes(bytes.get(at..at + 2)?.try_into().ok()?);
                        frame[offset + i] = f32::from(raw);
                    }
                    q += 4 + 2 * n;
                }
                pending = bytes.get(q) == Some(&0xEE);
                bits = Bits::new(bytes, q + 1);
                let take = FRAME.min(wanted - done);
                samples.try_reserve(take).ok()?;
                samples.extend(
                    frame[..take]
                        .iter()
                        .map(|&x| x.round().clamp(-32_768.0, 32_767.0) as i16),
                );
                done += take;
            }
        } else if tag != b"SCCl" {
            return None;
        }
        block += length;
    }
    if count > 0 {
        samples.truncate(count);
    }
    Some(samples)
}

/// The reflection coefficients' table (`0x819208`, 64 floats).
pub const RC: [f32; 64] = [
    0.0,
    -0.9967759847640991,
    -0.990327000617981,
    -0.983879029750824,
    -0.9774309992790222,
    -0.970982015132904,
    -0.9645339846611023,
    -0.9580850005149841,
    -0.9516370296478271,
    -0.9307540059089661,
    -0.9049599766731262,
    -0.8791670203208923,
    -0.8533729910850525,
    -0.8275790214538574,
    -0.8017860054969788,
    -0.7759919762611389,
    -0.7501980066299438,
    -0.7244049906730652,
    -0.6986110210418701,
    -0.6706349849700928,
    -0.619047999382019,
    -0.5674600005149841,
    -0.5158730149269104,
    -0.4642859995365143,
    -0.41269800066947937,
    -0.36111098527908325,
    -0.3095239996910095,
    -0.2579370141029358,
    -0.20634900033473969,
    -0.15476199984550476,
    -0.10317499935626984,
    -0.051587000489234924,
    0.0,
    0.051587000489234924,
    0.10317499935626984,
    0.15476199984550476,
    0.20634900033473969,
    0.2579370141029358,
    0.3095239996910095,
    0.36111098527908325,
    0.41269800066947937,
    0.4642859995365143,
    0.5158730149269104,
    0.5674600005149841,
    0.619047999382019,
    0.6706349849700928,
    0.6986110210418701,
    0.7244049906730652,
    0.7501980066299438,
    0.7759919762611389,
    0.8017860054969788,
    0.8275790214538574,
    0.8533729910850525,
    0.8791670203208923,
    0.9049599766731262,
    0.9307540059089661,
    0.9516370296478271,
    0.9580850005149841,
    0.9645339846611023,
    0.970982015132904,
    0.9774309992790222,
    0.983879029750824,
    0.990327000617981,
    0.9967759847640991,
];
/// The multipulse codebooks (`0x819308`): a command row by model and the next 8 bits.
pub const CODEBOOK: [[u8; 256]; 2] = [
    [
        4, 6, 5, 9, 4, 6, 5, 13, 4, 6, 5, 10, 4, 6, 5, 17, 4, 6, 5, 9, 4, 6, 5, 14, 4, 6, 5, 10, 4,
        6, 5, 21, 4, 6, 5, 9, 4, 6, 5, 13, 4, 6, 5, 10, 4, 6, 5, 18, 4, 6, 5, 9, 4, 6, 5, 14, 4, 6,
        5, 10, 4, 6, 5, 25, 4, 6, 5, 9, 4, 6, 5, 13, 4, 6, 5, 10, 4, 6, 5, 17, 4, 6, 5, 9, 4, 6, 5,
        14, 4, 6, 5, 10, 4, 6, 5, 22, 4, 6, 5, 9, 4, 6, 5, 13, 4, 6, 5, 10, 4, 6, 5, 18, 4, 6, 5,
        9, 4, 6, 5, 14, 4, 6, 5, 10, 4, 6, 5, 0, 4, 6, 5, 9, 4, 6, 5, 13, 4, 6, 5, 10, 4, 6, 5, 17,
        4, 6, 5, 9, 4, 6, 5, 14, 4, 6, 5, 10, 4, 6, 5, 21, 4, 6, 5, 9, 4, 6, 5, 13, 4, 6, 5, 10, 4,
        6, 5, 18, 4, 6, 5, 9, 4, 6, 5, 14, 4, 6, 5, 10, 4, 6, 5, 26, 4, 6, 5, 9, 4, 6, 5, 13, 4, 6,
        5, 10, 4, 6, 5, 17, 4, 6, 5, 9, 4, 6, 5, 14, 4, 6, 5, 10, 4, 6, 5, 22, 4, 6, 5, 9, 4, 6, 5,
        13, 4, 6, 5, 10, 4, 6, 5, 18, 4, 6, 5, 9, 4, 6, 5, 14, 4, 6, 5, 10, 4, 6, 5, 2,
    ],
    [
        4, 11, 7, 15, 4, 12, 8, 19, 4, 11, 7, 16, 4, 12, 8, 23, 4, 11, 7, 15, 4, 12, 8, 20, 4, 11,
        7, 16, 4, 12, 8, 27, 4, 11, 7, 15, 4, 12, 8, 19, 4, 11, 7, 16, 4, 12, 8, 24, 4, 11, 7, 15,
        4, 12, 8, 20, 4, 11, 7, 16, 4, 12, 8, 1, 4, 11, 7, 15, 4, 12, 8, 19, 4, 11, 7, 16, 4, 12,
        8, 23, 4, 11, 7, 15, 4, 12, 8, 20, 4, 11, 7, 16, 4, 12, 8, 28, 4, 11, 7, 15, 4, 12, 8, 19,
        4, 11, 7, 16, 4, 12, 8, 24, 4, 11, 7, 15, 4, 12, 8, 20, 4, 11, 7, 16, 4, 12, 8, 3, 4, 11,
        7, 15, 4, 12, 8, 19, 4, 11, 7, 16, 4, 12, 8, 23, 4, 11, 7, 15, 4, 12, 8, 20, 4, 11, 7, 16,
        4, 12, 8, 27, 4, 11, 7, 15, 4, 12, 8, 19, 4, 11, 7, 16, 4, 12, 8, 24, 4, 11, 7, 15, 4, 12,
        8, 20, 4, 11, 7, 16, 4, 12, 8, 1, 4, 11, 7, 15, 4, 12, 8, 19, 4, 11, 7, 16, 4, 12, 8, 23,
        4, 11, 7, 15, 4, 12, 8, 20, 4, 11, 7, 16, 4, 12, 8, 28, 4, 11, 7, 15, 4, 12, 8, 19, 4, 11,
        7, 16, 4, 12, 8, 24, 4, 11, 7, 15, 4, 12, 8, 20, 4, 11, 7, 16, 4, 12, 8, 3,
    ],
];
/// The commands (`0x819508`): the next model, the bits used and the value.
pub const COMMANDS: [(u8, u8, f32); 29] = [
    (1, 8, 0.0),
    (1, 7, 0.0),
    (0, 8, 0.0),
    (0, 7, 0.0),
    (0, 2, 0.0),
    (0, 2, -1.0),
    (0, 2, 1.0),
    (0, 3, -1.0),
    (0, 3, 1.0),
    (1, 4, -2.0),
    (1, 4, 2.0),
    (1, 3, -2.0),
    (1, 3, 2.0),
    (1, 5, -3.0),
    (1, 5, 3.0),
    (1, 4, -3.0),
    (1, 4, 3.0),
    (1, 6, -4.0),
    (1, 6, 4.0),
    (1, 5, -4.0),
    (1, 5, 4.0),
    (1, 7, -5.0),
    (1, 7, 5.0),
    (1, 6, -5.0),
    (1, 6, 5.0),
    (1, 8, -6.0),
    (1, 8, 6.0),
    (1, 7, -6.0),
    (1, 7, 6.0),
];
