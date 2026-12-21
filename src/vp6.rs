//! The movies' video: On2's VP6.0 decoder as the original runs it (item 170,
//! `tools/research-movies/REPORT.md`).
//!
//! `SPEED2.EXE` carries On2's `VP60D 6.1.0.5` (`0x400348`); the movie player
//! creates it (`0x7024D7`), turns its post-processing off (`0x702593` with
//! `0, 0`) and hands it each `MV0K`/`MV0F` payload (`0x702C9D`). Every one of
//! the 25 playable movies is one profile: sub-version 7, no filter header,
//! progressive, separated coefficients, which is the one path built here.
//! Anything else is refused rather than guessed.
//!
//! The decode, by the original's functions:
//!
//! - **The header** (`0x707CF8`): raw bits for the frame kind, quantiser and
//!   the coefficient partition's offset, then the bool coder for the sizes,
//!   the golden-frame flag and whether the coefficients are Huffman-coded.
//! - **The bool coder** (`0x707BCA`, `0x70D801`, `0x70D87A`). Its
//!   equiprobable read doubles the split it keeps, so a range of 255 that
//!   reads a 0 becomes 256 where the usual VP6 coder (FFmpeg's) renormalises
//!   to 128; the next read with a probability under 128 can come out
//!   differently. This is the original's, kept.
//! - **The models**: the mode statistics and their probabilities
//!   (`0x70F5AC`, `0x70F4EA`, `0x70F32B`), the vector models (`0x70F1F3`),
//!   the coefficient models and reorder (`0x706F35`, `0x706AC2`), the DC
//!   contexts (`0x70F16E`) and the Huffman trees built from them
//!   (`0x706D62`, `0x706B27`, `0x706C67`, `0x70EE7C`, `0x70EE33`).
//! - **A macroblock** (`0x70E69C`): its mode from the neighbours' vectors
//!   (`0x70DE83`, `0x70DB59`, `0x70E42E`, `0x70DB16`, `0x70DC4C`), six blocks
//!   of tokens (`0x707319` bool, `0x70E9B0` Huffman), the DC prediction
//!   (`0x70E92E`), the inverse transform (`0x71E136` DC only, `0x71DA07`
//!   full; `0x71DE7C`, the first ten coefficients, is the full one with the
//!   zero terms dropped) and the reconstruction (`0x70E1EE`, `0x70DF7C`,
//!   `0x7043D2`'s bilinear filters, `0x71D296`'s clamp).
//! - **The frame's end** (`0x702C9D`): the new frame becomes the last, its
//!   border is replicated (`0x704D87`), and on a keyframe or the golden flag
//!   it is copied to the golden frame.
//!
//! The executable picks its transforms by CPU (`0x70D01A`): a PC with SSE2
//! runs `0x71FAA0`, `0x71F69F` and `0x71F1A6`. On2's SIMD and C transforms
//! must agree, or its streams would drift between machines; the C ones are
//! the ones read here.
//!
//! The tables are `SPEED2.EXE`'s, read out once offline and committed
//! here. A vector that reaches
//! past the reference's border reads outside the original's frame buffer;
//! here it is clamped to the plane and counted (`far_vectors`).

/// The luma border, pixels on each side (`0x704B8B`: stride `width + 0x60`).
const LUMA_BORDER: usize = 48;
/// The chroma border.
const CHROMA_BORDER: usize = 24;
/// The macroblock maps' border, in macroblocks (`0x704B8B`: `+6`).
const MAP_BORDER: usize = 3;
/// The reference no block of a fresh row or frame matches (`0x70710A`).
const NO_REFERENCE: u8 = 4;

/// Why a frame was not decoded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    /// A predicted frame before any keyframe.
    NoKeyframe,
    /// A profile the movies do not use: the original's other paths are not
    /// built.
    Unsupported(&'static str),
    /// A keyframe whose size differs from the first one's.
    SizeChanged,
    /// Fewer bytes than a header.
    Truncated,
}

/// The decoded picture: the last frame, its visible part.
pub struct Picture<'a> {
    pub width: usize,
    pub height: usize,
    pub y: &'a [u8],
    pub y_stride: usize,
    pub u: &'a [u8],
    pub v: &'a [u8],
    pub uv_stride: usize,
}

/// `0x707C3C`, `0x707C7A`: the header's raw bits, most significant first.
struct RawBits<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl RawBits<'_> {
    fn read(&mut self, count: u32) -> u32 {
        let mut value = 0;
        for _ in 0..count {
            let byte = self.bytes.get(self.at >> 3).copied().unwrap_or(0);
            value = (value << 1) | u32::from((byte >> (7 - (self.at & 7))) & 1);
            self.at += 1;
        }
        value
    }
}

/// `0x707BCA`: the bool coder, a byte at a time.
struct BoolCoder<'a> {
    bytes: &'a [u8],
    at: usize,
    range: u32,
    value: u32,
    count: u32,
}

impl<'a> BoolCoder<'a> {
    fn new(bytes: &'a [u8], start: usize) -> Self {
        let byte = |offset: usize| u32::from(bytes.get(start + offset).copied().unwrap_or(0));
        Self {
            bytes,
            at: start + 4,
            range: 255,
            value: byte(0) << 24 | byte(1) << 16 | byte(2) << 8 | byte(3),
            count: 8,
        }
    }

    #[inline]
    fn next_byte(&mut self) -> u32 {
        let byte = self.bytes.get(self.at).copied().unwrap_or(0);
        self.at += 1;
        u32::from(byte)
    }

    /// `0x70D801`: one bit whose 0 has probability `probability / 256`.
    #[inline]
    fn get(&mut self, probability: u8) -> bool {
        let split = (((self.range - 1) * u32::from(probability)) >> 8) + 1;
        let threshold = split << 24;
        let bit = self.value >= threshold;
        let range = if bit {
            self.value -= threshold;
            self.range - split
        } else {
            split
        };
        // The original doubles the range a bit at a time until it is 0x80 or
        // more, reading a byte into the value's low bits each eighth
        // doubling. Done in one shift (the range is 1 to 0x7F here, so 1 to
        // 7 doublings, and at most one byte falls due): the same bits.
        if range < 0x80 {
            let shift = range.leading_zeros() - 24;
            self.range = range << shift;
            self.value <<= shift;
            let count = self.count as i32 - shift as i32;
            if count <= 0 {
                self.value |= self.next_byte() << (-count) as u32;
                self.count = (count + 8) as u32;
            } else {
                self.count = count as u32;
            }
        } else {
            self.range = range;
        }
        bit
    }

    /// `0x70D87A` (and `0x706A61`, the sign): the equiprobable bit, its
    /// range always doubled once.
    #[inline]
    fn half(&mut self) -> bool {
        let split = (self.range + 1) >> 1;
        let threshold = split << 24;
        let (bit, kept) = if self.value < threshold {
            self.value <<= 1;
            (false, split)
        } else {
            self.value = (self.value - threshold) << 1;
            (true, self.range - split)
        };
        self.count -= 1;
        if self.count == 0 {
            self.value |= self.next_byte();
            self.count = 8;
        }
        self.range = kept * 2;
        bit
    }

    /// `0x707C18`: `count` equiprobable bits, the first the highest.
    fn bits(&mut self, count: u32) -> u32 {
        let mut value = 0;
        for _ in 0..count {
            value = (value << 1) | u32::from(self.half());
        }
        value
    }

    /// A model value: seven bits doubled, 0 made 1 (`0x706F35`, `0x70F1F3`).
    fn model_value(&mut self) -> u8 {
        let value = (self.bits(7) << 1) as u8;
        if value == 0 {
            1
        } else {
            value
        }
    }
}

/// `0x70D99E`, `0x70D8DB`: the Huffman partition's bits, most significant
/// first.
struct BitReader<'a> {
    bytes: &'a [u8],
    at: usize,
    cache: u64,
    held: u32,
}

impl<'a> BitReader<'a> {
    fn new(bytes: &'a [u8], start: usize) -> Self {
        Self {
            bytes,
            at: start,
            cache: 0,
            held: 0,
        }
    }

    #[inline]
    fn refill(&mut self) {
        while self.held <= 56 {
            let byte = u64::from(self.bytes.get(self.at).copied().unwrap_or(0));
            self.at += 1;
            self.cache |= byte << (56 - self.held);
            self.held += 8;
        }
    }

    #[inline]
    fn peek(&mut self, count: u32) -> u32 {
        if self.held < count {
            self.refill();
        }
        (self.cache >> (64 - count)) as u32
    }

    #[inline]
    fn skip(&mut self, count: u32) {
        self.cache <<= count;
        self.held -= count;
    }

    #[inline]
    fn bit(&mut self) -> u32 {
        let value = self.peek(1);
        self.skip(1);
        value
    }

    #[inline]
    fn read(&mut self, count: u32) -> u32 {
        if count == 0 {
            return 0;
        }
        let value = self.peek(count);
        self.skip(count);
        value
    }
}

/// A Huffman tree as `0x70EE7C` builds it: node 0 the root, each child a word
/// `index << 1 | leaf`; and an eight-bit table over it.
#[derive(Clone)]
struct Huffman {
    nodes: [[u8; 2]; 11],
    /// A leaf: `0x8000 | length << 8 | token`; else `0x0800 | node`.
    table: [u16; 256],
}

impl Default for Huffman {
    fn default() -> Self {
        Self {
            nodes: [[1, 1]; 11],
            table: [0x8100; 256],
        }
    }
}

impl Huffman {
    /// `0x70EE7C`. The leaves go into a list sorted by weight, each before
    /// the first of no less (`0x70EE33`); the two lightest are joined, the
    /// join inserted the same way, until one is left. Internal nodes are
    /// numbered down from `leaves - 2` to the root, 0.
    fn build(weights: &mut [u32]) -> Self {
        let leaves = weights.len();
        let mut next = [-1i32; 24];
        let mut weight = [0u32; 24];
        let mut word = [0u8; 24];
        for (leaf, value) in weights.iter_mut().enumerate() {
            if *value == 0 {
                *value = 1;
            }
            weight[leaf] = *value;
            word[leaf] = (leaf as u8) << 1 | 1;
        }
        fn insert(head: &mut i32, new: usize, next: &mut [i32; 24], weight: &[u32; 24]) {
            let mut current = *head;
            let mut previous = current;
            while current != -1 {
                if weight[new] <= weight[current as usize] {
                    break;
                }
                previous = current;
                current = next[current as usize];
            }
            if current == *head {
                *head = new as i32;
            } else {
                next[previous as usize] = new as i32;
            }
            next[new] = current;
        }
        let mut head = 0i32;
        for leaf in 1..leaves {
            insert(&mut head, leaf, &mut next, &weight);
        }
        let mut tree = Self::default();
        let mut node = leaves - 1;
        let mut fresh = leaves;
        loop {
            let lightest = head as usize;
            let second = next[lightest];
            if second == -1 {
                break;
            }
            let second = second as usize;
            node -= 1;
            tree.nodes[node] = [word[lightest], word[second]];
            weight[fresh] = weight[lightest] + weight[second];
            word[fresh] = (node as u8) << 1;
            next[fresh] = -1;
            head = next[second];
            insert(&mut head, fresh, &mut next, &weight);
            fresh += 1;
        }
        for (bits, entry) in tree.table.iter_mut().enumerate() {
            let mut current = 0u8;
            *entry = 0;
            for depth in 1..=8u16 {
                let bit = (bits >> (8 - depth)) & 1;
                current = tree.nodes[usize::from(current >> 1)][bit];
                if current & 1 != 0 {
                    *entry = 0x8000 | depth << 8 | u16::from(current >> 1);
                    break;
                }
            }
            if *entry == 0 {
                *entry = 0x0800 | u16::from(current >> 1);
            }
        }
        tree
    }

    #[inline]
    fn read(&self, bits: &mut BitReader) -> usize {
        let entry = self.table[bits.peek(8) as usize];
        bits.skip(u32::from((entry >> 8) & 0x0F));
        if entry & 0x8000 != 0 {
            return usize::from(entry & 0xFF);
        }
        let mut current = ((entry & 0xFF) as u8) << 1;
        loop {
            current = self.nodes[usize::from(current >> 1)][bits.bit() as usize];
            if current & 1 != 0 {
                return usize::from(current >> 1);
            }
        }
    }
}

/// `0x706B27`: the twelve token leaves' weights from eleven probabilities:
/// 0 the zero run, 1 to 4 the values, 5 to 10 the categories, 11 the end.
fn token_weights(p: &[u8; 11]) -> [u32; 12] {
    let p = p.map(u32::from);
    let mut w = [0u32; 12];
    w[11] = p[0] * p[1] >> 8;
    w[0] = (0xFF - p[1]) * p[0] >> 8;
    w[1] = p[2] * (0xFF - p[0]) >> 8;
    let a = (0xFF - p[2]) * (0xFF - p[0]) >> 8;
    let b = p[3] * a >> 8;
    w[2] = p[4] * b >> 8;
    let b = (0xFF - p[4]) * b >> 8;
    w[3] = p[5] * b >> 8;
    w[4] = (0xFF - p[5]) * b >> 8;
    let a = (0xFF - p[3]) * a >> 8;
    let b = p[6] * a >> 8;
    w[5] = p[7] * b >> 8;
    w[6] = (0xFF - p[7]) * b >> 8;
    let a = (0xFF - p[6]) * a >> 8;
    let b = p[8] * a >> 8;
    w[7] = p[9] * b >> 8;
    w[8] = (0xFF - p[9]) * b >> 8;
    let b = (0xFF - p[8]) * a >> 8;
    w[9] = p[10] * b >> 8;
    w[10] = (0xFF - p[10]) * b >> 8;
    w
}

/// `0x706C67`: the nine run leaves' weights from the first eight run
/// probabilities; leaf `k` is a run of `k + 1`, leaf 8 a long one.
fn run_weights(p: &[u8; 14]) -> [u32; 9] {
    let p = p.map(u32::from);
    let mut w = [0u32; 9];
    let a = p[0] * p[1] >> 8;
    w[0] = p[2] * a >> 8;
    w[1] = (0xFF - p[2]) * a >> 8;
    let a = (0xFF - p[1]) * p[0] >> 8;
    w[2] = p[3] * a >> 8;
    w[3] = (0xFF - p[3]) * a >> 8;
    let a = ((0xFF - p[0]) * p[4] >> 8) * p[5] >> 8;
    w[4] = p[6] * a >> 8;
    w[5] = (0xFF - p[6]) * a >> 8;
    let a = ((0xFF - p[0]) * p[4] >> 8) * (0xFF - p[5]) >> 8;
    w[6] = p[7] * a >> 8;
    w[7] = (0xFF - p[7]) * a >> 8;
    w[8] = (0xFF - p[0]) * (0xFF - p[4]) >> 8;
    w
}

/// The models a frame's header updates.
#[derive(Clone)]
struct Models {
    /// `+0x72C`: per context, A (`+0`) and B (`+10`) for each mode.
    mode_stats: [[u8; 20]; 3],
    /// `+0x77C`: the probability the mode is not the last one.
    mode_same: [[u8; 10]; 3],
    /// `+0x7A4`: the mode tree, by context and last mode.
    mode_tree: [[[u8; 9]; 10]; 3],
    vector_dct: [u8; 2],
    vector_sig: [u8; 2],
    vector_pdv: [[u8; 7]; 2],
    vector_fdv: [[u8; 8]; 2],
    /// `+0x3A0`.
    dccv: [[u8; 11]; 2],
    /// `+0x3B6`: `[plane][ct][group]`.
    ract: [[[[u8; 11]; 6]; 3]; 2],
    /// `+0x560`.
    runv: [[u8; 14]; 2],
    /// `+0x542`.
    dcct: [[[u8; 5]; 3]; 2],
    /// `+0x63C`.
    reorder: [u8; 64],
    /// `+0x5BC`: each coded index's coefficient position (zigzag).
    position: [u8; 64],
    /// `+0x5FC`: the transform each last index selects.
    selector: [u8; 64],
}

impl Default for Models {
    fn default() -> Self {
        Self {
            mode_stats: [[0; 20]; 3],
            mode_same: [[0; 10]; 3],
            mode_tree: [[[0; 9]; 10]; 3],
            vector_dct: [0; 2],
            vector_sig: [0; 2],
            vector_pdv: [[0; 7]; 2],
            vector_fdv: [[0; 8]; 2],
            dccv: [[0; 11]; 2],
            ract: [[[[0; 11]; 6]; 3]; 2],
            runv: [[0; 14]; 2],
            dcct: [[[0; 5]; 3]; 2],
            reorder: [0; 64],
            position: [0; 64],
            selector: [0; 64],
        }
    }
}

/// A neighbour block's record (`0x70710A`): whether its DC was coded (the
/// bool coder's context), its reference and its predicted DC.
#[derive(Clone, Copy)]
struct Neighbour {
    coded: u8,
    reference: u8,
    dc: i16,
}

const FRESH: Neighbour = Neighbour {
    coded: 0,
    reference: NO_REFERENCE,
    dc: 0,
};

/// One frame buffer: three planes with their borders.
#[derive(Clone, Default)]
struct Frame {
    y: Vec<u8>,
    u: Vec<u8>,
    v: Vec<u8>,
}

/// Where the coefficients come from this frame.
enum Coefficients<'a> {
    Bool(BoolCoder<'a>),
    Huffman(BitReader<'a>),
}

/// The frame's sizes.
#[derive(Clone, Copy, Default, PartialEq, Eq)]
struct Layout {
    mb_rows: usize,
    mb_cols: usize,
    y_stride: usize,
    uv_stride: usize,
    y_rows: usize,
    uv_rows: usize,
    map_cols: usize,
}

impl Layout {
    fn new(mb_rows: usize, mb_cols: usize) -> Self {
        let width = mb_cols * 16;
        let height = mb_rows * 16;
        Self {
            mb_rows,
            mb_cols,
            y_stride: width + 2 * LUMA_BORDER,
            uv_stride: (width + 2 * LUMA_BORDER) / 2,
            y_rows: height + 2 * LUMA_BORDER,
            uv_rows: (height + 2 * LUMA_BORDER) / 2,
            map_cols: mb_cols + 2 * MAP_BORDER,
        }
    }
}

/// What a macroblock's mode search found for one reference (`0x70DE83`).
#[derive(Clone, Copy, Default)]
struct Candidates {
    nearest: (i16, i16),
    near: (i16, i16),
    /// The index of the first neighbour found, 12 for none.
    first: usize,
}

impl Parser {
    pub fn new() -> Self {
        Self {
            layout: Layout::default(),
            started: false,
            version: 0,
            quantiser: None,
            dequant: [0; 4],
            models: Models::default(),
            huffman_dc: Default::default(),
            huffman_run: Default::default(),
            huffman_ract: vec![Huffman::default(); 36],
            modes: Vec::new(),
            vectors: Vec::new(),
            neighbour_offsets: [0; 12],
            above_y: Vec::new(),
            above_u: Vec::new(),
            above_v: Vec::new(),
            left: [FRESH; 4],
            last_dc: [[0; 3]; 3],
            zero_runs: [[0; 2]; 2],
            previous_mode: 0,
            overlong_runs: 0,
        }
    }

    fn allocate(&mut self, layout: Layout) {
        self.layout = layout;
        let map = (layout.mb_rows + 2 * MAP_BORDER) * layout.map_cols;
        self.modes = vec![1; map];
        self.vectors = vec![(0, 0); map];
        for (offset, (dy, dx)) in self.neighbour_offsets.iter_mut().zip(NEIGHBOURS) {
            *offset = dy as isize * layout.map_cols as isize + dx as isize;
        }
        self.above_y = vec![FRESH; layout.mb_cols * 2];
        self.above_u = vec![FRESH; layout.mb_cols];
        self.above_v = vec![FRESH; layout.mb_cols];
    }

    /// Parses one `MV0K`/`MV0F` payload into `out` (`0x707CF8` on).
    pub fn parse(&mut self, payload: &[u8], out: &mut Parsed) -> Result<(), Error> {
        if payload.len() < 4 {
            return Err(Error::Truncated);
        }
        // 0x707CF8: the header.
        let mut raw = RawBits {
            bytes: payload,
            at: 0,
        };
        let inter = raw.read(1) != 0;
        let quantiser = raw.read(6) as u8;
        let separated = raw.read(1) != 0;
        let coefficient_offset;
        let mut coder;
        let mut golden_update = false;
        if inter {
            if !self.started {
                return Err(Error::NoKeyframe);
            }
            // Profile 0: the offset is always there.
            coefficient_offset = raw.read(16) as usize;
            coder = BoolCoder::new(payload, 3);
            golden_update = coder.half();
            let _ = separated;
        } else {
            self.version = raw.read(5) as u8;
            let profile = raw.read(2);
            let interlaced = raw.read(1);
            if self.version > 7 {
                return Err(Error::Unsupported("sub-version over 7"));
            }
            if profile != 0 {
                return Err(Error::Unsupported("profile other than 0"));
            }
            if interlaced != 0 {
                return Err(Error::Unsupported("interlaced"));
            }
            coefficient_offset = raw.read(16) as usize;
            coder = BoolCoder::new(payload, 4);
            let mb_rows = coder.bits(8) as usize;
            let mb_cols = coder.bits(8) as usize;
            let _display_rows = coder.bits(8);
            let _display_cols = coder.bits(8);
            let _scaling = coder.bits(2);
            if mb_rows == 0 || mb_cols == 0 {
                return Err(Error::Truncated);
            }
            let layout = Layout::new(mb_rows, mb_cols);
            if !self.started {
                self.allocate(layout);
            } else if layout != self.layout {
                return Err(Error::SizeChanged);
            }
        }
        let huffman = coder.half();
        if self.quantiser != Some(quantiser) {
            // 0x70394D.
            let q = usize::from(quantiser);
            self.dequant = [
                i32::from(Y_DC_DEQUANT[q] << 2),
                i32::from(Y_AC_DEQUANT[q] << 2),
                i32::from(UV_DC_DEQUANT[q] << 2),
                i32::from(UV_AC_DEQUANT[q] << 2),
            ];
            self.quantiser = Some(quantiser);
        }
        let mut coefficients = if huffman {
            Coefficients::Huffman(BitReader::new(payload, coefficient_offset))
        } else {
            Coefficients::Bool(BoolCoder::new(payload, coefficient_offset))
        };

        // 0x7077B2: the models.
        if inter {
            self.parse_mode_models(&mut coder);
            self.parse_vector_models(&mut coder);
            self.previous_mode = 0;
        } else {
            self.models.mode_stats = [[0; 20]; 3];
            for (ctx, stats) in self.models.mode_stats.iter_mut().enumerate() {
                stats.copy_from_slice(&MODE_STATS_DEFAULT[ctx * 20..ctx * 20 + 20]);
            }
            self.models.vector_dct = VECTOR_DCT_DEFAULT;
            self.models.vector_sig = VECTOR_SIG_DEFAULT;
            for component in 0..2 {
                self.models.vector_pdv[component]
                    .copy_from_slice(&PDV_DEFAULT[component * 7..component * 7 + 7]);
                self.models.vector_fdv[component]
                    .copy_from_slice(&FDV_DEFAULT[component * 8..component * 8 + 8]);
            }
            self.modes.fill(1);
            self.models.reorder = DEFAULT_REORDER;
            self.order_tables();
        }
        self.parse_coefficient_models(&mut coder, !inter);
        if huffman {
            self.build_huffman();
        }
        // 0x70717E.
        self.above_y.fill(FRESH);
        self.above_u.fill(FRESH);
        self.above_v.fill(FRESH);
        self.last_dc = [[0, 0, 0], [128, 0, 0], [128, 0, 0]];
        self.zero_runs = [[0; 2]; 2];

        let mbs = self.layout.mb_rows * self.layout.mb_cols;
        out.layout = self.layout;
        out.inter = inter;
        out.golden_update = golden_update;
        out.modes.resize(mbs, 1);
        out.vectors.resize(mbs, [(0, 0); 6]);
        out.residuals.resize(mbs * 6, [0; 64]);
        out.selectors.resize(mbs * 6, 0);
        for row in 0..self.layout.mb_rows {
            self.left = [FRESH; 4];
            for col in 0..self.layout.mb_cols {
                self.parse_macroblock(&mut coder, &mut coefficients, inter, row, col, out);
            }
        }
        self.started = true;
        Ok(())
    }

    /// `0x70F5AC`, then `0x70F32B`.
    fn parse_mode_models(&mut self, coder: &mut BoolCoder) {
        for ctx in 0..3 {
            if coder.get(174) {
                let preset = coder.bits(4) as usize;
                for mode in 0..10 {
                    let at = ((ctx * 16 + preset) * 10 + mode) * 2;
                    self.models.mode_stats[ctx][10 + mode] = MODE_STATS_PRESET[at];
                    self.models.mode_stats[ctx][mode] = MODE_STATS_PRESET[at + 1];
                }
            }
            if coder.get(254) {
                for mode in 0..10 {
                    for half in [10, 0] {
                        let value =
                            mode_delta(coder) + i32::from(self.models.mode_stats[ctx][half + mode]);
                        self.models.mode_stats[ctx][half + mode] = value.clamp(0, 255) as u8;
                    }
                }
            }
        }
        for last in 0..10 {
            for ctx in 0..3 {
                let stats = &self.models.mode_stats[ctx];
                let mut w = [0u32; 10];
                for (mode, weight) in w.iter_mut().enumerate() {
                    if mode != last {
                        *weight = u32::from(stats[mode]) * 100;
                    }
                }
                let sum: u32 = w.iter().sum();
                let a = u32::from(stats[last]);
                let b = u32::from(stats[10 + last]);
                self.models.mode_same[ctx][last] = !((b * 255 / (a + 1 + b)) as u8);
                let p = |numerator: u32, denominator: u32| {
                    ((numerator * 255 / denominator) as u8).wrapping_add(1)
                };
                let w0234 = w[2] + w[4] + w[3] + w[0];
                let w5689 = w[6] + w[9] + w[8] + w[5];
                self.models.mode_tree[ctx][last] = [
                    p(w0234, sum + 1),
                    p(w[2] + w[0], w0234 + 1),
                    p(w[1] + w[7], w5689 + w[7] + 1 + w[1]),
                    p(w[0], w[2] + w[0] + 1),
                    p(w[3], w[4] + w[3] + 1),
                    p(w[1], w[1] + w[7] + 1),
                    p(w[6] + w[5], w5689 + 1),
                    p(w[5], w[6] + w[5] + 1),
                    p(w[8], w[9] + w[8] + 1),
                ];
            }
        }
    }

    /// `0x70F1F3`.
    fn parse_vector_models(&mut self, coder: &mut BoolCoder) {
        for component in 0..2 {
            if coder.get(VECTOR_UPDATE[component * 17]) {
                self.models.vector_dct[component] = coder.model_value();
            }
            if coder.get(VECTOR_UPDATE[component * 17 + 1]) {
                self.models.vector_sig[component] = coder.model_value();
            }
        }
        for component in 0..2 {
            for node in 0..7 {
                if coder.get(VECTOR_UPDATE[component * 17 + 2 + node]) {
                    self.models.vector_pdv[component][node] = coder.model_value();
                }
            }
        }
        for component in 0..2 {
            for node in 0..8 {
                if coder.get(VECTOR_UPDATE[component * 17 + 9 + node]) {
                    self.models.vector_fdv[component][node] = coder.model_value();
                }
            }
        }
    }

    /// `0x706F35`, then `0x70F16E`.
    fn parse_coefficient_models(&mut self, coder: &mut BoolCoder, keyframe: bool) {
        let mut fallback = [0x80u8; 11];
        for plane in 0..2 {
            for node in 0..11 {
                if coder.get(DCCV_UPDATE[plane * 11 + node]) {
                    let value = coder.model_value();
                    fallback[node] = value;
                    self.models.dccv[plane][node] = value;
                } else if keyframe {
                    self.models.dccv[plane][node] = fallback[node];
                }
            }
        }
        if keyframe {
            for group in 0..2 {
                self.models.runv[group].copy_from_slice(&RUNV_DEFAULT[group * 14..group * 14 + 14]);
            }
        }
        if coder.get(128) {
            for position in 1..64 {
                if coder.get(REORDER_UPDATE[position]) {
                    self.models.reorder[position] = coder.bits(4) as u8;
                }
            }
            self.order_tables();
        }
        for group in 0..2 {
            for node in 0..14 {
                if coder.get(RUNV_UPDATE[group * 14 + node]) {
                    self.models.runv[group][node] = coder.model_value();
                }
            }
        }
        for ct in 0..3 {
            for plane in 0..2 {
                for group in 0..6 {
                    for node in 0..11 {
                        let at = ((ct * 2 + plane) * 6 + group) * 11 + node;
                        if coder.get(RACT_UPDATE[at]) {
                            let value = coder.model_value();
                            fallback[node] = value;
                            self.models.ract[plane][ct][group][node] = value;
                        } else if keyframe {
                            self.models.ract[plane][ct][group][node] = fallback[node];
                        }
                    }
                }
            }
        }
        for plane in 0..2 {
            for ctx in 0..3 {
                for node in 0..5 {
                    let at = (node * 3 + ctx) * 2;
                    let value =
                        ((i32::from(self.models.dccv[plane][node]) * DCCV_LINEAR[at] + 0x80) >> 8)
                            + DCCV_LINEAR[at + 1];
                    self.models.dcct[plane][ctx][node] = value.clamp(1, 255) as u8;
                }
            }
        }
    }

    /// `0x706AC2`.
    fn order_tables(&mut self) {
        let models = &mut self.models;
        models.position[0] = 0;
        let mut index = 1;
        for band in 0..16 {
            for position in 1..64 {
                if models.reorder[position] == band {
                    models.position[index] = position as u8;
                    index += 1;
                }
            }
        }
        let mut highest = 0;
        for index in 0..64 {
            highest = highest.max(models.position[index]);
            models.selector[index] = if self.version > 6 {
                highest + 1
            } else {
                highest
            };
        }
    }

    /// `0x706D62`.
    fn build_huffman(&mut self) {
        for plane in 0..2 {
            let mut weights = token_weights(&self.models.dccv[plane]);
            self.huffman_dc[plane] = Huffman::build(&mut weights);
        }
        for group in 0..2 {
            let mut weights = run_weights(&self.models.runv[group]);
            self.huffman_run[group] = Huffman::build(&mut weights);
        }
        for ct in 0..3 {
            for plane in 0..2 {
                for group in 0..6 {
                    let mut weights = token_weights(&self.models.ract[plane][ct][group]);
                    self.huffman_ract[ct * 12 + plane * 6 + group] = Huffman::build(&mut weights);
                }
            }
        }
    }

    fn map_index(&self, row: usize, col: usize) -> usize {
        (row + MAP_BORDER) * self.layout.map_cols + col + MAP_BORDER
    }

    /// `0x70DE83`: the first and second distinct nonzero vectors among the
    /// twelve neighbours that use `reference`.
    fn candidates(&self, at: usize, reference: u8) -> (Candidates, u8) {
        let mut found = Candidates {
            first: 12,
            ..Candidates::default()
        };
        let mut ctx = 1;
        for (index, offset) in self.neighbour_offsets.iter().enumerate() {
            let p = (at as isize + offset) as usize;
            let vector = self.vectors[p];
            if MODE_REFERENCE[usize::from(self.modes[p])] == reference && vector != (0, 0) {
                ctx = 2;
                found.nearest = vector;
                found.first = index;
                break;
            }
        }
        for offset in self.neighbour_offsets.iter().skip(found.first + 1) {
            let p = (at as isize + offset) as usize;
            let vector = self.vectors[p];
            if MODE_REFERENCE[usize::from(self.modes[p])] == reference
                && vector != found.nearest
                && vector != (0, 0)
            {
                ctx = 0;
                found.near = vector;
                break;
            }
        }
        (found, ctx)
    }

    /// `0x70DB59`.
    fn read_mode(&self, coder: &mut BoolCoder, ctx: usize) -> u8 {
        let last = usize::from(self.previous_mode);
        if coder.get(self.models.mode_same[ctx][last]) {
            return self.previous_mode;
        }
        let q = &self.models.mode_tree[ctx][last];
        if !coder.get(q[0]) {
            if !coder.get(q[1]) {
                u8::from(coder.get(q[3])) << 1
            } else {
                u8::from(coder.get(q[4])) + 3
            }
        } else if !coder.get(q[2]) {
            if coder.get(q[5]) {
                7
            } else {
                1
            }
        } else if !coder.get(q[6]) {
            u8::from(coder.get(q[7])) + 5
        } else {
            u8::from(coder.get(q[8])) + 8
        }
    }

    /// `0x70DC4C`: a vector read as a change to `predictor`.
    fn read_vector(&self, coder: &mut BoolCoder, predictor: (i16, i16)) -> (i16, i16) {
        let mut out = [0i16; 2];
        for (component, base) in [predictor.0, predictor.1].into_iter().enumerate() {
            let m = &self.models;
            let mut delta: i32 = if !coder.get(m.vector_dct[component]) {
                let p = &m.vector_pdv[component];
                if !coder.get(p[0]) {
                    if !coder.get(p[1]) {
                        i32::from(coder.get(p[2]))
                    } else {
                        i32::from(coder.get(p[3])) + 2
                    }
                } else if !coder.get(p[4]) {
                    i32::from(coder.get(p[5])) + 4
                } else {
                    i32::from(coder.get(p[6])) + 6
                }
            } else {
                let f = &m.vector_fdv[component];
                let mut v = i32::from(coder.get(f[0]))
                    + i32::from(coder.get(f[1])) * 2
                    + i32::from(coder.get(f[2])) * 4;
                v += i32::from(coder.get(f[7])) * 0x80;
                v += i32::from(coder.get(f[6])) * 0x40;
                v += i32::from(coder.get(f[5])) * 0x20;
                v += i32::from(coder.get(f[4])) * 0x10;
                if v & 0xF0 == 0 {
                    v + 8
                } else {
                    v + i32::from(coder.get(f[3])) * 8
                }
            };
            if delta != 0 && coder.get(m.vector_sig[component]) {
                delta = -delta;
            }
            out[component] = base.wrapping_add(delta as i16);
        }
        (out[0], out[1])
    }

    /// `0x70E69C` and `0x70E42E`: one macroblock's mode, vectors and
    /// tokens, into `out`.
    fn parse_macroblock(
        &mut self,
        coder: &mut BoolCoder,
        coefficients: &mut Coefficients,
        inter: bool,
        row: usize,
        col: usize,
        out: &mut Parsed,
    ) {
        let at = self.map_index(row, col);
        let mut mode = 1u8;
        let mut vectors = [(0i16, 0i16); 6];
        if inter {
            let (last, ctx) = self.candidates(at, 1);
            mode = self.read_mode(coder, usize::from(ctx));
            self.previous_mode = mode;
            self.modes[at] = mode;
            let vector = match mode {
                7 => {
                    let mut block_modes = [0u8; 4];
                    for block_mode in &mut block_modes {
                        let high = u8::from(coder.half());
                        let low = u8::from(coder.half());
                        *block_mode = [0, 2, 3, 4][usize::from(high * 2 + low)];
                    }
                    let (mut sum_x, mut sum_y) = (0i32, 0i32);
                    for (block, block_mode) in block_modes.into_iter().enumerate() {
                        let vector = match block_mode {
                            3 => last.nearest,
                            4 => last.near,
                            2 => {
                                let predictor = if last.first < 2 { last.nearest } else { (0, 0) };
                                self.read_vector(coder, predictor)
                            }
                            _ => (0, 0),
                        };
                        sum_x += i32::from(vector.0);
                        sum_y += i32::from(vector.1);
                        vectors[block] = vector;
                    }
                    let average = |sum: i32| ((sum + 1 + i32::from(sum >= 0)) >> 2) as i16;
                    let chroma = (average(sum_x), average(sum_y));
                    vectors[4] = chroma;
                    vectors[5] = chroma;
                    self.vectors[at] = vectors[3];
                    None
                }
                2 => {
                    let predictor = if last.first < 2 { last.nearest } else { (0, 0) };
                    Some(self.read_vector(coder, predictor))
                }
                3 => Some(last.nearest),
                4 => Some(last.near),
                6 | 8 | 9 => {
                    let (golden, _) = self.candidates(at, 2);
                    Some(match mode {
                        6 => {
                            let predictor = if golden.first < 2 {
                                golden.nearest
                            } else {
                                (0, 0)
                            };
                            self.read_vector(coder, predictor)
                        }
                        8 => golden.nearest,
                        _ => golden.near,
                    })
                }
                _ => Some((0, 0)),
            };
            if let Some(vector) = vector {
                vectors = [vector; 6];
                self.vectors[at] = vector;
            }
        }

        let mb = row * self.layout.mb_cols + col;
        out.modes[mb] = mode;
        out.vectors[mb] = vectors;
        let reference = MODE_REFERENCE[usize::from(mode)];
        for block in 0..6 {
            let plane = if block < 4 { 0 } else { block - 3 };
            let plane_type = usize::from(plane != 0);
            let mut coef = [0i16; 64];
            // The neighbours: above by block column, left by block row.
            let above_index = if block < 4 {
                col * 2 + (block & 1)
            } else {
                col
            };
            let left_index = if block < 4 { block >> 1 } else { block - 2 };
            let mut above = match plane {
                0 => self.above_y[above_index],
                1 => self.above_u[above_index],
                _ => self.above_v[above_index],
            };
            let mut left = self.left[left_index];
            let selector = match coefficients {
                Coefficients::Bool(c) => {
                    self.bool_block(c, &mut coef, plane_type, &mut above.coded, &mut left.coded)
                }
                Coefficients::Huffman(bits) => self.huffman_block(bits, &mut coef, plane_type),
            };
            // 0x70E92E: the DC prediction.
            let mut count = 0;
            let mut sum: u32 = 0;
            if left.reference == reference {
                sum = left.dc as i32 as u32;
                count = 1;
            }
            if above.reference == reference {
                sum = sum.wrapping_add(above.dc as i32 as u32);
                count += 1;
            }
            if count == 0 {
                sum = self.last_dc[plane][usize::from(reference)] as i32 as u32;
            }
            if count == 2 {
                sum = (((sum & 0xFFFF) >> 15).wrapping_add(sum) as i32 >> 1) as u32;
            }
            coef[0] = coef[0].wrapping_add(sum as i16);
            self.last_dc[plane][usize::from(reference)] = coef[0];
            above.dc = coef[0];
            above.reference = reference;
            left.dc = coef[0];
            left.reference = reference;
            match plane {
                0 => self.above_y[above_index] = above,
                1 => self.above_u[above_index] = above,
                _ => self.above_v[above_index] = above,
            }
            self.left[left_index] = left;

            // The transform here too, so the two halves weigh about the
            // same: a DC-only block keeps its one value.
            let (dc_q, ac_q) = if plane == 0 {
                (self.dequant[0], self.dequant[1])
            } else {
                (self.dequant[2], self.dequant[3])
            };
            let residual = &mut out.residuals[mb * 6 + block];
            if selector < 2 {
                residual[0] = ((i32::from(coef[0]) * dc_q + 15) >> 5) as i16;
            } else {
                inverse_transform(&coef, dc_q, ac_q, residual);
            }
            out.selectors[mb * 6 + block] = selector;
        }
    }

    /// `0x707319`: one block's tokens from the bool-coded partition.
    fn bool_block(
        &mut self,
        c: &mut BoolCoder,
        coef: &mut [i16; 64],
        plane: usize,
        above_coded: &mut u8,
        left_coded: &mut u8,
    ) -> u8 {
        let m = &self.models;
        let ctx = usize::from(*above_coded + *left_coded);
        let dcct = m.dcct[plane][ctx];
        let dccv = m.dccv[plane];
        let mut ct;
        if !c.get(dcct[0]) {
            *left_coded = 0;
            *above_coded = 0;
            ct = 0;
        } else {
            *left_coded = 1;
            *above_coded = 1;
            let (value, kind) = bool_value(
                c,
                [
                    dcct[2], dcct[3], dcct[4], dccv[5], dccv[6], dccv[7], dccv[8], dccv[9],
                    dccv[10],
                ],
            );
            coef[0] = value;
            ct = kind;
        }
        let mut index: u32 = 1;
        loop {
            let group = BOOL_GROUP[index as usize] as usize;
            let p = &m.ract[plane][ct][group];
            if (index < 2 || ct != 0) && !c.get(p[0]) {
                if !c.get(p[1]) {
                    index += 1;
                    break;
                }
                ct = 0;
                let q = &m.runv[usize::from(index > 5)];
                let run = if !c.get(q[0]) {
                    if !c.get(q[1]) {
                        1 + u32::from(c.get(q[2]))
                    } else {
                        3 + u32::from(c.get(q[3]))
                    }
                } else if !c.get(q[4]) {
                    if !c.get(q[5]) {
                        5 + u32::from(c.get(q[6]))
                    } else {
                        7 + u32::from(c.get(q[7]))
                    }
                } else {
                    let mut run = 9;
                    for bit in 0..6 {
                        run += u32::from(c.get(q[8 + bit])) << bit;
                    }
                    run
                };
                index += run;
            } else {
                let (value, kind) =
                    bool_value(c, [p[2], p[3], p[4], p[5], p[6], p[7], p[8], p[9], p[10]]);
                ct = kind;
                coef[usize::from(m.position[index as usize])] = value;
                index += 1;
            }
            if index >= 64 {
                break;
            }
        }
        if index > 64 {
            self.overlong_runs += 1;
        }
        m.selector[(index as usize - 1).min(63)]
    }

    /// `0x70E9B0`: one block's tokens from the Huffman partition.
    fn huffman_block(&mut self, bits: &mut BitReader, coef: &mut [i16; 64], plane: usize) -> u8 {
        let mut index = 1usize;
        let mut ct;
        if self.zero_runs[0][plane] < 1 {
            let token = self.huffman_dc[plane].read(bits);
            if token == 11 {
                return self.models.selector[0];
            }
            if token == 0 {
                self.zero_runs[0][plane] = zero_run(bits);
                ct = 0;
            } else {
                let (value, kind) = huffman_value(bits, token);
                coef[0] = value;
                ct = kind;
            }
        } else {
            self.zero_runs[0][plane] -= 1;
            ct = 0;
        }
        if self.zero_runs[1][plane] < 1 {
            loop {
                let tree = HUFFMAN_GROUP[index] as usize + (plane + ct * 2) * 6;
                let token = self.huffman_ract[tree].read(bits);
                if token == 0 {
                    let run = self.huffman_run[usize::from(index > 5)].read(bits);
                    index += if run < 8 {
                        run
                    } else {
                        8 + bits.read(6) as usize
                    };
                    ct = 0;
                } else if token == 11 {
                    if index == 1 {
                        self.zero_runs[1][plane] = zero_run(bits);
                    }
                    break;
                } else {
                    let (value, kind) = huffman_value(bits, token);
                    coef[usize::from(self.models.position[index])] = value;
                    ct = kind;
                }
                index += 1;
                if index >= 64 {
                    break;
                }
            }
        } else {
            self.zero_runs[1][plane] -= 1;
        }
        if index > 64 {
            self.overlong_runs += 1;
        }
        self.models.selector[(index - 1).min(63)]
    }
}

/// One frame's parse, what its reconstruction needs. The coefficients are
/// their own partition (`separated`), so a frame's parse never waits for the
/// pictures: a movie's thread can parse the next frame while the last is put
/// together on another core. The macroblocks' modes and vectors and each
/// block's residual.
#[derive(Default)]
pub struct Parsed {
    layout: Layout,
    inter: bool,
    golden_update: bool,
    /// Each macroblock's mode, raster order.
    modes: Vec<u8>,
    /// Each macroblock's six block vectors.
    vectors: Vec<[(i16, i16); 6]>,
    /// Six blocks a macroblock: each one's residual, dequantised and
    /// transformed (`0x71DA07`, `0x71E136`); a DC-only block's value first.
    residuals: Vec<[i16; 64]>,
    /// Each block's transform (`0x5FC`): under 2 the DC alone.
    selectors: Vec<u8>,
}

/// The entropy side: the header, the models, the modes and vectors, the
/// tokens and the DC prediction (`0x707CF8`, `0x7077B2`, `0x70E69C` up to
/// the transform).
pub struct Parser {
    layout: Layout,
    started: bool,
    version: u8,
    quantiser: Option<u8>,
    /// `<< 2` as `0x70394D`: luma DC, luma AC, chroma DC, chroma AC.
    dequant: [i32; 4],
    models: Models,
    huffman_dc: [Huffman; 2],
    huffman_run: [Huffman; 2],
    /// `[ct * 12 + plane * 6 + group]`.
    huffman_ract: Vec<Huffman>,
    /// `+0x6F0` and `+0x6F4`, with the three-macroblock border.
    modes: Vec<u8>,
    vectors: Vec<(i16, i16)>,
    neighbour_offsets: [isize; 12],
    above_y: Vec<Neighbour>,
    above_u: Vec<Neighbour>,
    above_v: Vec<Neighbour>,
    left: [Neighbour; 4],
    /// `+0x124`, `+0x12C`, `+0x134`: the last DC per plane and reference.
    last_dc: [[i16; 3]; 3],
    /// `+0x4524`: the zero-DC and zero-AC runs left, per plane type.
    zero_runs: [[i32; 2]; 2],
    previous_mode: u8,
    /// Bool-coded runs that ran past the block's end.
    pub overlong_runs: u64,
}

/// The pictures' side: the transform, the prediction and the frames
/// (`0x71DA07`, `0x70E1EE`, `0x702C9D`).
#[derive(Default)]
pub struct Reconstructor {
    layout: Layout,
    started: bool,
    /// The three frames and which is which.
    frames: [Frame; 3],
    current: usize,
    last: usize,
    golden: usize,
    /// Vectors that reached past a reference's border, clamped.
    pub far_vectors: u64,
}

/// The decoder: one movie's state, the parse and the reconstruction in
/// turn.
pub struct Decoder {
    pub parser: Parser,
    pub reconstructor: Reconstructor,
    parsed: Parsed,
}

impl Default for Decoder {
    fn default() -> Self {
        Self::new()
    }
}

impl Default for Parser {
    fn default() -> Self {
        Self::new()
    }
}

impl Decoder {
    pub fn new() -> Self {
        Self {
            parser: Parser::new(),
            reconstructor: Reconstructor::new(),
            parsed: Parsed::default(),
        }
    }

    /// Decodes one `MV0K`/`MV0F` payload (`0x702C9D`).
    pub fn decode(&mut self, payload: &[u8]) -> Result<(), Error> {
        self.parser.parse(payload, &mut self.parsed)?;
        self.reconstructor.reconstruct(&self.parsed);
        Ok(())
    }

    /// The last frame decoded.
    pub fn picture(&self) -> Option<Picture<'_>> {
        self.reconstructor.picture()
    }

    pub fn far_vectors(&self) -> u64 {
        self.reconstructor.far_vectors
    }

    pub fn overlong_runs(&self) -> u64 {
        self.parser.overlong_runs
    }
}

impl Reconstructor {
    pub fn new() -> Self {
        Self {
            current: 0,
            last: 1,
            golden: 2,
            ..Self::default()
        }
    }

    /// The last frame put together.
    pub fn picture(&self) -> Option<Picture<'_>> {
        if !self.started {
            return None;
        }
        let layout = self.layout;
        let frame = &self.frames[self.last];
        let y_origin = LUMA_BORDER * layout.y_stride + LUMA_BORDER;
        let uv_origin = CHROMA_BORDER * layout.uv_stride + CHROMA_BORDER;
        Some(Picture {
            width: layout.mb_cols * 16,
            height: layout.mb_rows * 16,
            y: &frame.y[y_origin..],
            y_stride: layout.y_stride,
            u: &frame.u[uv_origin..],
            v: &frame.v[uv_origin..],
            uv_stride: layout.uv_stride,
        })
    }

    /// One parsed frame put together: each macroblock, then the new frame
    /// is the last, its border replicated, and the golden copy
    /// (`0x702C9D`).
    pub fn reconstruct(&mut self, parsed: &Parsed) {
        if !self.started || parsed.layout != self.layout {
            let layout = parsed.layout;
            self.layout = layout;
            for frame in &mut self.frames {
                frame.y = vec![0; layout.y_stride * layout.y_rows];
                frame.u = vec![0; layout.uv_stride * layout.uv_rows];
                frame.v = vec![0; layout.uv_stride * layout.uv_rows];
            }
        }
        let mut current = std::mem::take(&mut self.frames[self.current]);
        for row in 0..self.layout.mb_rows {
            for col in 0..self.layout.mb_cols {
                self.macroblock(parsed, &mut current, row, col);
            }
        }
        self.frames[self.current] = current;
        self.started = true;

        core::mem::swap(&mut self.current, &mut self.last);
        let layout = self.layout;
        let last = &mut self.frames[self.last];
        extend_border(&mut last.y, layout.y_stride, layout.y_rows, LUMA_BORDER);
        extend_border(&mut last.u, layout.uv_stride, layout.uv_rows, CHROMA_BORDER);
        extend_border(&mut last.v, layout.uv_stride, layout.uv_rows, CHROMA_BORDER);
        if !parsed.inter || parsed.golden_update {
            let (source, target) = if self.last < self.golden {
                let (low, high) = self.frames.split_at_mut(self.golden);
                (&low[self.last], &mut high[0])
            } else {
                let (low, high) = self.frames.split_at_mut(self.last);
                (&high[0], &mut low[self.golden])
            };
            target.y.copy_from_slice(&source.y);
            target.u.copy_from_slice(&source.u);
            target.v.copy_from_slice(&source.v);
        }
    }

    /// `0x70E1EE` and the transforms: one macroblock's six blocks.
    fn macroblock(&mut self, parsed: &Parsed, current: &mut Frame, row: usize, col: usize) {
        let mb = row * self.layout.mb_cols + col;
        let mode = parsed.modes[mb];
        let vectors = parsed.vectors[mb];
        let reference = MODE_REFERENCE[usize::from(mode)];
        let layout = self.layout;
        for block in 0..6 {
            let plane = if block < 4 { 0 } else { block - 3 };
            let stored = &parsed.residuals[mb * 6 + block];
            let residual = if parsed.selectors[mb * 6 + block] < 2 {
                [stored[0]; 64]
            } else {
                *stored
            };

            // Where the block sits.
            let (stride, origin) = if plane == 0 {
                let x = col * 16 + (block & 1) * 8;
                let y = row * 16 + (block >> 1) * 8;
                (
                    layout.y_stride,
                    (y + LUMA_BORDER) * layout.y_stride + x + LUMA_BORDER,
                )
            } else {
                (
                    layout.uv_stride,
                    (row * 8 + CHROMA_BORDER) * layout.uv_stride + col * 8 + CHROMA_BORDER,
                )
            };
            let target = match plane {
                0 => &mut current.y,
                1 => &mut current.u,
                _ => &mut current.v,
            };
            // 0x70E1EE: the prediction (0x80 for an intra block), the
            // residual added and clamped as each row is written (0x71D296).
            let mut prediction = [0x80i16; 64];
            if mode != 1 {
                let source_frame = if reference == 2 {
                    &self.frames[self.golden]
                } else {
                    &self.frames[self.last]
                };
                let source = match plane {
                    0 => &source_frame.y,
                    1 => &source_frame.u,
                    _ => &source_frame.v,
                };
                if MC_BY_MODE[usize::from(mode)] == 0 {
                    for (y, out) in prediction.chunks_exact_mut(8).enumerate() {
                        let row = &source[origin + y * stride..][..8];
                        for (o, &p) in out.iter_mut().zip(row) {
                            *o = i16::from(p);
                        }
                    }
                } else {
                    let far = predict(
                        source,
                        stride,
                        origin,
                        vectors[block],
                        plane == 0,
                        &mut prediction,
                    );
                    self.far_vectors += u64::from(far);
                }
            }
            for (y, (p, r)) in prediction
                .chunks_exact(8)
                .zip(residual.chunks_exact(8))
                .enumerate()
            {
                let line = &mut target[origin + y * stride..][..8];
                for ((pixel, &p), &r) in line.iter_mut().zip(p).zip(r) {
                    *pixel = p.wrapping_add(r).clamp(0, 255) as u8;
                }
            }
        }
    }
}

/// `0x70F4EA`: a change to a mode statistic.
fn mode_delta(c: &mut BoolCoder) -> i32 {
    if !c.get(205) {
        return 0;
    }
    let sign = 1 - 2 * i32::from(c.half());
    if !c.get(171) {
        return sign << (3 - u32::from(c.get(83)));
    }
    if c.get(199) {
        return (c.bits(7) as i32 * sign) << 2;
    }
    if c.get(140) {
        return (sign * 3) << 2;
    }
    if c.get(125) {
        return sign * 16;
    }
    if !c.get(104) {
        return sign * 24;
    }
    (sign * 5) << 2
}

/// The value tree of `0x707319` from node 2 on: `p` the probabilities of
/// nodes 2 to 10. Returns the signed value and the next block context.
fn bool_value(c: &mut BoolCoder, p: [u8; 9]) -> (i16, usize) {
    let (magnitude, kind) = if !c.get(p[0]) {
        (1u16, 1)
    } else if !c.get(p[1]) {
        let value = if !c.get(p[2]) {
            2
        } else {
            3 + u16::from(c.get(p[3]))
        };
        (value, 2)
    } else {
        let category = if !c.get(p[4]) {
            5 + usize::from(c.get(p[5]))
        } else if !c.get(p[6]) {
            7 + usize::from(c.get(p[7]))
        } else {
            9 + usize::from(c.get(p[8]))
        };
        let (base, top, probabilities) = &CATEGORIES[category - 5];
        let mut value = *base;
        for bit in (0..=*top).rev() {
            value += u16::from(c.get(probabilities[usize::from(bit)])) << bit;
        }
        (value, 2)
    };
    let sign = i16::from(c.half());
    ((-sign ^ magnitude as i16).wrapping_add(sign), kind)
}

/// A Huffman token's value (`0x70E9B0`): its base, the extra bits, the sign.
fn huffman_value(bits: &mut BitReader, token: usize) -> (i16, usize) {
    let mut value = u32::from(TOKEN_BASE[token]);
    if token > 4 {
        value += bits.read(if token <= 9 { token as u32 - 4 } else { 11 });
    }
    let kind = 1 + usize::from(value > 1);
    let sign = bits.bit() as i16;
    ((-sign ^ value as i16).wrapping_add(sign), kind)
}

/// `0x70E9B0`'s zero-block run: how many following blocks skip this part.
fn zero_run(bits: &mut BitReader) -> i32 {
    let mut value = bits.read(2) as i32 + 1;
    if value == 3 {
        value = bits.read(2) as i32 + 3;
    } else if value == 4 {
        value = if bits.bit() == 0 {
            bits.read(2) as i32 + 7
        } else {
            bits.read(6) as i32 + 11
        };
    }
    value - 1
}

const C1: i32 = 0xFB15;
const C2: i32 = 0xEC83;
const C3: i32 = 0xD4DB;
const C4: i32 = 0xB505;
const C5: i32 = 0x8E3A;
const C6: i32 = 0x61F8;
const C7: i32 = 0x31F1;

#[inline]
fn m(value: i32, constant: i32) -> i32 {
    value.wrapping_mul(constant) >> 16
}

/// `0x71D618`, then `0x71DA07`: dequantise into raster order, the rows with
/// 16-bit results, the columns rounded `(x + 8) >> 4`.
fn inverse_transform(coef: &[i16; 64], dc_q: i32, ac_q: i32, out: &mut [i16; 64]) {
    let mut t = [0i32; 64];
    for (k, &value) in coef.iter().enumerate() {
        if value != 0 {
            let q = if k == 0 { dc_q } else { ac_q };
            t[usize::from(ZIGZAG[k])] = i32::from(value).wrapping_mul(q);
        }
    }
    for row in t.chunks_exact_mut(8) {
        if row.iter().all(|&v| v == 0) {
            continue;
        }
        let a = m(row[1], C1) + m(row[7], C7);
        let b = m(row[1], C7) - m(row[7], C1);
        let c = m(row[3], C3) + m(row[5], C5);
        let d = m(row[5], C3) - m(row[3], C5);
        let ad = m(a - c, C4);
        let bd = m(b - d, C4);
        let cd = a + c;
        let dd = b + d;
        let e = m(row[0] + row[4], C4);
        let f = m(row[0] - row[4], C4);
        let g = m(row[2], C2) + m(row[6], C6);
        let h = m(row[2], C6) - m(row[6], C2);
        let ed = e - g;
        let gd = e + g;
        let add = f + ad;
        let bdd = bd - h;
        let fd = f - ad;
        let hd = bd + h;
        let short = |v: i32| i32::from(v as i16);
        row[0] = short(gd + cd);
        row[7] = short(gd - cd);
        row[1] = short(add + hd);
        row[2] = short(add - hd);
        row[3] = short(ed + dd);
        row[4] = short(ed - dd);
        row[5] = short(fd + bdd);
        row[6] = short(fd - bdd);
    }
    for col in 0..8 {
        let r = |k: usize| t[k * 8 + col];
        if (0..8).all(|k| r(k) == 0) {
            for k in 0..8 {
                out[k * 8 + col] = 0;
            }
            continue;
        }
        let a = m(r(1), C1) + m(r(7), C7);
        let b = m(r(1), C7) - m(r(7), C1);
        let c = m(r(3), C3) + m(r(5), C5);
        let d = m(r(5), C3) - m(r(3), C5);
        let ad = m(a - c, C4);
        let bd = m(b - d, C4);
        let cd = a + c;
        let dd = b + d;
        let e = m(r(0) + r(4), C4) + 8;
        let f = m(r(0) - r(4), C4) + 8;
        let g = m(r(2), C2) + m(r(6), C6);
        let h = m(r(2), C6) - m(r(6), C2);
        let ed = e - g;
        let gd = e + g;
        let add = f + ad;
        let bdd = bd - h;
        let fd = f - ad;
        let hd = bd + h;
        out[col] = ((gd + cd) >> 4) as i16;
        out[56 + col] = ((gd - cd) >> 4) as i16;
        out[8 + col] = ((add + hd) >> 4) as i16;
        out[16 + col] = ((add - hd) >> 4) as i16;
        out[24 + col] = ((ed + dd) >> 4) as i16;
        out[32 + col] = ((ed - dd) >> 4) as i16;
        out[40 + col] = ((fd + bdd) >> 4) as i16;
        out[48 + col] = ((fd - bdd) >> 4) as i16;
    }
}

/// `0x70DF7C` and `0x7043D2`: an 8 x 8 prediction from `source` at `origin`
/// moved by `vector` (quarter pixels for luma, eighths for chroma). Returns
/// whether the vector reached past the plane and was clamped.
fn predict(
    source: &[u8],
    stride: usize,
    origin: usize,
    vector: (i16, i16),
    luma: bool,
    out: &mut [i16; 64],
) -> bool {
    let (mask, shift) = if luma { (3, 2) } else { (7, 3) };
    let (mx, my) = (i32::from(vector.0), i32::from(vector.1));
    let whole = |v: i32| (v + if v < 0 { mask } else { 0 }) >> shift;
    let (fx, fy) = (mx & mask, my & mask);
    let stride_i = stride as isize;
    let base = origin as isize + whole(my) as isize * stride_i + whole(mx) as isize;
    let mut second = 0isize;
    if fx != 0 {
        second += if mx > 0 { 1 } else { -1 };
    }
    if fy != 0 {
        second += if my > 0 { stride_i } else { -stride_i };
    }
    let (tx, ty) = if luma { (fx * 2, fy * 2) } else { (fx, fy) };
    let mut start = base.min(base + second);
    let distance = second.abs();
    if distance == stride_i - 1 {
        start -= 1;
    }
    // The span read: a ninth row or column only where a fraction filters.
    let last_row = if fy != 0 { 8 } else { 7 };
    let last_col = if fx != 0 { 8 } else { 7 };
    let highest = start + last_row * stride_i + last_col;
    let far = start < 0 || highest >= source.len() as isize;
    if !far {
        // On the plane: each row a slice, read without a test per pixel.
        let start = start as usize;
        if second == 0 {
            for (y, out) in out.chunks_exact_mut(8).enumerate() {
                let row = &source[start + y * stride..][..8];
                for (o, &p) in out.iter_mut().zip(row) {
                    *o = i16::from(p);
                }
            }
        } else if distance == 1 || distance == stride_i {
            let (t0, t1) = BILINEAR[if distance == 1 { tx } else { ty } as usize];
            let d = distance as usize;
            for (y, out) in out.chunks_exact_mut(8).enumerate() {
                let a = &source[start + y * stride..][..8];
                let b = &source[start + y * stride + d..][..8];
                for ((o, &p), &q) in out.iter_mut().zip(a).zip(b) {
                    *o = ((i32::from(p) * t0 + i32::from(q) * t1 + 0x40) >> 7) as i16;
                }
            }
        } else {
            let (x0, x1) = BILINEAR[tx as usize];
            let (y0, y1) = BILINEAR[ty as usize];
            let mut first = [0i32; 72];
            for (y, line) in first.chunks_exact_mut(8).enumerate() {
                let row = &source[start + y * stride..][..9];
                for (x, f) in line.iter_mut().enumerate() {
                    *f = (i32::from(row[x]) * x0 + i32::from(row[x + 1]) * x1 + 0x40) >> 7;
                }
            }
            for (y, out) in out.chunks_exact_mut(8).enumerate() {
                for (x, o) in out.iter_mut().enumerate() {
                    *o = ((first[y * 8 + x] * y0 + first[(y + 1) * 8 + x] * y1 + 0x40) >> 7) as i16;
                }
            }
        }
        return false;
    }
    let rows = (source.len() / stride) as isize;
    let pixel = |at: isize| -> i32 {
        if far {
            let r = at.div_euclid(stride_i).clamp(0, rows - 1);
            let c = at.rem_euclid(stride_i);
            i32::from(source[(r * stride_i + c) as usize])
        } else {
            i32::from(source[at as usize])
        }
    };
    if second == 0 {
        for y in 0..8 {
            for x in 0..8 {
                out[y * 8 + x] = pixel(start + y as isize * stride_i + x as isize) as i16;
            }
        }
    } else if distance == 1 || distance == stride_i {
        let (t0, t1) = BILINEAR[if distance == 1 { tx } else { ty } as usize];
        for y in 0..8 {
            for x in 0..8 {
                let at = start + y as isize * stride_i + x as isize;
                out[y * 8 + x] = ((pixel(at) * t0 + pixel(at + distance) * t1 + 0x40) >> 7) as i16;
            }
        }
    } else {
        let (x0, x1) = BILINEAR[tx as usize];
        let (y0, y1) = BILINEAR[ty as usize];
        let mut first = [0i32; 72];
        for y in 0..9 {
            for x in 0..8 {
                let at = start + y as isize * stride_i + x as isize;
                first[y * 8 + x] = (pixel(at) * x0 + pixel(at + 1) * x1 + 0x40) >> 7;
            }
        }
        for y in 0..8 {
            for x in 0..8 {
                out[y * 8 + x] =
                    ((first[y * 8 + x] * y0 + first[(y + 1) * 8 + x] * y1 + 0x40) >> 7) as i16;
            }
        }
    }
    far
}

/// `0x704D87`: the edge pixels out to the border, left and right, then the
/// first and last rows up and down.
fn extend_border(plane: &mut [u8], stride: usize, rows: usize, border: usize) {
    for y in border..rows - border {
        let line = &mut plane[y * stride..(y + 1) * stride];
        let left = line[border];
        let right = line[stride - border - 1];
        line[..border].fill(left);
        line[stride - border..].fill(right);
    }
    let (top, rest) = plane.split_at_mut(border * stride);
    let first = &rest[..stride];
    for line in top.chunks_exact_mut(stride) {
        line.copy_from_slice(first);
    }
    let bottom_start = (rows - border) * stride;
    let (body, bottom) = plane.split_at_mut(bottom_start);
    let last = &body[body.len() - stride..];
    for line in bottom.chunks_exact_mut(stride) {
        line.copy_from_slice(last);
    }
}

/// The raster position of each stored coefficient (`0x71D618`; the same
/// order is `0x7C5218`, the dequantiser's).
const ZIGZAG: [u8; 64] = [
    0, 1, 8, 16, 9, 2, 3, 10, 17, 24, 32, 25, 18, 11, 4, 5, 12, 19, 26, 33, 40, 48, 41, 34, 27, 20,
    13, 6, 7, 14, 21, 28, 35, 42, 49, 56, 57, 50, 43, 36, 29, 22, 15, 23, 30, 37, 44, 51, 58, 59,
    52, 45, 38, 31, 39, 46, 53, 60, 61, 54, 47, 55, 62, 63,
];

/// Luma AC dequantiser by quantiser index, the low word of each dword (`0x7C4618`).
const Y_AC_DEQUANT: [u16; 64] = [
    94, 92, 90, 88, 86, 82, 78, 74, 70, 66, 62, 58, 54, 53, 52, 51, 50, 49, 48, 47, 46, 45, 44, 43,
    42, 40, 39, 37, 36, 35, 34, 33, 32, 31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17,
    16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1,
];

/// Chroma AC dequantiser, the low word of each dword (`0x7C4718`).
const UV_AC_DEQUANT: [u16; 64] = [
    94, 92, 90, 88, 86, 82, 78, 74, 70, 66, 62, 58, 54, 53, 52, 51, 50, 49, 48, 47, 46, 45, 44, 43,
    42, 40, 39, 37, 36, 35, 34, 33, 32, 31, 30, 29, 28, 27, 26, 25, 24, 23, 22, 21, 20, 19, 18, 17,
    16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1,
];

/// Luma DC dequantiser (`0x7C4C18`).
const Y_DC_DEQUANT: [u16; 64] = [
    47, 47, 47, 47, 45, 43, 43, 43, 43, 43, 42, 41, 41, 40, 40, 40, 40, 35, 35, 35, 35, 33, 33, 33,
    33, 32, 32, 32, 27, 27, 26, 26, 25, 25, 24, 24, 23, 23, 19, 19, 19, 19, 18, 18, 17, 16, 16, 16,
    16, 16, 15, 11, 11, 11, 10, 10, 9, 8, 7, 5, 3, 3, 2, 2,
];

/// Chroma DC dequantiser (`0x7C4C98`).
const UV_DC_DEQUANT: [u16; 64] = [
    47, 47, 47, 47, 45, 43, 43, 43, 43, 43, 42, 41, 41, 40, 40, 40, 40, 35, 35, 35, 35, 33, 33, 33,
    33, 32, 32, 32, 27, 27, 26, 26, 25, 25, 24, 24, 23, 23, 19, 19, 19, 19, 18, 18, 17, 16, 16, 16,
    16, 16, 15, 11, 11, 11, 10, 10, 9, 8, 7, 5, 3, 3, 2, 2,
];

/// The progressive coefficient reorder a keyframe resets to (`0x7C5A30`).
const DEFAULT_REORDER: [u8; 64] = [
    0, 0, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 4, 4, 4, 5, 5, 5, 5, 6, 6, 7, 7, 7, 7, 7, 8, 8, 9, 9, 9,
    9, 9, 9, 10, 10, 11, 11, 11, 11, 11, 11, 12, 12, 12, 12, 12, 12, 13, 13, 13, 13, 13, 14, 14,
    14, 14, 15, 15, 15, 15, 15, 15,
];

/// The reference frame of each macroblock mode: 0 none (intra), 1 the last frame, 2 the golden frame (`0x7C5AB0`).
const MODE_REFERENCE: [u8; 10] = [1, 0, 1, 1, 1, 2, 2, 1, 2, 2];

/// The twelve neighbours searched for a vector, `(dy, dx)` in macroblocks
/// (`0x7C5528`).
const NEIGHBOURS: [(i32, i32); 12] = [
    (-1, 0),
    (0, -1),
    (-1, -1),
    (-1, 1),
    (-2, 0),
    (0, -2),
    (-1, -2),
    (-2, -1),
    (-2, 1),
    (-1, 2),
    (-2, -2),
    (-2, 2),
];

/// The value categories 5 to 10 (`0x7C5630 + 16 * category`): the base, the
/// highest extra bit and each bit's probability by its position.
const CATEGORIES: [(u16, u8, [u8; 11]); 6] = [
    (5, 0, [159, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (7, 1, [145, 165, 0, 0, 0, 0, 0, 0, 0, 0, 0]),
    (11, 2, [140, 148, 173, 0, 0, 0, 0, 0, 0, 0, 0]),
    (19, 3, [135, 140, 155, 176, 0, 0, 0, 0, 0, 0, 0]),
    (35, 4, [130, 134, 141, 157, 180, 0, 0, 0, 0, 0, 0]),
    (
        67,
        10,
        [129, 130, 133, 140, 153, 177, 196, 230, 243, 254, 254],
    ),
];

/// The coefficient group of each index, bool-coded frames (`0x7C56F0`).
const BOOL_GROUP: [i8; 64] = [
    -1, 0, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 4, 4, 4, 4, 4, 4, 4, 4, 4,
    4, 4, 4, 4, 4, 4, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5, 5,
    5,
];

/// The value of each Huffman token before its extra bits (`0x7C58F8`).
const TOKEN_BASE: [u16; 12] = [0, 1, 2, 3, 4, 5, 7, 11, 19, 35, 67, 0];

/// The coefficient group of each index, Huffman frames (`0x7C5928`).
const HUFFMAN_GROUP: [i8; 64] = [
    -1, 0, 1, 1, 1, 2, 2, 2, 2, 2, 2, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3, 3,
    3,
];

/// The update probabilities of the DC models, `[plane][node]` (`0x7C5FC0`).
const DCCV_UPDATE: [u8; 22] = [
    146, 255, 181, 207, 232, 243, 238, 251, 244, 250, 249, 179, 255, 214, 240, 250, 255, 244, 255,
    255, 255, 255,
];

/// The update probability of each reorder entry (`0x7C5FD8`).
const REORDER_UPDATE: [u8; 64] = [
    255, 132, 132, 159, 153, 151, 161, 170, 164, 162, 136, 110, 103, 114, 129, 118, 124, 125, 132,
    136, 114, 110, 142, 135, 134, 123, 143, 126, 153, 183, 166, 161, 171, 180, 179, 164, 203, 218,
    225, 217, 215, 206, 203, 217, 229, 241, 248, 243, 253, 255, 253, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255,
];

/// The update probabilities of the run models, `[group][node]` (`0x7C6018`).
const RUNV_UPDATE: [u8; 28] = [
    219, 246, 238, 249, 232, 239, 249, 255, 248, 253, 239, 244, 241, 248, 198, 232, 251, 253, 219,
    241, 253, 255, 248, 249, 244, 238, 251, 255,
];

/// The run models a keyframe resets to (`0x7C6034`).
const RUNV_DEFAULT: [u8; 28] = [
    198, 197, 196, 146, 198, 204, 169, 142, 130, 136, 149, 149, 191, 249, 135, 201, 181, 154, 98,
    117, 132, 126, 146, 169, 184, 240, 246, 254,
];

/// The update probabilities of the AC models, `[ct][plane][group][node]` (`0x7C6050`).
const RACT_UPDATE: [u8; 396] = [
    227, 246, 230, 247, 244, 255, 255, 255, 255, 255, 255, 255, 255, 209, 231, 231, 249, 249, 253,
    255, 255, 255, 255, 255, 225, 242, 241, 251, 253, 255, 255, 255, 255, 255, 255, 241, 253, 252,
    255, 255, 255, 255, 255, 255, 255, 255, 248, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 240, 255, 248, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 240, 253, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 206,
    203, 227, 239, 247, 255, 253, 255, 255, 255, 255, 207, 199, 220, 236, 243, 252, 252, 255, 255,
    255, 255, 212, 219, 230, 243, 244, 253, 252, 255, 255, 255, 255, 236, 237, 247, 252, 253, 255,
    255, 255, 255, 255, 255, 240, 240, 248, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 230, 233, 249, 255, 255, 255, 255, 255, 255, 255, 255,
    238, 238, 250, 255, 255, 255, 255, 255, 255, 255, 255, 248, 251, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 225, 239,
    227, 231, 244, 253, 243, 255, 255, 253, 255, 232, 234, 224, 228, 242, 249, 242, 252, 251, 251,
    255, 235, 249, 238, 240, 251, 255, 249, 255, 253, 253, 255, 249, 253, 251, 250, 255, 255, 255,
    255, 255, 255, 255, 251, 250, 249, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 243, 244, 250, 250, 255, 255, 255, 255, 255, 255, 255, 249,
    248, 250, 253, 255, 255, 255, 255, 255, 255, 255, 253, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
    255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255, 255,
];

/// The DC context models from the DC models, `[node][ctx][2]` (`0x7C61E0`).
const DCCV_LINEAR: [i32; 30] = [
    122, 133, 133, 51, 142, -16, 0, 1, 0, 1, 0, 1, 78, 171, 169, 71, 221, -30, 139, 117, 214, 44,
    246, -3, 168, 79, 210, 38, 203, 17,
];

/// The vector models' update probabilities, `[component][dct, sig, pdv 7, fdv 8]` (`0x7C6258`).
const VECTOR_UPDATE: [u8; 34] = [
    237, 246, 253, 253, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 250, 250, 252, 231, 243,
    245, 253, 254, 254, 254, 254, 254, 254, 254, 254, 254, 254, 251, 251, 254,
];

/// The short-vector models a keyframe resets to (`0x7C627C`).
const PDV_DEFAULT: [u8; 14] = [
    225, 146, 172, 147, 214, 39, 156, 204, 170, 119, 235, 140, 230, 228,
];

/// The long-vector models a keyframe resets to (`0x7C628C`).
const FDV_DEFAULT: [u8; 16] = [
    247, 210, 135, 68, 138, 220, 239, 246, 244, 184, 201, 44, 173, 221, 239, 253,
];

/// The long-or-short probabilities a keyframe resets to (`0x7C629C`).
const VECTOR_DCT_DEFAULT: [u8; 2] = [162, 164];

/// The sign probabilities a keyframe resets to (`0x7C62A0`).
const VECTOR_SIG_DEFAULT: [u8; 2] = [128, 128];

/// The sixteen preset mode statistics of each context, `[ctx][preset][mode][2]` (`0x7C62A8`).
const MODE_STATS_PRESET: [u8; 960] = [
    9, 15, 32, 25, 7, 19, 9, 21, 1, 12, 14, 12, 3, 18, 14, 23, 3, 10, 0, 4, 48, 39, 1, 2, 11, 27,
    29, 44, 7, 27, 1, 4, 0, 3, 1, 6, 1, 2, 0, 0, 21, 32, 1, 2, 4, 10, 32, 43, 6, 23, 2, 3, 1, 19,
    1, 6, 12, 21, 0, 7, 69, 83, 0, 0, 0, 2, 10, 29, 3, 12, 0, 1, 0, 3, 0, 3, 2, 2, 0, 0, 11, 20, 1,
    4, 18, 36, 43, 48, 13, 35, 0, 2, 0, 5, 3, 12, 1, 2, 0, 0, 70, 44, 0, 1, 2, 10, 37, 46, 8, 26,
    0, 2, 0, 2, 0, 2, 0, 1, 0, 0, 8, 15, 0, 1, 8, 21, 74, 53, 22, 42, 0, 1, 0, 2, 0, 3, 1, 2, 0, 0,
    141, 42, 0, 0, 1, 4, 11, 24, 1, 11, 0, 1, 0, 1, 0, 2, 0, 0, 0, 0, 8, 19, 4, 10, 24, 45, 21, 37,
    9, 29, 0, 3, 1, 7, 11, 25, 0, 2, 0, 1, 46, 42, 0, 1, 2, 10, 54, 51, 10, 30, 0, 2, 0, 2, 0, 1,
    0, 1, 0, 0, 28, 32, 0, 0, 3, 10, 75, 51, 14, 33, 0, 1, 0, 2, 0, 1, 1, 2, 0, 0, 100, 46, 0, 1,
    3, 9, 21, 37, 5, 20, 0, 1, 0, 2, 1, 2, 0, 1, 0, 0, 27, 29, 0, 1, 9, 25, 53, 51, 12, 34, 0, 1,
    0, 3, 1, 5, 0, 2, 0, 0, 80, 38, 0, 0, 1, 4, 69, 33, 5, 16, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 16,
    20, 0, 0, 2, 8, 104, 49, 15, 33, 0, 1, 0, 1, 0, 1, 1, 1, 0, 0, 194, 16, 0, 0, 1, 1, 1, 9, 1, 3,
    0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 41, 22, 1, 0, 1, 31, 0, 0, 0, 0, 0, 1, 1, 7, 0, 1, 98, 25, 4, 10,
    123, 37, 6, 4, 1, 27, 0, 0, 0, 0, 5, 8, 1, 7, 0, 1, 12, 10, 0, 2, 26, 14, 14, 12, 0, 24, 0, 0,
    0, 0, 55, 17, 1, 9, 0, 36, 5, 7, 1, 3, 209, 5, 0, 0, 0, 27, 0, 0, 0, 0, 0, 1, 0, 1, 0, 1, 0, 0,
    0, 0, 2, 5, 4, 5, 0, 121, 0, 0, 0, 0, 0, 3, 2, 4, 1, 4, 2, 2, 0, 1, 175, 5, 0, 1, 0, 48, 0, 0,
    0, 0, 0, 2, 0, 1, 0, 2, 0, 1, 0, 0, 83, 5, 2, 3, 0, 102, 0, 0, 0, 0, 1, 3, 0, 2, 0, 1, 0, 0, 0,
    0, 233, 6, 0, 0, 0, 8, 0, 0, 0, 0, 0, 1, 0, 1, 0, 0, 0, 1, 0, 0, 34, 16, 112, 21, 1, 28, 0, 0,
    0, 0, 6, 8, 1, 7, 0, 3, 2, 5, 0, 2, 159, 35, 2, 2, 0, 25, 0, 0, 0, 0, 3, 6, 0, 5, 0, 1, 4, 4,
    0, 1, 75, 39, 5, 7, 2, 48, 0, 0, 0, 0, 3, 11, 2, 16, 1, 4, 7, 10, 0, 2, 212, 21, 0, 1, 0, 9, 0,
    0, 0, 0, 1, 2, 0, 2, 0, 0, 2, 2, 0, 0, 4, 2, 0, 0, 0, 172, 0, 0, 0, 0, 0, 1, 0, 2, 0, 0, 2, 0,
    0, 0, 187, 22, 1, 1, 0, 17, 0, 0, 0, 0, 3, 6, 0, 4, 0, 1, 4, 4, 0, 1, 133, 6, 1, 2, 1, 70, 0,
    0, 0, 0, 0, 2, 0, 4, 0, 3, 1, 1, 0, 0, 251, 1, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
    0, 0, 2, 3, 2, 3, 0, 2, 0, 2, 0, 0, 11, 4, 1, 4, 0, 2, 3, 2, 0, 4, 49, 46, 3, 4, 7, 31, 42, 41,
    0, 0, 2, 6, 1, 7, 1, 4, 2, 4, 0, 1, 26, 25, 1, 1, 2, 10, 67, 39, 0, 0, 1, 1, 0, 14, 0, 2, 31,
    26, 1, 6, 103, 46, 1, 2, 2, 10, 33, 42, 0, 0, 1, 4, 0, 3, 0, 1, 1, 3, 0, 0, 14, 31, 9, 13, 14,
    54, 22, 29, 0, 0, 2, 6, 4, 18, 6, 13, 1, 5, 0, 1, 85, 39, 0, 0, 1, 9, 69, 40, 0, 0, 0, 1, 0, 3,
    0, 1, 2, 3, 0, 0, 31, 28, 0, 0, 3, 14, 130, 34, 0, 0, 0, 1, 0, 3, 0, 1, 3, 3, 0, 1, 171, 25, 0,
    0, 1, 5, 25, 21, 0, 0, 0, 1, 0, 1, 0, 0, 0, 0, 0, 0, 17, 21, 68, 29, 6, 15, 13, 22, 0, 0, 6,
    12, 3, 14, 4, 10, 1, 7, 0, 3, 51, 39, 0, 1, 2, 12, 91, 44, 0, 0, 0, 2, 0, 3, 0, 1, 2, 3, 0, 1,
    81, 25, 0, 0, 2, 9, 106, 26, 0, 0, 0, 1, 0, 1, 0, 1, 1, 1, 0, 0, 140, 37, 0, 1, 1, 8, 24, 33,
    0, 0, 1, 2, 0, 2, 0, 1, 1, 2, 0, 0, 14, 23, 1, 3, 11, 53, 90, 31, 0, 0, 0, 3, 1, 5, 2, 6, 1, 2,
    0, 0, 123, 29, 0, 0, 1, 7, 57, 30, 0, 0, 0, 1, 0, 1, 0, 1, 0, 1, 0, 0, 13, 14, 0, 0, 4, 20,
    175, 20, 0, 0, 0, 1, 0, 1, 0, 1, 1, 1, 0, 0, 202, 23, 0, 0, 1, 3, 2, 9, 0, 0, 0, 1, 0, 1, 0, 1,
    0, 0, 0, 0,
];

/// The mode statistics a keyframe resets to, `[ctx][A 10, B 10]` (`0x7C6668`).
const MODE_STATS_DEFAULT: [u8; 60] = [
    42, 2, 7, 42, 22, 3, 2, 5, 1, 0, 69, 1, 1, 44, 6, 1, 0, 1, 0, 0, 8, 1, 8, 0, 0, 2, 1, 0, 1, 0,
    229, 1, 0, 0, 0, 1, 0, 0, 1, 0, 35, 1, 6, 34, 0, 2, 1, 1, 1, 0, 122, 1, 1, 46, 0, 1, 0, 0, 1,
    0,
];

/// Whether a mode predicts through a vector (`0x816660, `.data``).
const MC_BY_MODE: [u8; 10] = [0, 0, 1, 1, 1, 0, 1, 1, 1, 1];

/// The bilinear taps by eighth of a pixel (`0x816708`, `.data`).
const BILINEAR: [(i32, i32); 8] = [
    (128, 0),
    (112, 16),
    (96, 32),
    (80, 48),
    (64, 64),
    (48, 80),
    (32, 96),
    (16, 112),
];

/// A CRC-32 over a picture's visible planes, Y then U then V, row by row:
/// the decoder's output pinned in tests.
pub fn picture_crc(picture: &Picture) -> u32 {
    let mut bytes = Vec::with_capacity(picture.width * picture.height * 3 / 2);
    for y in 0..picture.height {
        bytes.extend_from_slice(&picture.y[y * picture.y_stride..][..picture.width]);
    }
    for plane in [picture.u, picture.v] {
        for y in 0..picture.height / 2 {
            bytes.extend_from_slice(&plane[y * picture.uv_stride..][..picture.width / 2]);
        }
    }
    crate::crc32::checksum(&bytes)
}

/// The video payloads of an EA movie, in order: each `MV0K` or `MV0F`
/// chunk's bytes after its eight-byte prefix (`0x465600`: a four-byte tag and
/// a little-endian size, its low 24 bits, the prefix included).
pub fn video_payloads(file: &[u8]) -> Vec<(bool, &[u8])> {
    let mut out = Vec::new();
    let mut at = 0usize;
    while at + 8 <= file.len() {
        let tag = &file[at..at + 4];
        let size = (u32::from_le_bytes([file[at + 4], file[at + 5], file[at + 6], file[at + 7]])
            & 0x00FF_FFFF) as usize;
        if size < 8 || at + size > file.len() {
            break;
        }
        if tag == b"MV0K" || tag == b"MV0F" {
            out.push((tag == b"MV0K", &file[at + 8..at + size]));
        }
        at += size;
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const MOVIES: &str = "../nfsu2/MOVIES";

    fn decode_all(name: &str) -> Option<(usize, Decoder)> {
        let file = std::fs::read(format!("{MOVIES}/{name}")).ok()?;
        let payloads = video_payloads(&file);
        let mut decoder = Decoder::new();
        for (_, payload) in &payloads {
            decoder.decode(payload).expect("frame");
        }
        assert_eq!(decoder.far_vectors(), 0, "{name}");
        assert_eq!(decoder.overlong_runs(), 0, "{name}");
        Some((payloads.len(), decoder))
    }

    /// Whole movies decode, every frame, no vector past a border and no run
    /// past a block, to the last frame's pinned CRC. Scene16 is Huffman-coded
    /// (359 of its 415 frames); `THX_logo` and `blank` mostly bool-coded. The
    /// CRCs are this decoder's, the frames checked by eye (the opening's
    /// frame 119, the last before a keyframe, shows no drift).
    #[test]
    fn whole_movies_decode_to_their_pinned_frames() {
        for (name, frames, size, crc) in [
            ("Scene16.vp6", 415, (512, 512), 0x7202_0BA3),
            ("THX_logo.vp6.bak", 150, (512, 256), 0xDD7C_28C2),
            ("blank.vp6", 25, (640, 480), 0x509D_F05F),
        ] {
            let Some((count, decoder)) = decode_all(name) else {
                return;
            };
            assert_eq!(count, frames, "{name}");
            let picture = decoder.picture().expect("picture");
            assert_eq!((picture.width, picture.height), size, "{name}");
            assert_eq!(picture_crc(&picture), crc, "{name}");
        }
    }

    /// A predicted frame first is refused, not guessed.
    #[test]
    fn a_predicted_frame_before_a_keyframe_is_refused() {
        let mut decoder = Decoder::new();
        assert_eq!(
            decoder.decode(&[0x80, 0, 0, 0, 0, 0, 0, 0]),
            Err(Error::NoKeyframe)
        );
        assert!(decoder.picture().is_none());
    }
}
