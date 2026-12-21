//! An MPEG-1 Layer III decoder (ISO/IEC 11172-3), the software path of the
//! soundtrack (item 170, research note N63; `tools/research-perf/REPORT-music.md`
//! 3): the original's EA Layer3 granules, rewrapped by `ealayer3` into
//! standard frames, decoded here on the host for the tests and on the Vita
//! when its codec engine (`sceAudiodec`) is not used.
//!
//! The whole of the standard's decoding chain, in `f32` arithmetic as the
//! reference decoders use it: the header and side information, the
//! scalefactors, the Huffman-coded lines with a bit reservoir, the
//! requantisation, the short blocks' reordering, M/S and intensity stereo,
//! the alias reduction, the hybrid filterbank's IMDCTs (36-point and three
//! 12-point, with their windows and the overlap-add) and the polyphase
//! synthesis filterbank with the standard's window. The constant tables are
//! `mp3_tables`'. Only MPEG-1 is decoded: every soundtrack granule is
//! MPEG-1 at 32 kHz (`n63_format_spec.json`); an MPEG-2 or 2.5 header is
//! refused. The inverse transforms are the standard's direct sums, no fast
//! transform: a frame costs about 0.3 million multiplies, nothing beside
//! the mixer, and the result is exact to `f32`.

use crate::mp3_tables::{self, BigValue, BAND_LONG, BAND_SHORT, QUAD_A, QUAD_B, WINDOW};
use std::sync::OnceLock;

/// Samples a channel in one MPEG-1 frame.
pub const SAMPLES_PER_FRAME: usize = 1152;
/// Lines a granule.
const LINES: usize = 576;
/// The bit reservoir's reach: `main_data_begin` is nine bits.
const RESERVOIR: usize = 511;
/// A granule's scalefactors: 22 long bands, then 12 short bands of three
/// windows at `22 + 3 band + window`.
const SCALEFACS: usize = 22 + 36;

/// Why a frame could not be decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// No sync word, or a reserved field.
    BadHeader,
    /// Not MPEG-1 Layer III.
    Unsupported,
    /// Shorter than its header says.
    Short,
    /// `main_data_begin` reaches further back than the reservoir holds.
    Reservoir,
    /// A Huffman table that does not exist, or a region past the lines.
    BadSideInfo,
}

/// A frame's header (the standard's 2.4.1.3 and 2.4.2.3).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Header {
    /// 0 the 44,100, 1 the 48,000, 2 the 32,000 Hz rate.
    pub sample_rate_index: usize,
    pub sample_rate: u32,
    /// 0 is free format.
    pub bitrate_index: usize,
    pub bitrate_kbps: u32,
    pub padding: bool,
    /// 0 stereo, 1 joint stereo, 2 dual channel, 3 mono.
    pub channel_mode: u8,
    /// Joint stereo's: bit 1 M/S, bit 0 intensity.
    pub mode_extension: u8,
    pub channels: usize,
    /// With a CRC (the protection bit clear).
    pub crc: bool,
    /// The frame's whole length, header included; 0 in free format.
    pub frame_bytes: usize,
}

const BITRATES_KBPS: [u32; 16] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
];
const SAMPLE_RATES: [u32; 3] = [44_100, 48_000, 32_000];

/// The header at `bytes`' start, MPEG-1 Layer III only.
pub fn parse_header(bytes: &[u8]) -> Result<Header, Error> {
    let [b0, b1, b2, b3] = *bytes.get(..4).ok_or(Error::Short)? else {
        return Err(Error::Short);
    };
    if b0 != 0xFF || b1 & 0xE0 != 0xE0 {
        return Err(Error::BadHeader);
    }
    let version = (b1 >> 3) & 3;
    let layer = (b1 >> 1) & 3;
    if version != 3 || layer != 1 {
        return Err(Error::Unsupported);
    }
    let crc = b1 & 1 == 0;
    let bitrate_index = usize::from(b2 >> 4);
    let sample_rate_index = usize::from((b2 >> 2) & 3);
    if bitrate_index == 15 || sample_rate_index == 3 {
        return Err(Error::BadHeader);
    }
    let padding = (b2 >> 1) & 1 == 1;
    let channel_mode = b3 >> 6;
    let mode_extension = (b3 >> 4) & 3;
    let sample_rate = SAMPLE_RATES[sample_rate_index];
    let bitrate_kbps = BITRATES_KBPS[bitrate_index];
    let frame_bytes = if bitrate_index == 0 {
        0
    } else {
        (144 * bitrate_kbps * 1000 / sample_rate) as usize + usize::from(padding)
    };
    Ok(Header {
        sample_rate_index,
        sample_rate,
        bitrate_index,
        bitrate_kbps,
        padding,
        channel_mode,
        mode_extension,
        channels: if channel_mode == 3 { 1 } else { 2 },
        crc,
        frame_bytes,
    })
}

/// The side information's length after the header and CRC.
pub fn side_info_bytes(channels: usize) -> usize {
    if channels == 1 {
        17
    } else {
        32
    }
}

// ---------------------------------------------------------------- bits

/// A most-significant-bit-first reader.
struct Bits<'a> {
    bytes: &'a [u8],
    /// The position in bits.
    at: usize,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Bits { bytes, at: 0 }
    }

    /// `n` bits (at most 32); past the end the bits read as 0.
    fn get(&mut self, n: usize) -> u32 {
        let mut value = 0u32;
        for _ in 0..n {
            value = (value << 1) | u32::from(self.bit());
        }
        value
    }

    fn bit(&mut self) -> u8 {
        let byte = self.bytes.get(self.at >> 3).copied().unwrap_or(0);
        let bit = (byte >> (7 - (self.at & 7))) & 1;
        self.at += 1;
        bit
    }

    fn get_bool(&mut self) -> bool {
        self.bit() == 1
    }
}

// ---------------------------------------------------------------- side info

#[derive(Clone, Copy, Default)]
struct Granule {
    part2_3_length: usize,
    big_values: usize,
    global_gain: i32,
    scalefac_compress: usize,
    window_switching: bool,
    block_type: u8,
    mixed_block: bool,
    table_select: [usize; 3],
    subblock_gain: [i32; 3],
    region0_count: usize,
    region1_count: usize,
    preflag: bool,
    scalefac_scale: bool,
    count1table_select: bool,
}

#[derive(Clone, Copy, Default)]
struct SideInfo {
    main_data_begin: usize,
    scfsi: [[bool; 4]; 2],
    granules: [[Granule; 2]; 2],
}

fn parse_side_info(bytes: &[u8], channels: usize) -> Result<SideInfo, Error> {
    let mut bits = Bits::new(bytes);
    let mut info = SideInfo {
        main_data_begin: bits.get(9) as usize,
        ..Default::default()
    };
    bits.get(if channels == 1 { 5 } else { 3 });
    for channel in 0..channels {
        for band in 0..4 {
            info.scfsi[channel][band] = bits.get_bool();
        }
    }
    for granule in 0..2 {
        for channel in 0..channels {
            let g = &mut info.granules[granule][channel];
            g.part2_3_length = bits.get(12) as usize;
            g.big_values = bits.get(9) as usize;
            g.global_gain = bits.get(8) as i32;
            g.scalefac_compress = bits.get(4) as usize;
            g.window_switching = bits.get_bool();
            if g.window_switching {
                g.block_type = bits.get(2) as u8;
                g.mixed_block = bits.get_bool();
                for table in &mut g.table_select[..2] {
                    *table = bits.get(5) as usize;
                }
                for gain in &mut g.subblock_gain {
                    *gain = bits.get(3) as i32;
                }
                if g.block_type == 0 {
                    return Err(Error::BadSideInfo);
                }
                g.region0_count = if g.block_type == 2 && !g.mixed_block {
                    8
                } else {
                    7
                };
                g.region1_count = 36;
            } else {
                for table in &mut g.table_select {
                    *table = bits.get(5) as usize;
                }
                g.region0_count = bits.get(4) as usize;
                g.region1_count = bits.get(3) as usize;
                g.block_type = 0;
            }
            g.preflag = bits.get_bool();
            g.scalefac_scale = bits.get_bool();
            g.count1table_select = bits.get_bool();
            if g.big_values > 288 {
                return Err(Error::BadSideInfo);
            }
        }
    }
    Ok(info)
}

// ---------------------------------------------------------------- huffman

/// A binary tree of a table's codes: each node a pair of branches, a
/// branch either another node or a leaf holding the symbol.
#[derive(Clone, Copy)]
enum Branch {
    Node(u16),
    Leaf(u8, u8),
    None,
}

struct Tree {
    nodes: Vec<[Branch; 2]>,
}

impl Tree {
    fn build(codes: &[(u8, u32, u8, u8)]) -> Tree {
        let mut nodes = vec![[Branch::None; 2]];
        for &(len, code, x, y) in codes {
            let mut node = 0usize;
            for depth in 0..len {
                let bit = ((code >> (len - 1 - depth)) & 1) as usize;
                if depth + 1 == len {
                    nodes[node][bit] = Branch::Leaf(x, y);
                } else {
                    node = match nodes[node][bit] {
                        Branch::Node(next) => usize::from(next),
                        _ => {
                            let next = nodes.len();
                            nodes.push([Branch::None; 2]);
                            nodes[node][bit] = Branch::Node(next as u16);
                            next
                        }
                    };
                }
            }
        }
        Tree { nodes }
    }

    /// One symbol read; `None` on a code that is not in the table.
    fn decode(&self, bits: &mut Bits) -> Option<(u8, u8)> {
        let mut node = 0usize;
        loop {
            match self.nodes[node][usize::from(bits.bit())] {
                Branch::Node(next) => node = usize::from(next),
                Branch::Leaf(x, y) => return Some((x, y)),
                Branch::None => return None,
            }
        }
    }
}

struct Trees {
    /// By `table_select`; `None` for 0, 4 and 14.
    big: Vec<Option<(Tree, u8)>>,
    quad: [Tree; 2],
}

fn trees() -> &'static Trees {
    static TREES: OnceLock<Trees> = OnceLock::new();
    TREES.get_or_init(|| {
        let big = (0..32)
            .map(|index| {
                mp3_tables::big_value_table(index).map(|(table, linbits)| {
                    let codes: Vec<(u8, u32, u8, u8)> = table
                        .iter()
                        .map(|&(x, y, len, code): &BigValue| (len, code, x, y))
                        .collect();
                    (Tree::build(&codes), linbits)
                })
            })
            .collect();
        let quad = [&QUAD_A, &QUAD_B].map(|table| {
            let codes: Vec<(u8, u32, u8, u8)> = table
                .iter()
                .enumerate()
                .map(|(value, &(len, code))| (len, u32::from(code), value as u8, 0))
                .collect();
            Tree::build(&codes)
        });
        Trees { big, quad }
    })
}

// ---------------------------------------------------------------- the decoder

/// What one channel keeps between frames: the IMDCT's overlap and the
/// synthesis filterbank's vector.
#[derive(Clone)]
struct ChannelState {
    overlap: [[f32; 18]; 32],
    /// The standard's V, 1,024 values, as a ring written 64 at a time.
    v: Vec<f32>,
    v_at: usize,
}

impl Default for ChannelState {
    fn default() -> Self {
        ChannelState {
            overlap: [[0.0; 18]; 32],
            v: vec![0.0; 1024],
            v_at: 0,
        }
    }
}

/// The decoder: one stream's state across its frames.
pub struct Decoder {
    channels: [ChannelState; 2],
    /// The last frames' main data for the bit reservoir.
    reservoir: Vec<u8>,
    /// The scalefactors of granule 0, kept for `scfsi`.
    scalefac: [[i32; SCALEFACS]; 2],
    /// The lines of one frame, by channel and granule.
    xr: [[[f32; LINES]; 2]; 2],
    /// Frames decoded.
    pub frames: u64,
}

impl Default for Decoder {
    fn default() -> Self {
        Decoder {
            channels: [ChannelState::default(), ChannelState::default()],
            reservoir: Vec::with_capacity(RESERVOIR + 2048),
            scalefac: [[0; SCALEFACS]; 2],
            xr: [[[0.0; LINES]; 2]; 2],
            frames: 0,
        }
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self::default()
    }

    /// Everything forgotten, for a new stream.
    pub fn reset(&mut self) {
        *self = Decoder::default();
    }

    /// One whole frame decoded into `out`, interleaved by channel: the
    /// header's channel count times [`SAMPLES_PER_FRAME`] samples. The
    /// frame's header is returned.
    pub fn decode(&mut self, frame: &[u8], out: &mut [i16]) -> Result<Header, Error> {
        let header = parse_header(frame)?;
        let channels = header.channels;
        let mut at = 4 + usize::from(header.crc) * 2;
        let side_bytes = side_info_bytes(channels);
        let side = frame.get(at..at + side_bytes).ok_or(Error::Short)?;
        let info = parse_side_info(side, channels)?;
        at += side_bytes;
        let main_data = if header.frame_bytes > 0 {
            frame.get(at..header.frame_bytes).ok_or(Error::Short)?
        } else {
            &frame[at..]
        };
        // The reservoir: the main data begins `main_data_begin` bytes
        // before this frame's.
        let mut reservoir = std::mem::take(&mut self.reservoir);
        if info.main_data_begin > reservoir.len() {
            reservoir.extend_from_slice(main_data);
            self.reservoir = trimmed(reservoir);
            return Err(Error::Reservoir);
        }
        let start = reservoir.len() - info.main_data_begin;
        reservoir.extend_from_slice(main_data);
        let mut bits = Bits::new(&reservoir[start..]);
        let xr = &mut self.xr;
        let mut result = Ok(());
        // Each granule's scalefactors by channel; granule 0's are kept for
        // `scfsi`, the right channel's are the intensity positions.
        let mut scalefacs = [[[0i32; SCALEFACS]; 2]; 2];
        for granule in 0..2 {
            for channel in 0..channels {
                let g = &info.granules[granule][channel];
                let part2_start = bits.at;
                let mut scalefac = [0i32; SCALEFACS];
                read_scalefactors(
                    &mut bits,
                    g,
                    granule,
                    &info.scfsi[channel],
                    &self.scalefac[channel],
                    &mut scalefac,
                );
                if granule == 0 {
                    self.scalefac[channel] = scalefac;
                }
                scalefacs[granule][channel] = scalefac;
                let mut is = [0i32; LINES];
                let end = part2_start + g.part2_3_length;
                if huffman_decode(&mut bits, g, header.sample_rate_index, end, &mut is).is_err() {
                    result = Err(Error::BadSideInfo);
                }
                bits.at = end;
                requantise(
                    g,
                    header.sample_rate_index,
                    &scalefac,
                    &is,
                    &mut xr[channel][granule],
                );
            }
            if channels == 2 && header.channel_mode == 1 {
                let [left, right] = &mut *xr;
                stereo(
                    header,
                    &info.granules[granule][1],
                    &scalefacs[granule][1],
                    &mut left[granule],
                    &mut right[granule],
                );
            }
        }
        drop(bits);
        self.reservoir = trimmed(reservoir);
        for granule in 0..2 {
            for channel in 0..channels {
                let g = &info.granules[granule][channel];
                let lines = &mut xr[channel][granule];
                antialias(g, lines);
                let state = &mut self.channels[channel];
                let mut time = [[0.0f32; 18]; 32];
                hybrid(g, lines, &mut state.overlap, &mut time);
                let base = granule * 576;
                for sample in 0..18 {
                    let mut subbands = [0.0f32; 32];
                    for (subband, row) in time.iter().enumerate() {
                        subbands[subband] = row[sample];
                    }
                    let mut pcm = [0.0f32; 32];
                    synthesis(state, &subbands, &mut pcm);
                    for (j, value) in pcm.iter().enumerate() {
                        let index = (base + sample * 32 + j) * channels + channel;
                        if let Some(slot) = out.get_mut(index) {
                            *slot = (value * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16;
                        }
                    }
                }
            }
        }
        self.frames += 1;
        result.map(|()| header)
    }
}

/// The reservoir held to its reach.
fn trimmed(mut reservoir: Vec<u8>) -> Vec<u8> {
    if reservoir.len() > RESERVOIR {
        let drop = reservoir.len() - RESERVOIR;
        reservoir.drain(..drop);
    }
    reservoir
}

/// A frame's granules in a line, for a probe: each channel's block type,
/// mixed flag, big values and tables; the header's stereo modes.
pub fn describe(frame: &[u8]) -> Option<String> {
    let header = parse_header(frame).ok()?;
    let at = 4 + usize::from(header.crc) * 2;
    let side = frame.get(at..at + side_info_bytes(header.channels))?;
    let info = parse_side_info(side, header.channels).ok()?;
    let mut out = format!(
        "mode {} ext {} mdb {}:",
        header.channel_mode, header.mode_extension, info.main_data_begin
    );
    for granule in 0..2 {
        for channel in 0..header.channels {
            let g = &info.granules[granule][channel];
            out += &format!(
                " g{granule}c{channel}[bt{} mx{} ws{} bv{} p23 {} tab {:?} r0 {} r1 {} sc{} gg{} pre{} ss{} c1t{}]",
                g.block_type,
                u8::from(g.mixed_block),
                u8::from(g.window_switching),
                g.big_values,
                g.part2_3_length,
                g.table_select,
                g.region0_count,
                g.region1_count,
                g.scalefac_compress,
                g.global_gain,
                u8::from(g.preflag),
                u8::from(g.scalefac_scale),
                u8::from(g.count1table_select)
            );
        }
    }
    Some(out)
}

// ---------------------------------------------------------------- scalefactors

const SLEN: [(usize, usize); 16] = [
    (0, 0),
    (0, 1),
    (0, 2),
    (0, 3),
    (3, 0),
    (1, 1),
    (1, 2),
    (1, 3),
    (2, 1),
    (2, 2),
    (2, 3),
    (3, 1),
    (3, 2),
    (3, 3),
    (4, 2),
    (4, 3),
];

/// The scalefactors, long ones at 0..22 and short ones at 22.. (12 bands
/// times 3 windows, window-major within a band: `22 + 3 * band + window`);
/// a mixed block's long bands 0..8 then its short bands from 3.
fn read_scalefactors(
    bits: &mut Bits,
    g: &Granule,
    granule: usize,
    scfsi: &[bool; 4],
    previous: &[i32; SCALEFACS],
    out: &mut [i32; SCALEFACS],
) {
    let (slen1, slen2) = SLEN[g.scalefac_compress];
    if g.block_type == 2 {
        let mut band = 0;
        if g.mixed_block {
            for sfb in 0..8 {
                out[sfb] = bits.get(slen1) as i32;
            }
            band = 3;
        }
        for sfb in band..12 {
            let slen = if sfb < 6 { slen1 } else { slen2 };
            for window in 0..3 {
                out[22 + 3 * sfb + window] = bits.get(slen) as i32;
            }
        }
    } else {
        const GROUPS: [(usize, usize); 4] = [(0, 6), (6, 11), (11, 16), (16, 21)];
        for (group, &(from, to)) in GROUPS.iter().enumerate() {
            let slen = if group < 2 { slen1 } else { slen2 };
            if granule == 1 && scfsi[group] {
                out[from..to].copy_from_slice(&previous[from..to]);
            } else {
                for sfb in from..to {
                    out[sfb] = bits.get(slen) as i32;
                }
            }
        }
    }
}

// ---------------------------------------------------------------- huffman lines

/// The band's first lines, long blocks, with the end at 576.
fn long_bands(rate: usize) -> [usize; 23] {
    let mut bands = [0usize; 23];
    for (i, &width) in BAND_LONG[rate].iter().enumerate() {
        bands[i + 1] = bands[i] + usize::from(width);
    }
    bands
}

/// Short blocks' band starts, one window, with the end at 192.
fn short_bands(rate: usize) -> [usize; 14] {
    let mut bands = [0usize; 14];
    for (i, &width) in BAND_SHORT[rate].iter().enumerate() {
        bands[i + 1] = bands[i] + usize::from(width);
    }
    bands
}

fn huffman_decode(
    bits: &mut Bits,
    g: &Granule,
    rate: usize,
    end: usize,
    is: &mut [i32; LINES],
) -> Result<(), ()> {
    let trees = trees();
    let long = long_bands(rate);
    let (region1, region2) = if g.window_switching && g.block_type == 2 {
        (36, LINES)
    } else {
        (
            long[(g.region0_count + 1).min(22)],
            long[(g.region0_count + g.region1_count + 2).min(22)],
        )
    };
    let big_end = (g.big_values * 2).min(LINES);
    let mut line = 0;
    while line < big_end {
        let region = if line < region1 {
            0
        } else if line < region2 {
            1
        } else {
            2
        };
        let table = g.table_select[region];
        let region_end = big_end.min(match region {
            0 => region1,
            1 => region2,
            _ => LINES,
        });
        match trees.big.get(table).and_then(Option::as_ref) {
            Some((tree, linbits)) => {
                while line < region_end {
                    let (x, y) = tree.decode(bits).ok_or(())?;
                    let mut x = i32::from(x);
                    let mut y = i32::from(y);
                    if *linbits > 0 && x == 15 {
                        x += bits.get(usize::from(*linbits)) as i32;
                    }
                    if x != 0 && bits.get_bool() {
                        x = -x;
                    }
                    if *linbits > 0 && y == 15 {
                        y += bits.get(usize::from(*linbits)) as i32;
                    }
                    if y != 0 && bits.get_bool() {
                        y = -y;
                    }
                    is[line] = x;
                    is[line + 1] = y;
                    line += 2;
                }
            }
            None => {
                if table != 0 {
                    return Err(());
                }
                // Table 0: every value 0.
                line = region_end;
            }
        }
    }
    // The count1 region: quadruples until the data runs out or the lines
    // do; a quadruple begun past the end is thrown away.
    let tree = &trees.quad[usize::from(g.count1table_select)];
    while bits.at < end && line + 4 <= LINES {
        let (value, _) = tree.decode(bits).ok_or(())?;
        let mut quad = [0i32; 4];
        for (k, slot) in quad.iter_mut().enumerate() {
            if (value >> (3 - k)) & 1 == 1 {
                *slot = if bits.get_bool() { -1 } else { 1 };
            }
        }
        if bits.at > end {
            break;
        }
        is[line..line + 4].copy_from_slice(&quad);
        line += 4;
    }
    Ok(())
}

// ---------------------------------------------------------------- requantise

const PRETAB: [i32; 22] = [
    0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 3, 3, 3, 2, 0,
];

fn pow43(value: i32) -> f32 {
    let magnitude = (value.unsigned_abs() as f32).powf(4.0 / 3.0);
    if value < 0 {
        -magnitude
    } else {
        magnitude
    }
}

/// The lines requantised (2.4.3.4), and short blocks' lines reordered
/// into the standard's window-interleaved order.
fn requantise(
    g: &Granule,
    rate: usize,
    scalefac: &[i32; SCALEFACS],
    is: &[i32; LINES],
    xr: &mut [f32; LINES],
) {
    let long = long_bands(rate);
    let short = short_bands(rate);
    let multiplier = if g.scalefac_scale { 1.0 } else { 0.5 };
    let global = 2.0f32.powf((g.global_gain as f32 - 210.0) / 4.0);
    xr.fill(0.0);
    let short_start = if g.block_type == 2 {
        if g.mixed_block {
            36
        } else {
            0
        }
    } else {
        LINES
    };
    // Long lines.
    let mut sfb = 0;
    for line in 0..short_start.min(LINES) {
        while sfb < 21 && line >= long[sfb + 1] {
            sfb += 1;
        }
        let pre = if g.preflag { PRETAB[sfb] } else { 0 };
        let scale = 2.0f32.powf(-multiplier * (scalefac[sfb] + pre) as f32);
        xr[line] = pow43(is[line]) * global * scale;
    }
    // Short lines, reordered: from window-major within a band to
    // line-major with the three windows interleaved.
    if g.block_type == 2 {
        let first_sfb = if g.mixed_block { 3 } else { 0 };
        for sfb in first_sfb..13 {
            let start = short[sfb];
            let width = short[sfb + 1] - start;
            for window in 0..3 {
                let gain = 2.0f32.powf(
                    (g.global_gain as f32 - 210.0 - 8.0 * g.subblock_gain[window] as f32) / 4.0,
                );
                let scale = if sfb < 12 {
                    2.0f32.powf(-multiplier * scalefac[22 + 3 * sfb + window] as f32)
                } else {
                    1.0
                };
                for i in 0..width {
                    let from = start * 3 + window * width + i;
                    let to = start * 3 + i * 3 + window;
                    if from < LINES && to < LINES {
                        xr[to] = pow43(is[from]) * gain * scale;
                    }
                }
            }
        }
    }
}

// ---------------------------------------------------------------- stereo

/// M/S and intensity stereo on a joint stereo granule (2.4.3.4.9); the
/// right channel's side info and scalefactors give the intensity
/// positions.
fn stereo(
    header: Header,
    right_info: &Granule,
    right_scalefac: &[i32; SCALEFACS],
    left: &mut [f32; LINES],
    right: &mut [f32; LINES],
) {
    let ms = header.mode_extension & 2 != 0;
    let intensity = header.mode_extension & 1 != 0;
    // Which lines intensity stereo covers: by band, those past the right
    // channel's last non-zero band.
    let mut is_line = [false; LINES];
    let mut is_pos = [7i32; LINES];
    if intensity {
        let rate = header.sample_rate_index;
        let long = long_bands(rate);
        let short = short_bands(rate);
        if right_info.block_type == 2 {
            let first_sfb = if right_info.mixed_block { 3 } else { 0 };
            // Each window on its own: the last band with a non-zero line.
            for window in 0..3 {
                let mut last_nonzero = None;
                for sfb in first_sfb..13 {
                    let start = short[sfb];
                    let width = short[sfb + 1] - start;
                    if (0..width).any(|i| right[start * 3 + i * 3 + window] != 0.0) {
                        last_nonzero = Some(sfb);
                    }
                }
                let from = last_nonzero.map_or(first_sfb, |sfb| sfb + 1);
                for sfb in from..13 {
                    let start = short[sfb];
                    let width = short[sfb + 1] - start;
                    let pos = if sfb < 12 {
                        right_scalefac[22 + 3 * sfb + window]
                    } else {
                        right_scalefac[22 + 3 * 11 + window]
                    };
                    for i in 0..width {
                        let line = start * 3 + i * 3 + window;
                        is_line[line] = true;
                        is_pos[line] = pos;
                    }
                }
            }
            if right_info.mixed_block {
                mark_long_intensity(&long, right_scalefac, right, 36, &mut is_line, &mut is_pos);
            }
        } else {
            mark_long_intensity(
                &long,
                right_scalefac,
                right,
                LINES,
                &mut is_line,
                &mut is_pos,
            );
        }
    }
    let root_half = std::f32::consts::FRAC_1_SQRT_2;
    for line in 0..LINES {
        if is_line[line] && is_pos[line] != 7 {
            let ratio = (is_pos[line] as f32 * std::f32::consts::PI / 12.0).tan();
            let l = left[line];
            left[line] = l * ratio / (1.0 + ratio);
            right[line] = l / (1.0 + ratio);
        } else if ms {
            let (m, s) = (left[line], right[line]);
            left[line] = (m + s) * root_half;
            right[line] = (m - s) * root_half;
        }
    }
}

/// Long bands' intensity marking up to `limit` lines.
fn mark_long_intensity(
    long: &[usize; 23],
    right_scalefac: &[i32; SCALEFACS],
    right: &[f32; LINES],
    limit: usize,
    is_line: &mut [bool; LINES],
    is_pos: &mut [i32; LINES],
) {
    let mut last_nonzero = None;
    for sfb in 0..22 {
        let (start, end) = (long[sfb], long[sfb + 1].min(limit));
        if start >= limit {
            break;
        }
        if right[start..end].iter().any(|&v| v != 0.0) {
            last_nonzero = Some(sfb);
        }
    }
    let from = last_nonzero.map_or(0, |sfb| sfb + 1);
    for sfb in from..22 {
        let (start, end) = (long[sfb], long[sfb + 1].min(limit));
        if start >= limit {
            break;
        }
        let pos = right_scalefac[sfb.min(20)];
        for line in start..end {
            is_line[line] = true;
            is_pos[line] = pos;
        }
    }
}

// ---------------------------------------------------------------- alias reduction

fn alias_coefficients() -> &'static [(f32, f32); 8] {
    static COEFFICIENTS: OnceLock<[(f32, f32); 8]> = OnceLock::new();
    COEFFICIENTS.get_or_init(|| {
        const C: [f32; 8] = [
            -0.6, -0.535, -0.33, -0.185, -0.095, -0.041, -0.0142, -0.0037,
        ];
        C.map(|c| {
            let norm = (1.0 + c * c).sqrt();
            (1.0 / norm, c / norm)
        })
    })
}

fn antialias(g: &Granule, xr: &mut [f32; LINES]) {
    let boundaries = if g.block_type == 2 {
        if g.mixed_block {
            1
        } else {
            0
        }
    } else {
        31
    };
    let coefficients = alias_coefficients();
    for subband in 1..=boundaries {
        for (i, &(cs, ca)) in coefficients.iter().enumerate() {
            let up = 18 * subband - 1 - i;
            let down = 18 * subband + i;
            let (bu, bd) = (xr[up], xr[down]);
            xr[up] = bu * cs - bd * ca;
            xr[down] = bd * cs + bu * ca;
        }
    }
}

// ---------------------------------------------------------------- hybrid filterbank

struct Imdct {
    /// `cos(pi / 72 (2 i + 1 + 18)(2 k + 1))`, i in 0..36, k in 0..18.
    long: [[f32; 18]; 36],
    /// `cos(pi / 24 (2 i + 1 + 6)(2 k + 1))`, i in 0..12, k in 0..6.
    short: [[f32; 6]; 12],
    /// The windows by block type.
    windows: [[f32; 36]; 4],
}

fn imdct() -> &'static Imdct {
    static IMDCT: OnceLock<Imdct> = OnceLock::new();
    IMDCT.get_or_init(|| {
        use std::f64::consts::PI;
        let mut long = [[0.0f32; 18]; 36];
        for (i, row) in long.iter_mut().enumerate() {
            for (k, value) in row.iter_mut().enumerate() {
                *value = (PI / 72.0 * (2 * i + 1 + 18) as f64 * (2 * k + 1) as f64).cos() as f32;
            }
        }
        let mut short = [[0.0f32; 6]; 12];
        for (i, row) in short.iter_mut().enumerate() {
            for (k, value) in row.iter_mut().enumerate() {
                *value = (PI / 24.0 * (2 * i + 1 + 6) as f64 * (2 * k + 1) as f64).cos() as f32;
            }
        }
        let mut windows = [[0.0f32; 36]; 4];
        for i in 0..36 {
            let normal = (PI / 36.0 * (i as f64 + 0.5)).sin() as f32;
            windows[0][i] = normal;
            windows[1][i] = match i {
                0..=17 => normal,
                18..=23 => 1.0,
                24..=29 => (PI / 12.0 * (i as f64 - 18.0 + 0.5)).sin() as f32,
                _ => 0.0,
            };
            windows[3][i] = match i {
                0..=5 => 0.0,
                6..=11 => (PI / 12.0 * (i as f64 - 6.0 + 0.5)).sin() as f32,
                12..=17 => 1.0,
                _ => normal,
            };
            windows[2][i] = if i < 12 {
                (PI / 12.0 * (i as f64 + 0.5)).sin() as f32
            } else {
                0.0
            };
        }
        Imdct {
            long,
            short,
            windows,
        }
    })
}

/// The IMDCTs with their windows, the overlap-add and the frequency
/// inversion: `time[subband][sample]`.
fn hybrid(
    g: &Granule,
    xr: &[f32; LINES],
    overlap: &mut [[f32; 18]; 32],
    time: &mut [[f32; 18]; 32],
) {
    let tables = imdct();
    for subband in 0..32 {
        let lines = &xr[18 * subband..18 * subband + 18];
        let block_type = if g.block_type == 2 && g.mixed_block && subband < 2 {
            0
        } else {
            g.block_type
        };
        let mut raw = [0.0f32; 36];
        if block_type == 2 {
            for window in 0..3 {
                for i in 0..12 {
                    let mut sum = 0.0f32;
                    for k in 0..6 {
                        sum += lines[3 * k + window] * tables.short[i][k];
                    }
                    raw[6 + 6 * window + i] += sum * tables.windows[2][i];
                }
            }
        } else {
            let window = &tables.windows[usize::from(block_type)];
            for i in 0..36 {
                let mut sum = 0.0f32;
                for k in 0..18 {
                    sum += lines[k] * tables.long[i][k];
                }
                raw[i] = sum * window[i];
            }
        }
        for i in 0..18 {
            time[subband][i] = raw[i] + overlap[subband][i];
            overlap[subband][i] = raw[i + 18];
        }
        if subband % 2 == 1 {
            for i in (1..18).step_by(2) {
                time[subband][i] = -time[subband][i];
            }
        }
    }
}

// ---------------------------------------------------------------- synthesis

struct Synthesis {
    /// `cos((16 + i)(2 k + 1) pi / 64)`, i in 0..64, k in 0..32.
    n: [[f32; 32]; 64],
    /// The window `D`, 512 values.
    d: [f32; 512],
}

fn synthesis_tables() -> &'static Synthesis {
    static SYNTHESIS: OnceLock<Synthesis> = OnceLock::new();
    SYNTHESIS.get_or_init(|| {
        use std::f64::consts::PI;
        let mut n = [[0.0f32; 32]; 64];
        for (i, row) in n.iter_mut().enumerate() {
            for (k, value) in row.iter_mut().enumerate() {
                *value = ((16 + i) as f64 * (2 * k + 1) as f64 * PI / 64.0).cos() as f32;
            }
        }
        let mut d = [0.0f32; 512];
        for (i, &value) in WINDOW.iter().enumerate() {
            let scaled = value as f32 / 65_536.0;
            d[i] = scaled;
            if i != 0 && i != 256 {
                d[512 - i] = if i % 64 == 0 { scaled } else { -scaled };
            }
        }
        Synthesis { n, d }
    })
}

/// 32 subband samples into 32 PCM samples (2.4.3.6, the standard's
/// polyphase synthesis).
fn synthesis(state: &mut ChannelState, subbands: &[f32; 32], out: &mut [f32; 32]) {
    let tables = synthesis_tables();
    // V shifted by 64: the ring's write position moves back by 64.
    state.v_at = (state.v_at + 1024 - 64) % 1024;
    for i in 0..64 {
        let mut sum = 0.0f32;
        for k in 0..32 {
            sum += tables.n[i][k] * subbands[k];
        }
        state.v[(state.v_at + i) % 1024] = sum;
    }
    let v = |index: usize| state.v[(state.v_at + index) % 1024];
    for (j, value) in out.iter_mut().enumerate() {
        let mut sum = 0.0f32;
        for i in 0..8 {
            // U[64 i + j] = V[128 i + j]; U[64 i + 32 + j] = V[128 i + 96 + j].
            sum += v(128 * i + j) * tables.d[64 * i + j];
            sum += v(128 * i + 96 + j) * tables.d[64 * i + 32 + j];
        }
        *value = sum;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn complete(codes: &[(u8, u32)]) -> bool {
        let sum: f64 = codes
            .iter()
            .map(|&(len, _)| 2f64.powi(-i32::from(len)))
            .sum();
        let bits: Vec<String> = codes
            .iter()
            .map(|&(len, code)| format!("{code:0width$b}", width = usize::from(len)))
            .collect();
        let prefix_free = bits.iter().enumerate().all(|(i, p)| {
            bits.iter()
                .enumerate()
                .all(|(j, q)| i == j || !q.starts_with(p))
        });
        sum == 1.0 && prefix_free
    }

    #[test]
    fn every_huffman_table_is_a_complete_prefix_code() {
        let mut seen = 0;
        for index in 0..32 {
            let Some((table, _)) = mp3_tables::big_value_table(index) else {
                assert!(matches!(index, 0 | 4 | 14), "table {index} missing");
                continue;
            };
            seen += 1;
            let n = (table.len() as f64).sqrt() as usize;
            assert_eq!(n * n, table.len(), "table {index}");
            let codes: Vec<(u8, u32)> =
                table.iter().map(|&(_, _, len, code)| (len, code)).collect();
            assert!(complete(&codes), "table {index}");
            let mut pairs: Vec<(u8, u8)> = table.iter().map(|&(x, y, _, _)| (x, y)).collect();
            pairs.sort_unstable();
            pairs.dedup();
            assert_eq!(pairs.len(), n * n, "table {index} covers every pair");
        }
        assert_eq!(seen, 29);
        for quad in [QUAD_A, QUAD_B] {
            let codes: Vec<(u8, u32)> = quad
                .iter()
                .map(|&(len, code)| (len, u32::from(code)))
                .collect();
            assert!(complete(&codes));
        }
    }

    #[test]
    fn the_standards_small_tables_read_as_published() {
        // Table 1: (0,0) 1, (0,1) 001, (1,0) 01, (1,1) 000.
        let one: Vec<(u8, u8, u8, u32)> = mp3_tables::TABLE_1.to_vec();
        assert!(one.contains(&(0, 0, 1, 0b1)));
        assert!(one.contains(&(0, 1, 3, 0b001)));
        assert!(one.contains(&(1, 0, 2, 0b01)));
        assert!(one.contains(&(1, 1, 3, 0b000)));
        // Count1 table B is the plain four bits inverted.
        for (value, &(len, code)) in QUAD_B.iter().enumerate() {
            assert_eq!((len, code), (4, 15 - value as u8));
        }
        // The linbits of tables 16 to 31.
        let linbits: Vec<u8> = (16..32)
            .map(|i| mp3_tables::big_value_table(i).unwrap().1)
            .collect();
        assert_eq!(
            linbits,
            [1, 2, 3, 4, 6, 8, 10, 13, 4, 5, 6, 7, 8, 9, 11, 13]
        );
    }

    #[test]
    fn the_band_tables_and_window_are_the_standards() {
        for row in BAND_LONG {
            assert_eq!(row.iter().map(|&w| usize::from(w)).sum::<usize>(), 576);
        }
        for row in BAND_SHORT {
            assert_eq!(row.iter().map(|&w| usize::from(w)).sum::<usize>(), 192);
        }
        // 32 kHz: bands 0..8 end at 36, where a mixed block's long part ends.
        assert_eq!(long_bands(2)[8], 36);
        assert_eq!(&long_bands(2)[..9], &[0, 4, 8, 12, 16, 20, 24, 30, 36]);
        assert_eq!(WINDOW[0], 0);
        assert_eq!(WINDOW[64], 213);
        assert_eq!(WINDOW[256], 75_038);
        let d = &synthesis_tables().d;
        assert!((d[256] - 1.144_989).abs() < 1e-5);
        assert_eq!(d[512 - 64], d[64]);
        assert_eq!(d[512 - 65], -d[65]);
    }

    #[test]
    fn a_header_parses() {
        // MPEG-1 Layer III, no CRC, 256 kbps, 32 kHz, joint stereo, M/S.
        let header = parse_header(&[0xFF, 0xFB, 0xD8, 0x60]).unwrap();
        assert_eq!(header.bitrate_kbps, 256);
        assert_eq!(header.sample_rate, 32_000);
        assert_eq!(header.channel_mode, 1);
        assert_eq!(header.mode_extension, 2);
        assert_eq!(header.frame_bytes, 1152);
        assert!(!header.crc);
        assert_eq!(
            parse_header(&[0xFF, 0xF3, 0xD8, 0x60]),
            Err(Error::Unsupported)
        );
        assert_eq!(
            parse_header(&[0x00, 0xFB, 0xD8, 0x60]),
            Err(Error::BadHeader)
        );
    }

    #[test]
    fn a_silent_frame_decodes_to_silence() {
        // Header, 32 bytes of side info all zero (every table 0, no
        // lines), the rest zero.
        let mut frame = vec![0u8; 1152];
        frame[..4].copy_from_slice(&[0xFF, 0xFB, 0xD8, 0x60]);
        let mut out = vec![1i16; 2 * SAMPLES_PER_FRAME];
        let mut decoder = Decoder::new();
        let header = decoder.decode(&frame, &mut out).unwrap();
        assert_eq!(header.channels, 2);
        assert!(out.iter().all(|&s| s == 0));
        assert_eq!(decoder.frames, 1);
    }

    #[test]
    fn a_single_line_comes_out_as_a_tone() {
        // A frame whose first granule, left channel, carries one big-value
        // pair from table 1 at (1, 0) in line 0: the result is a
        // sinusoid of the first subband, not silence, and the right
        // channel (M/S off, plain stereo) stays silent.
        let mut frame = vec![0u8; 1152];
        frame[..4].copy_from_slice(&[0xFF, 0xFB, 0xD8, 0x00]);
        // Side info: main_data_begin 0 (9 bits), private 3, scfsi 8 bits
        // of 0, then granule 0 channel 0: part2_3_length 12 bits = 3,
        // big_values 9 bits = 1, global_gain 8 bits = 210,
        // scalefac_compress 4 = 0, window_switching 0, table_select 3 x 5
        // bits = 1, 0, 0, region0 4 bits 0, region1 3 bits 0, preflag 0,
        // scalefac_scale 0, count1table 0.
        let mut bits = Vec::<u8>::new();
        let mut push = |value: u32, n: usize| {
            for i in (0..n).rev() {
                bits.push(((value >> i) & 1) as u8);
            }
        };
        push(0, 9);
        push(0, 3);
        push(0, 8);
        push(3, 12);
        push(1, 9);
        push(210, 8);
        push(0, 4);
        push(0, 1);
        push(1, 5);
        push(0, 5);
        push(0, 5);
        push(0, 4);
        push(0, 3);
        push(0, 3);
        let side_bits = bits.len();
        for (i, bit) in bits.iter().enumerate() {
            frame[4 + i / 8] |= bit << (7 - i % 8);
        }
        assert!(side_bits <= 32 * 8);
        // Main data at byte 36: scalefactors none (slen 0,0), then the
        // pair (1, 0) in table 1 is "01", then the sign of x: 0.
        frame[36] = 0b0100_0000;
        let mut out = vec![0i16; 2 * SAMPLES_PER_FRAME];
        let mut decoder = Decoder::new();
        decoder.decode(&frame, &mut out).unwrap();
        let left_energy: i64 = out
            .iter()
            .step_by(2)
            .map(|&s| i64::from(s) * i64::from(s))
            .sum();
        let right_energy: i64 = out
            .iter()
            .skip(1)
            .step_by(2)
            .map(|&s| i64::from(s) * i64::from(s))
            .sum();
        assert!(left_energy > 0, "the line made a sound");
        assert_eq!(right_energy, 0);
    }
}
