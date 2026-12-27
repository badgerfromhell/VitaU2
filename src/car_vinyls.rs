//! Vinyls and the car's skin (item 73, `tools/research-vinyls/`): the
//! block formats a pack's textures are stored in, a car's vinyl pack, and
//! the skin composed as `SPEED2.EXE` composes it.
//!
//! **The blocks** (`0x574670`'s dispatch): `HUFF` v1, EA's Huffman code with
//! runs and two delta passes (`0x573840`, followed decision for decision:
//! `huff.py`); `JDLZ` v2 (`0x573700`); `RAWW` v1, stored (`0x5744F0`); and
//! `COMP` v1 (`0x574530`). Every block opens with its magic, a version byte
//! at `+4` and the unpacked size at `+8`.
//!
//! **A pack** (`CARS/<CAR>/VINYLS.BIN`, and `CARS/TEXTURES.BIN` in the same
//! layout): the chunk `0x33310003` lists each texture as its name's hash, the
//! block's offset in the file, its packed and unpacked sizes. An unpacked
//! block is the image, every level, then the palette, then the texture's
//! `0x7C`-byte record at its end less `0x9C` and the platform's `0x20` at its
//! end (`0x494C10`); the vinyls are 512 x 512 8-bit paletted (`0x29`) and the
//! skin templates `DUMMY_SKIN1..6` 32-bit (`0x15`), expanded to A8R8G8B8
//! words (`0x5CE170`).
//!
//! **The skin** (`0x611F10`, `skin.py`): the base paint everywhere, each
//! vinyl layer over it through its `_MASK` (the mask's green byte: 128 and
//! over replaces, less blends by `m/128`), a `REMAP` vinyl's red, green and
//! blue weighing the layer's three colours (`0x611B00`, the largest alpha),
//! and last the seven component swatches the template marks. The mixes are
//! the executable's to the bit: products rounded to single precision, as the
//! x87 runs once Direct3D 9 has set it to 24 bits, and truncated.

// ---------------------------------------------------------------------------
// The block formats
// ---------------------------------------------------------------------------

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?))
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?))
}

/// An MSB-first bit reader, zeros past the end: the executable refills 16
/// bits at a time and may look up to two bytes past the stream's last bit.
struct Bits<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn peek32(&self) -> u32 {
        let first = self.pos >> 3;
        let mut window = 0u64;
        for k in 0..5 {
            window = (window << 8) | u64::from(*self.bytes.get(first + k).unwrap_or(&0));
        }
        ((window >> (8 - (self.pos & 7))) & 0xFFFF_FFFF) as u32
    }

    fn get(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let value = self.peek32() >> (32 - n);
        self.pos += n as usize;
        value
    }
}

/// The variable-length number `0x573840` reads four times over.
fn getnum(bits: &mut Bits) -> Option<u64> {
    let window = bits.peek32();
    if window & 0x8000_0000 != 0 {
        return Some(u64::from(bits.get(3)) - 4);
    }
    let n = if window & 0xFFFF_0000 != 0 {
        let zeros = window.leading_zeros();
        bits.pos += zeros as usize + 1;
        2 + zeros
    } else {
        let mut n = 2u32;
        loop {
            n += 1;
            if bits.get(1) != 0 {
                break;
            }
            if n > 40 {
                return None;
            }
        }
        n
    };
    let value = if n <= 16 {
        u64::from(bits.get(n))
    } else {
        let high = u64::from(bits.get(n - 16));
        let low = u64::from(bits.get(16));
        (high << 16) | low
    };
    Some(value + (1u64 << n) - 4)
}

/// One EA Huffman stream from byte `start` of `stream` (`0x573840`).
fn huff_decode(stream: &[u8], start: usize) -> Option<Vec<u8>> {
    let mut bits = Bits {
        bytes: stream,
        pos: start * 8,
    };
    let mut kind = bits.get(16);
    let high = if kind & 0x8000 != 0 {
        if kind & 0x100 != 0 {
            bits.get(16);
            bits.get(16);
        }
        bits.get(16)
    } else {
        if kind & 0x100 != 0 {
            bits.get(8);
            bits.get(16);
        }
        bits.get(8)
    };
    kind &= !0x100;
    let low = bits.get(16);
    let size = ((high as usize) << 16) | low as usize;
    let clue = bits.get(8) as u8;

    // The code lengths.
    let mut counts = [0u64; 41];
    let mut delta = [0i64; 41];
    let mut compare = [0u64; 41];
    let mut base = 0u64;
    let mut characters = 0u64;
    let mut n = 1usize;
    loop {
        if n > 39 {
            return None;
        }
        base <<= 1;
        delta[n] = base as i64 - characters as i64;
        let count = getnum(&mut bits)?;
        counts[n] = count;
        base += count;
        characters += count;
        let cmp = if count != 0 {
            (base << (16 - n.min(16))) & 0xFFFF
        } else {
            0
        };
        compare[n] = cmp;
        n += 1;
        if count != 0 && cmp == 0 {
            break;
        }
    }
    let max_bits = n - 1;
    compare[max_bits] = 0xFFFF_FFFF;
    if characters > 256 {
        return None;
    }
    let characters = characters as usize;

    // The characters, delta-coded over the unused ones.
    let mut used = [false; 256];
    let mut code_table = [0u8; 256];
    let mut ch = 0xFFu8;
    for slot in code_table.iter_mut().take(characters) {
        let mut leap = getnum(&mut bits)? + 1;
        let mut guard = 0usize;
        loop {
            ch = ch.wrapping_add(1);
            if !used[usize::from(ch)] {
                leap -= 1;
            }
            if leap == 0 {
                break;
            }
            guard += 1;
            if guard > 512 {
                return None;
            }
        }
        used[usize::from(ch)] = true;
        *slot = ch;
    }

    // The 8-bit quick tables.
    let mut quick_len = [0x40u8; 256];
    let mut quick_code = [0u8; 256];
    let mut clue_len = 0usize;
    let mut k = 0usize;
    let mut at = 0usize;
    let mut bits_n = 1usize;
    while bits_n <= max_bits && bits_n <= 8 {
        let span = 1usize << (8 - bits_n);
        for _ in 0..counts[bits_n] {
            let c = *code_table.get(k)?;
            k += 1;
            let mut length = bits_n as u8;
            if c == clue {
                clue_len = bits_n;
                length = 0x60;
            }
            for j in at..at + span {
                *quick_len.get_mut(j)? = length;
                *quick_code.get_mut(j)? = c;
            }
            at += span;
        }
        bits_n += 1;
    }

    // The decode.
    let mut out = Vec::with_capacity(size);
    let mut pos = bits.pos;
    let limit = size + 0x10000;
    let end = (stream.len() + 8) * 8;
    loop {
        if out.len() > limit || pos > end {
            return None;
        }
        let window = Bits { bytes: stream, pos }.peek32();
        let top = (window >> 24) as usize;
        let length = quick_len[top];
        if length <= 8 {
            out.push(quick_code[top]);
            pos += usize::from(length);
            continue;
        }
        let n_bits = if length == 0x60 {
            clue_len
        } else {
            let top16 = u64::from(window >> 16);
            let mut n_bits = 8usize;
            loop {
                n_bits += 1;
                if n_bits > max_bits.max(9) || top16 < compare[n_bits] {
                    break;
                }
            }
            n_bits
        };
        if n_bits == 0 || n_bits > 32 {
            return None;
        }
        let code = i64::from(window >> (32 - n_bits));
        let index = code - delta[n_bits];
        if index < 0 || index as usize >= characters {
            return None;
        }
        let c = code_table[index as usize];
        pos += n_bits;
        if c != clue {
            out.push(c);
            continue;
        }
        bits.pos = pos;
        let run = getnum(&mut bits)? as usize;
        if run != 0 {
            let last = *out.last()?;
            if out.len() + run > limit {
                return None;
            }
            out.resize(out.len() + run, last);
            pos = bits.pos;
            continue;
        }
        if bits.get(1) != 0 {
            break;
        }
        out.push(bits.get(8) as u8);
        pos = bits.pos;
    }

    // The delta passes.
    match kind {
        0x32FB | 0xB2FB => {
            let mut sum = 0u8;
            for byte in out.iter_mut().take(size) {
                sum = sum.wrapping_add(*byte);
                *byte = sum;
            }
        }
        0x34FB | 0xB4FB => {
            let (mut a, mut sum) = (0u32, 0u8);
            for byte in out.iter_mut().take(size) {
                a = a.wrapping_add(u32::from(*byte));
                sum = sum.wrapping_add(a as u8);
                *byte = sum;
            }
        }
        _ => {}
    }
    Some(out)
}

/// A `HUFF` v1 block (`0x5744C0`): the stream after 16 bytes, its size at `+8`.
fn huff(block: &[u8]) -> Option<Vec<u8>> {
    let size = u32_at(block, 8)? as usize;
    let stream_len = u32_at(block, 0xC)? as usize;
    let stream = block.get(..0x10 + stream_len)?;
    let out = huff_decode(stream, 0x10)?;
    (out.len() == size).then_some(out)
}

/// A `JDLZ` v2 block (`0x573700`).
fn jdlz(block: &[u8]) -> Option<Vec<u8>> {
    let size = u32_at(block, 8)? as usize;
    let whole = u32_at(block, 0xC)? as usize;
    let mut out = vec![0u8; size + 0x1000];
    let mut dst = 0usize;
    let mut src = 0x12usize;
    let mut f1 = u32::from(*block.get(0x10)?) | 0x100;
    let mut f2 = u32::from(*block.get(0x11)?) | 0x100;
    let mut left = whole.checked_sub(0x12)?;
    while left != 0 {
        if f1 & 1 == 0 {
            if dst < size {
                out[dst] = *block.get(src)?;
                dst += 1;
                src += 1;
            }
            left = left.checked_sub(1)?;
        } else {
            let b0 = usize::from(*block.get(src)?);
            let b1 = usize::from(*block.get(src + 1)?);
            let (count, dist) = if f2 & 1 == 0 {
                ((b0 & 0x1F) + 3, (((b0 & 0xE0) << 3) | b1) + 0x11)
            } else {
                ((((b0 & 0xF0) << 4) | b1) + 3, (b0 & 0x0F) + 1)
            };
            if dist > dst || dst + count > out.len() {
                return None;
            }
            for i in 0..count {
                out[dst + i] = out[dst + i - dist];
            }
            f2 >>= 1;
            src += 2;
            left = left.checked_sub(2)?;
            dst += count;
        }
        f1 >>= 1;
        if f1 == 1 {
            f1 = u32::from(*block.get(src)?) | 0x100;
            src += 1;
            left = left.checked_sub(1)?;
        }
        if f2 == 1 {
            f2 = u32::from(*block.get(src)?) | 0x100;
            src += 1;
            left = left.checked_sub(1)?;
        }
    }
    out.truncate(size);
    Some(out)
}

/// A `COMP` v1 block (`0x574530`).
fn comp(block: &[u8]) -> Option<Vec<u8>> {
    let whole = u32_at(block, 0xC)? as usize;
    if u16_at(block, 6)? == 1 {
        return block.get(0x10..whole).map(<[u8]>::to_vec);
    }
    let mut out = Vec::new();
    let mut src = 0x10usize;
    let mut flags = 1u32;
    while src != whole {
        if src > whole {
            return None;
        }
        if flags == 1 {
            flags = u32::from(*block.get(src)?) | 0x10000 | (u32::from(*block.get(src + 1)?) << 8);
            src += 2;
        }
        let items = if src + 0x20 > whole { 1 } else { 16 };
        for _ in 0..items {
            if flags & 1 == 0 {
                out.push(*block.get(src)?);
                src += 1;
            } else {
                let b = usize::from(*block.get(src)?);
                let back = ((b & 0xF0) << 4) | usize::from(*block.get(src + 1)?);
                src += 2;
                let from = out.len().checked_sub(back)?;
                for i in 0..3 + (b & 0xF) {
                    let byte = *out.get(from + i)?;
                    out.push(byte);
                }
            }
            flags >>= 1;
        }
    }
    Some(out)
}

/// A block unpacked by its magic (`0x574670`), `None` for another or a
/// broken one.
pub fn unpack(block: &[u8]) -> Option<Vec<u8>> {
    match (block.get(..4)?, *block.get(4)?) {
        (b"HUFF", 1) => huff(block),
        (b"JDLZ", 2) => jdlz(block),
        (b"RAWW", 1) => {
            let size = u32_at(block, 8)? as usize;
            block.get(0x10..0x10 + size).map(<[u8]>::to_vec)
        }
        (b"COMP", 1) => comp(block),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// The pack and its textures
// ---------------------------------------------------------------------------

/// A texture of a pack: its hash, its block's place and sizes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Entry {
    pub hash: u32,
    pub offset: usize,
    pub packed: usize,
    pub unpacked: usize,
}

/// A pack of compressed textures, read whole.
pub struct Pack {
    bytes: Vec<u8>,
    pub entries: Vec<Entry>,
}

/// The entry table (`0x33310003`), 24 bytes each, out of the pack's head:
/// the chunks before the data, which may be cut short past the table.
fn entry_table(bytes: &[u8]) -> Option<Vec<Entry>> {
    fn find(bytes: &[u8], start: usize, end: usize, depth: u32) -> Option<(usize, usize)> {
        if depth > 6 {
            return None;
        }
        let mut at = start;
        while at + 8 <= end {
            let id = u32_at(bytes, at)?;
            let size = u32_at(bytes, at + 4)? as usize;
            if id == 0x3331_0003 {
                return (at + 8 + size <= bytes.len()).then_some((at + 8, size));
            }
            // A container is walked into however far the head reaches.
            if id & 0x8000_0000 != 0 {
                let inner_end = (at + 8 + size).min(end);
                if let Some(found) = find(bytes, at + 8, inner_end, depth + 1) {
                    return Some(found);
                }
            }
            at = at.checked_add(8 + size)?;
        }
        None
    }
    let (at, size) = find(bytes, 0, bytes.len(), 0)?;
    let entries = (0..size / 24)
        .filter_map(|i| {
            let row = at + 24 * i;
            Some(Entry {
                hash: u32_at(bytes, row)?,
                offset: u32_at(bytes, row + 4)? as usize,
                packed: u32_at(bytes, row + 8)? as usize,
                unpacked: u32_at(bytes, row + 12)? as usize,
            })
        })
        .collect::<Vec<_>>();
    (!entries.is_empty()).then_some(entries)
}

impl Pack {
    /// The pack in `bytes`.
    pub fn parse(bytes: Vec<u8>) -> Option<Pack> {
        let entries = entry_table(&bytes)?;
        Some(Pack { bytes, entries })
    }

    pub fn entry(&self, hash: u32) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.hash == hash)
    }

    /// The texture `hash` names, unpacked and expanded.
    pub fn texture(&self, hash: u32) -> Option<Texture> {
        let entry = self.entry(hash)?;
        let block = self.bytes.get(entry.offset..entry.offset + entry.packed)?;
        Texture::from_block(&unpack(block)?)
    }
}

/// A pack on the card, its table read and each texture's block read when
/// it is asked for: a car's vinyls are 15 to 17 MB, of which a skin wants
/// eight blocks of about 25 KB.
pub struct PackFile {
    file: std::fs::File,
    pub entries: Vec<Entry>,
}

impl PackFile {
    /// The pack at `path`: its head read until the table is whole.
    pub fn open(path: &std::path::Path) -> Option<PackFile> {
        use std::io::Read;
        let mut file = std::fs::File::open(path).ok()?;
        let mut head = Vec::new();
        let mut chunk = vec![0u8; 64 * 1024];
        loop {
            let read = file.read(&mut chunk).ok()?;
            head.extend_from_slice(&chunk[..read]);
            if let Some(entries) = entry_table(&head) {
                return Some(PackFile { file, entries });
            }
            if read == 0 || head.len() > 4 * 1024 * 1024 {
                return None;
            }
        }
    }

    pub fn entry(&self, hash: u32) -> Option<Entry> {
        self.entries
            .iter()
            .copied()
            .find(|entry| entry.hash == hash)
    }

    /// The texture `hash` names, its block read, unpacked and expanded.
    pub fn texture(&mut self, hash: u32) -> Option<Texture> {
        use std::io::{Read, Seek, SeekFrom};
        let entry = self.entry(hash)?;
        let mut block = vec![0u8; entry.packed];
        self.file.seek(SeekFrom::Start(entry.offset as u64)).ok()?;
        self.file.read_exact(&mut block).ok()?;
        Texture::from_block(&unpack(&block)?)
    }
}

/// A texture's level 0 as A8R8G8B8 words (`0xAARRGGBB`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Texture {
    pub width: usize,
    pub height: usize,
    pub texels: Vec<u32>,
}

impl Texture {
    /// An unpacked block: its record at the end less `0x9C`, the format in
    /// the platform record at the end less `0x20` (`0x494C10`); a paletted
    /// image through its palette (`0x5CE170`), a 32-bit one as it is.
    pub fn from_block(block: &[u8]) -> Option<Texture> {
        let info = block.len().checked_sub(0x9C)?;
        let width = usize::from(u16_at(block, info + 0x44)?);
        let height = usize::from(u16_at(block, info + 0x46)?);
        let format = u32_at(block, block.len() - 0x20 + 0x14)?;
        let count = width * height;
        let texels = match format {
            0x29 => {
                let image_offset = u32_at(block, info + 0x30)? as usize;
                let palette_offset = u32_at(block, info + 0x34)? as usize;
                let palette_at = palette_offset.checked_sub(image_offset)?;
                let palette: Vec<u32> = (0..256)
                    .map(|k| u32_at(block, palette_at + 4 * k))
                    .collect::<Option<_>>()?;
                block
                    .get(..count)?
                    .iter()
                    .map(|&index| palette[usize::from(index)])
                    .collect()
            }
            0x15 => (0..count)
                .map(|i| u32_at(block, 4 * i))
                .collect::<Option<Vec<u32>>>()?,
            _ => return None,
        };
        Some(Texture {
            width,
            height,
            texels,
        })
    }
}

// ---------------------------------------------------------------------------
// The skin
// ---------------------------------------------------------------------------

/// The skin's side, texels.
pub const SKIN_SIZE: usize = 512;

/// The seven component swatches' marks in the template (`0x611F94`), each
/// with the car slot whose paint fills it (`0x61D790`): engine, spoiler,
/// brake, exhaust, audio, roof, mirror.
pub const SWATCHES: [(u32, u16); 7] = [
    (0xBFFF_0000, 68),
    (0xBF00_FF00, 69),
    (0xBF00_00FF, 70),
    (0xBFFF_00FF, 71),
    (0xBF00_FFFF, 72),
    (0xBFFF_FF00, 75),
    (0xBFFF_FFFF, 76),
];

/// Each swatch's sixteen texels: a 4 x 4 block on the bottom rows, y 508 to
/// 511, the engine's at x 508 and each next 4 to its left (VINYLS.md 3.5:
/// the same in all six templates, so held here rather than scanned).
pub fn swatch_texels(which: usize) -> [usize; 16] {
    let x0 = 508 - 4 * which;
    std::array::from_fn(|k| (508 + k / 4) * SKIN_SIZE + x0 + k % 4)
}

/// The texels of each swatch in a template, in texel order.
pub fn swatches(template: &[u32]) -> [Vec<usize>; 7] {
    let mut out: [Vec<usize>; 7] = Default::default();
    for (index, texel) in template.iter().enumerate() {
        if let Some(which) = SWATCHES.iter().position(|(mark, _)| mark == texel) {
            out[which].push(index);
        }
    }
    out
}

/// A paint as the recipe carries it, `(R, G, B, GLOSS)`, as an A8R8G8B8
/// texel (`0x61D790`'s word through `0x5BE040`).
pub fn texel_of(colour: [u8; 4]) -> u32 {
    (u32::from(colour[3]) << 24)
        | (u32::from(colour[0]) << 16)
        | (u32::from(colour[1]) << 8)
        | u32::from(colour[2])
}

/// `1/255` as the executable holds it (`0x784548`).
const INV255: f32 = f32::from_bits(0x3B80_8081);
/// `1/128` (`0x787AF0`).
const INV128: f32 = 0.007_812_5;

/// `0x611B00`: each colour whose weight is over 1/255 adds its channels
/// times the weight, each product rounded to single precision and
/// truncated; the sums held at 255; alpha summed, or with `largest_alpha`
/// the largest.
fn mix(colours: &[u32], weights: &[f32], largest_alpha: bool) -> u32 {
    let (mut r, mut g, mut b, mut a) = (0u32, 0u32, 0u32, 0u32);
    for (&colour, &weight) in colours.iter().zip(weights) {
        if !(weight > INV255) {
            continue;
        }
        let part = |shift: u32| (((colour >> shift) & 0xFF) as f32 * weight) as u32;
        r += part(16);
        g += part(8);
        b += part(0);
        let alpha = part(24);
        if largest_alpha {
            a = a.max(alpha & 0xFF);
        } else {
            a += alpha;
        }
    }
    (a.min(255) << 24) | (r.min(255) << 16) | (g.min(255) << 8) | b.min(255)
}

/// One vinyl layer: its texture and mask, and with `REMAP` its three
/// colours (a slot left empty is pure red, green or blue, alpha 0).
pub struct Layer<'a> {
    pub vinyl: &'a Texture,
    pub mask: &'a Texture,
    pub remap: Option<[Option<[u8; 4]>; 3]>,
}

/// The skin (`0x611F10`): `base` everywhere, each layer through its mask
/// bottom first, then the swatches in their components' colours (`None`,
/// the base's). A layer whose textures are not 512 square is skipped.
pub fn compose(base: [u8; 4], components: &[Option<[u8; 4]>; 7], layers: &[Layer]) -> Vec<u32> {
    let count = SKIN_SIZE * SKIN_SIZE;
    let base_texel = texel_of(base);
    let mut skin = vec![base_texel; count];
    for layer in layers {
        if layer.vinyl.texels.len() != count || layer.mask.texels.len() != count {
            continue;
        }
        let colours = layer.remap.map(|slots| {
            let mut out = [0u32; 3];
            for (n, slot) in slots.iter().enumerate() {
                out[n] = match slot {
                    Some(colour) => texel_of(*colour),
                    // `0xFF << 8n` as the recipe's ABGR word, swapped.
                    None => [0x00FF_0000, 0x0000_FF00, 0x0000_00FF][n],
                };
            }
            out
        });
        for (texel, (&vinyl, &mask)) in skin
            .iter_mut()
            .zip(layer.vinyl.texels.iter().zip(&layer.mask.texels))
        {
            let m = (mask >> 8) & 0xFF;
            if m == 0 {
                continue;
            }
            let mut v = vinyl;
            if let Some(colours) = colours.as_ref() {
                let weights = [
                    ((v >> 16) & 0xFF) as f32 * INV255,
                    ((v >> 8) & 0xFF) as f32 * INV255,
                    (v & 0xFF) as f32 * INV255,
                ];
                v = mix(colours, &weights, true);
            }
            *texel = if m >= 0x80 {
                v
            } else {
                let t = m as f32 * INV128;
                mix(&[v, *texel], &[t, 1.0 - t], false)
            };
        }
    }
    for (which, colour) in components.iter().enumerate() {
        let texel = colour.map_or(base_texel, texel_of);
        for index in swatch_texels(which) {
            skin[index] = texel;
        }
    }
    skin
}

/// `0x611A30`: each byte of `a` times the same byte of `b` over 255, the
/// alpha too, in the x87's order (`b x (1/255)`, then `x a`), truncated.
fn modulate(a: u32, b: u32) -> u32 {
    let mut out = 0u32;
    for shift in [0u32, 8, 16, 24] {
        let x = ((b >> shift) & 0xFF) as f32 * INV255 * ((a >> shift) & 0xFF) as f32;
        out |= ((x as u32) & 0xFF) << shift;
    }
    out
}

/// `0x612EE0`: a rim's `_WHEEL` or a spinner's texture painted through its
/// mask into the car's `DUMMY_WHEEL` or `DUMMY_SPINNER`
/// (`tools/research-decals-paint/READS.md` 1). Where the mask's low byte (its
/// blue) is 0 the texel stays; elsewhere, at `t` = that byte over 255, it
/// mixes with the texel times `colour` (`0x611A30`) at `[1 - t, t]`
/// (`0x611B00`, a weight counting only over 1/255), keeping its alpha.
/// `colour` is `0xAARRGGBB`, the paint's RGB and GLOSS, or white unpainted.
/// `None` when the sizes differ, which the original leaves uncomposed.
pub fn paint_through_mask(source: &[u32], mask: &[u32], colour: u32) -> Option<Vec<u32>> {
    if source.len() != mask.len() || source.is_empty() {
        return None;
    }
    Some(
        source
            .iter()
            .zip(mask)
            .map(|(&texel, &mask)| {
                let m = mask & 0xFF;
                if m == 0 {
                    return texel;
                }
                let t = m as f32 * INV255;
                let painted = modulate(texel, colour);
                let mixed = mix(&[texel, painted], &[1.0 - t, t], false);
                (mixed & 0x00FF_FFFF) | (texel & 0xFF00_0000)
            })
            .collect(),
    )
}

/// RGBA bytes as `0xAARRGGBB` texels, [`rgba_bytes`]' inverse.
pub fn texels_of(rgba: &[u8]) -> Vec<u32> {
    rgba.chunks_exact(4)
        .map(|p| {
            (u32::from(p[3]) << 24)
                | (u32::from(p[0]) << 16)
                | (u32::from(p[1]) << 8)
                | u32::from(p[2])
        })
        .collect()
}

/// The skin as RGBA bytes, for an upload.
pub fn rgba_bytes(skin: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(skin.len() * 4);
    for &texel in skin {
        out.extend_from_slice(&[
            (texel >> 16) as u8,
            (texel >> 8) as u8,
            texel as u8,
            (texel >> 24) as u8,
        ]);
    }
    out
}

// ---------------------------------------------------------------------------
// The catalogue
// ---------------------------------------------------------------------------

/// The parts database's vinyls (`vinylparts.py`), and the car slots their
/// four layers take (64 to 67).
pub const VINYL_SLOT: u8 = 50;
pub const COLOUR_SLOT: u8 = 49;
pub const LAYER_SLOTS: [u16; 4] = [64, 65, 66, 67];

/// Each layer's three colour slots (`0x61D790`: car slots 77 to 92, four a
/// layer, the fourth unused).
pub fn colour_slots(layer: usize) -> [u16; 3] {
    let first = 77 + 4 * layer as u16;
    [first, first + 1, first + 2]
}

/// The Graphics shop's vinyl categories in `0x546030`'s order: the category
/// (a part's tier byte's low five bits), its icon in `FrontB.lzc` and its
/// label. Category 28, the loose ones, is never listed.
pub const CATEGORIES: [(u8, &str, &str); 28] = [
    (1, "VINYL_GROUP_TEAR_SET", "VINYL_CATEGORY_TEARSET"),
    (0, "VINYL_GROUP_TEAR", "VINYL_CATEGORY_TEAR"),
    (3, "VINYL_GROUP_STRIPES_SET", "VINYL_CATEGORY_STRIPESET"),
    (2, "VINYL_GROUP_STRIPES", "VINYL_CATEGORY_STRIPE"),
    (5, "VINYL_GROUP_SPLASH_SET", "VINYL_CATEGORY_SPLASHSET"),
    (4, "VINYL_GROUP_SPLASH", "VINYL_CATEGORY_SPLASH"),
    (7, "VINYL_GROUP_MODERN_SET", "VINYL_CATEGORY_MODERNSET"),
    (6, "VINYL_GROUP_MODERN", "VINYL_CATEGORY_MODERN"),
    (9, "VINYL_GROUP_FLAMES_SET", "VINYL_CATEGORY_FLAMESET"),
    (8, "VINYL_GROUP_FLAMES", "VINYL_CATEGORY_FLAMES"),
    (
        11,
        "VINYL_GROUP_LIGHTNING_SET",
        "VINYL_CATEGORY_LIGHTNINGSET",
    ),
    (10, "VINYL_GROUP_LIGHTNING", "VINYL_CATEGORY_LIGHTNING"),
    (13, "VINYL_GROUP_RACING_SET", "VINYL_CATEGORY_RACINGSET"),
    (12, "VINYL_GROUP_RACING", "VINYL_CATEGORY_RACING"),
    (15, "VINYL_GROUP_FLAG_SET", "VINYL_CATEGORY_FLAGSET"),
    (14, "VINYL_GROUP_FLAG", "VINYL_CATEGORY_FLAG"),
    (17, "VINYL_GROUP_TRIBAL_SET", "VINYL_CATEGORY_TRIBALSET"),
    (16, "VINYL_GROUP_TRIBAL", "VINYL_CATEGORY_TRIBAL"),
    (19, "VINYL_GROUP_WILD_SET", "VINYL_CATEGORY_WILDSET"),
    (18, "VINYL_GROUP_WILD", "VINYL_CATEGORY_WILD"),
    (20, "VINYL_GROUP_HOOD", "VINYL_CATEGORY_HOODS"),
    (21, "VINYL_GROUP_AFTER_MARKET", "VINYL_CATEGORY_AFTERMARKET"),
    (23, "VINYL_GROUP_BODY", "VINYL_CATEGORY_BODY"),
    (24, "VINYL_GROUP_UNIQUE", "VINYL_CATEGORY_UNIQUE"),
    (25, "VINYL_GROUP_TOP_LAYER", "VINYL_CATEGORY_TOP_LAYER"),
    (26, "VINYL_GROUP_ART_FACTORY", "VINYL_CATEGORY_ARTFACTORY"),
    (27, "VINYL_GROUP_CONTEST", "VINYL_CATEGORY_CONTEST"),
    (
        22,
        "VINYL_GROUP_MANUFACTURER",
        "VINYL_CATEGORY_MANUFACTURER",
    ),
];

/// A category's shop item (`0x501D70`, `vinylprices.py`); none for 28.
pub fn shop_item(category: u8) -> Option<u32> {
    const ITEMS: [u32; 28] = [
        0x29, 0x2A, 0x2B, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, 0x36, 0x38,
        0x39, 0x3A, 0x3B, 0x41, 0x42, 0x43, 0x3C, 0x3D, 0x40, 0x3E, 0x37, 0x3F, 0x44,
    ];
    ITEMS.get(usize::from(category)).copied()
}

/// One vinyl part.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vinyl {
    pub hash: u32,
    /// The database's display name (`1A`, `OCTO`).
    pub name: String,
    /// Its label's hash (`LANGUAGEHASH`), where it has one.
    pub label: Option<u32>,
    /// 1 to 3, 4 unique.
    pub level: u8,
    /// The tier byte's low five bits.
    pub category: u8,
    /// `TEXTURE`: the texture's name after the car's base model's and `_`
    /// (`0x61D620`).
    pub texture: String,
    /// `REMAP`: its red, green and blue weigh the layer's colours.
    pub remap: bool,
    /// `NUMREMAPCOLOURS`: how many of the layer's colours it asks for.
    pub colours: u8,
    /// `NUMCOLOURS` 0x40: a unique, which takes all four layers
    /// (`0x547540`).
    pub unique: bool,
}

impl Vinyl {
    /// Its texture's hash in the car's pack: `<base model>_<TEXTURE>`.
    pub fn texture_hash(&self, base_model: &str) -> u32 {
        crate::car_parts_db::bstring_hash(&format!("{base_model}_{}", self.texture))
    }

    /// Its mask's: the texture's name and `_MASK` (`0x43DB80`).
    pub fn mask_hash(&self, base_model: &str) -> u32 {
        crate::car_rims::continue_hash(self.texture_hash(base_model), "_MASK")
    }

    /// Its price: the category's item at its level, a unique free
    /// (`0x514280`).
    pub fn price(&self, prices: &crate::shop_prices::Prices) -> u32 {
        shop_item(self.category).map_or(0, |item| prices.price(item, self.level))
    }
}

/// One of the vinyls' colours (database slot 49), `(R, G, B, GLOSS)`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Colour {
    pub hash: u32,
    pub name: String,
    pub rgbg: [u8; 4],
    pub level: u8,
}

/// Every vinyl and colour.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Catalogue {
    pub vinyls: Vec<Vinyl>,
    pub colours: Vec<Colour>,
}

impl Catalogue {
    pub fn parse(db: &crate::car_parts_db::PartsDatabase) -> Catalogue {
        use crate::car_parts_db::{attr, bstring_hash};
        let key = |name: &str| bstring_hash(name);
        let byte = |value: Option<u32>| value.unwrap_or(0).min(255) as u8;
        let vinyls = db
            .in_slot(VINYL_SLOT)
            .filter_map(|part| {
                let texture = db.piece(db.attribute(part, key("TEXTURE"))?)?.to_string();
                Some(Vinyl {
                    hash: part.hash,
                    name: db.name(part).to_string(),
                    label: db.attribute(part, attr::LANGUAGEHASH),
                    level: part.level(),
                    category: part.tier & 0x1F,
                    texture,
                    remap: db.attribute(part, key("REMAP")).unwrap_or(0) != 0,
                    colours: byte(db.attribute(part, key("NUMREMAPCOLOURS"))).min(3),
                    unique: db.attribute(part, key("NUMCOLOURS")) == Some(0x40),
                })
            })
            .collect();
        let colours = db
            .in_slot(COLOUR_SLOT)
            .map(|part| Colour {
                hash: part.hash,
                name: db.name(part).to_string(),
                rgbg: [
                    byte(db.attribute(part, attr::RED)),
                    byte(db.attribute(part, attr::GREEN)),
                    byte(db.attribute(part, attr::BLUE)),
                    byte(db.attribute(part, attr::GLOSS)),
                ],
                level: part.level(),
            })
            .collect();
        Catalogue { vinyls, colours }
    }

    /// A category's vinyls a car's pack holds, in the database's order
    /// (`0x545920`'s gathering; `has` answers for a texture hash).
    pub fn in_category(&self, category: u8, has: &dyn Fn(&Vinyl) -> bool) -> Vec<&Vinyl> {
        self.vinyls
            .iter()
            .filter(|vinyl| vinyl.category == category && has(vinyl))
            .collect()
    }

    pub fn find(&self, hash: u32) -> Option<&Vinyl> {
        self.vinyls.iter().find(|vinyl| vinyl.hash == hash)
    }

    pub fn colour(&self, hash: u32) -> Option<&Colour> {
        self.colours.iter().find(|colour| colour.hash == hash)
    }
}

/// The colours a layer wears where its slot is empty: the default
/// customisation's (`0x637040`; SHOPS2.md 6.1), `VINYL_L1_COLOR09`,
/// `_COLOR02` and `VINYL_L2_COLOR11`.
pub fn default_colours() -> [u32; 3] {
    use crate::car_parts_db::bstring_hash;
    [
        bstring_hash("VINYL_L1_COLOR09"),
        bstring_hash("VINYL_L1_COLOR02"),
        bstring_hash("VINYL_L2_COLOR11"),
    ]
}

/// The colour an empty colour slot stands for ([`default_colours`]), by its
/// car slot; `None` for any other slot.
pub fn stock_colour(slot: u16) -> Option<u32> {
    (0..LAYER_SLOTS.len()).find_map(|layer| {
        let n = colour_slots(layer).iter().position(|&each| each == slot)?;
        Some(default_colours()[n])
    })
}

/// A setup's fitted layers, bottom first, as `CarSource::set_vinyls` takes
/// them: each layer slot's vinyl with its three colour slots' parts, an
/// empty one the default's, given what `part` says each car slot holds.
pub fn layers_of(part: &dyn Fn(u16) -> Option<u32>) -> Vec<(u32, [Option<u32>; 3])> {
    let defaults = default_colours();
    LAYER_SLOTS
        .iter()
        .enumerate()
        .filter_map(|(layer, &slot)| {
            let vinyl = part(slot)?;
            let slots = colour_slots(layer);
            let colours = std::array::from_fn(|n| part(slots[n]).or(Some(defaults[n])));
            Some((vinyl, colours))
        })
        .collect()
}

/// The layers a unique vinyl leaves: it takes all four, the others cleared
/// (`0x5477F0`). `layer` is where it goes; the car slots to clear.
pub fn cleared_by_unique(layer: usize) -> Vec<u16> {
    LAYER_SLOTS
        .iter()
        .enumerate()
        .filter(|(at, _)| *at != layer)
        .map(|(_, &slot)| slot)
        .collect()
}

/// A car's base model name, its record's `+0x20` (`0x61D620`).
pub fn base_model(globalb: &[u8], car: &str) -> Option<String> {
    let record = crate::car_suspension::find_record(globalb, car)?;
    let raw = globalb.get(record + 0x20..record + 0x40)?;
    let end = raw.iter().position(|&c| c == 0).unwrap_or(raw.len());
    Some(String::from_utf8_lossy(&raw[..end]).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::car_parts_db::bstring_hash;

    /// `0x612EE0`: unmasked texels stay, a full mask paints the texel
    /// exactly, white leaves a full mask's texel as it was, a mask of 1 only
    /// darkens (its weight is not over 1/255), and the alpha is the
    /// texel's.
    #[test]
    fn a_rim_is_painted_through_its_mask() {
        let texel = 0x80C8_6432u32;
        let red = 0x80FF_0000u32;
        let painted =
            super::paint_through_mask(&[texel, texel, texel, texel], &[0, 0xFF, 0x01, 0x80], red)
                .expect("same sizes");
        assert_eq!(painted[0], texel);
        // (200, 100, 50) times (255, 0, 0) over 255: (200, 0, 0).
        assert_eq!(painted[1], 0x80C8_0000);
        // 254/255 of (200, 100, 50), truncated.
        assert_eq!(painted[2], 0x80C7_6331);
        let white = super::paint_through_mask(&[texel], &[0xFF], 0xFFFF_FFFF).expect("sizes");
        assert_eq!(white[0], texel);
        assert_eq!(painted[3] >> 24, 0x80);
        assert!(super::paint_through_mask(&[texel], &[], red).is_none());
    }

    const VINYLS: &str = "../nfsu2/CARS/240SX/VINYLS.BIN";
    const CAR_TEXTURES: &str = "../nfsu2/CARS/TEXTURES.BIN";

    fn crc_of(texels: &[u32]) -> u32 {
        let bytes: Vec<u8> = texels.iter().flat_map(|t| t.to_le_bytes()).collect();
        crate::crc32::checksum(&bytes)
    }

    /// Every block of the 240SX's pack unpacks to its entry's size, the
    /// three JDLZ among them; three vinyls and a JDLZ against the research's
    /// `comp.py` and `vinyltex.py` (CRC-32 of the bytes, and of the texels).
    #[test]
    fn the_240sx_vinyls_unpack_as_the_executable_unpacks_them() {
        let Ok(bytes) = std::fs::read(VINYLS) else {
            return;
        };
        let pack = Pack::parse(bytes).expect("the pack");
        assert!(pack.entries.len() > 1000, "{}", pack.entries.len());
        for (name, unpacked, texels) in [
            ("240SX_TEAR_038", 0x6881_B67A, 0x7A12_D961),
            ("240SX_TEAR_038_MASK", 0x6A02_B600, 0x7E10_FBBE),
            ("240SX_UNIQUE_1_OCTO", 0x4114_FD7F, 0x7D65_CC93),
        ] {
            let entry = *pack.entry(bstring_hash(name)).expect(name);
            let block = &pack.bytes[entry.offset..entry.offset + entry.packed];
            let out = unpack(block).expect(name);
            assert_eq!(out.len(), 350_748, "{name}");
            assert_eq!(crate::crc32::checksum(&out), unpacked, "{name}");
            let texture = pack.texture(entry.hash).expect(name);
            assert_eq!((texture.width, texture.height), (512, 512));
            assert_eq!(crc_of(&texture.texels), texels, "{name}");
        }
        let jdlz_entry = *pack.entry(0x49A7_A162).expect("a JDLZ entry");
        let block = &pack.bytes[jdlz_entry.offset..jdlz_entry.offset + jdlz_entry.packed];
        assert_eq!(&block[..4], b"JDLZ");
        let out = unpack(block).expect("JDLZ");
        assert_eq!(crate::crc32::checksum(&out), 0x1374_8800);
    }

    /// The template `DUMMY_SKIN1` (JDLZ, 32-bit) and its seven swatches of
    /// sixteen texels each, the engine's from (508, 508); and the skin of
    /// `skin.py`'s three cases to the bit: stock, `TEAR_038` remapped with
    /// three colours, and the unique `OCTO` as it is.
    #[test]
    fn the_skin_composes_as_the_executable_composes_it() {
        let (Ok(textures), Ok(vinyls)) = (std::fs::read(CAR_TEXTURES), std::fs::read(VINYLS))
        else {
            return;
        };
        let templates = Pack::parse(textures).expect("the car textures");
        let template = templates
            .texture(bstring_hash("DUMMY_SKIN1"))
            .expect("DUMMY_SKIN1");
        assert_eq!(crc_of(&template.texels), 0x938B_6409);
        let places = swatches(&template.texels);
        for (which, place) in places.iter().enumerate() {
            assert_eq!(place.as_slice(), swatch_texels(which).as_slice());
        }
        assert_eq!(places[0][0], 508 * 512 + 508);
        let pack = Pack::parse(vinyls).expect("the pack");
        let base = [116, 114, 112, 128];
        let none = [None; 7];
        let stock = compose(base, &none, &[]);
        assert_eq!(stock[0], 0x8074_7270);
        assert_eq!(crc_of(&stock), 0x4F5B_2C0C);
        let tear = pack.texture(bstring_hash("240SX_TEAR_038")).unwrap();
        let tear_mask = pack.texture(bstring_hash("240SX_TEAR_038_MASK")).unwrap();
        let remapped = compose(
            base,
            &none,
            &[Layer {
                vinyl: &tear,
                mask: &tear_mask,
                remap: Some([
                    Some([160, 15, 15, 100]),
                    Some([232, 235, 3, 100]),
                    Some([25, 51, 97, 100]),
                ]),
            }],
        );
        assert_eq!(crc_of(&remapped), 0xD881_3436);
        let octo = pack.texture(bstring_hash("240SX_UNIQUE_1_OCTO")).unwrap();
        let octo_mask = pack
            .texture(bstring_hash("240SX_UNIQUE_1_OCTO_MASK"))
            .unwrap();
        let unique = compose(
            base,
            &none,
            &[Layer {
                vinyl: &octo,
                mask: &octo_mask,
                remap: None,
            }],
        );
        assert_eq!(crc_of(&unique), 0xB1F3_9067);
    }
}

#[cfg(test)]
mod catalogue_tests {
    use super::*;
    use crate::car_parts_db::{bstring_hash, PartsDatabase};

    /// The 240SX's vinyls against `vinylparts.py` and `vinylcats.py`: the part
    /// `1A` draws `240SX_TEAR_002A` with its mask, remapped with one colour;
    /// every listed category's count, the uniques; the colours; the prices.
    #[test]
    fn the_catalogue_is_the_databases() {
        let (Ok(globalb), Ok(pack)) = (
            std::fs::read("../nfsu2/GLOBAL/GLOBALB.BUN"),
            std::fs::read("../nfsu2/CARS/240SX/VINYLS.BIN"),
        ) else {
            return;
        };
        let db = PartsDatabase::parse(&globalb).expect("parts");
        let catalogue = Catalogue::parse(&db);
        let base = base_model(&globalb, "240SX").expect("the record");
        assert_eq!(base, "240SX");
        let first = catalogue.find(0x342B_915D).expect("1A");
        assert_eq!(
            (
                first.name.as_str(),
                first.texture.as_str(),
                first.level,
                first.category
            ),
            ("1A", "TEAR_002A", 1, 0)
        );
        assert!(first.remap && first.colours == 1 && !first.unique);
        assert_eq!(first.texture_hash(&base), 0x3183_593D);
        assert_eq!(first.mask_hash(&base), 0xCBB0_17E8);
        let file = PackFile::open(std::path::Path::new("../nfsu2/CARS/240SX/VINYLS.BIN"))
            .expect("the pack by its head");
        let pack = Pack::parse(pack).expect("the pack");
        assert_eq!(file.entries, pack.entries);
        let has = |vinyl: &Vinyl| {
            pack.entry(vinyl.texture_hash(&base)).is_some()
                && pack.entry(vinyl.mask_hash(&base)).is_some()
        };
        let counts: Vec<usize> = CATEGORIES
            .iter()
            .map(|&(category, _, _)| catalogue.in_category(category, &has).len())
            .collect();
        assert_eq!(
            counts,
            vec![
                14, 60, 31, 61, 13, 61, 23, 60, 23, 58, 16, 63, 7, 20, 18, 26, 20, 60, 17, 63, 35,
                35, 15, 15, 22, 27, 20, 5
            ]
        );
        let uniques = catalogue.vinyls.iter().filter(|vinyl| vinyl.unique).count();
        assert!(uniques > 0);
        let octo = catalogue
            .vinyls
            .iter()
            .find(|vinyl| vinyl.texture == "UNIQUE_1_OCTO")
            .expect("OCTO");
        assert!(octo.unique && !octo.remap);
        let colour = catalogue
            .colour(bstring_hash("VINYL_L1_COLOR03"))
            .expect("a colour");
        assert_eq!(colour.rgbg, [160, 15, 15, 100]);
        let prices = crate::shop_prices::Prices::parse(&globalb).expect("prices");
        println!(
            "{} vinyls, {} colours, {uniques} unique; 1A costs {}, OCTO {}",
            catalogue.vinyls.len(),
            catalogue.colours.len(),
            first.price(&prices),
            octo.price(&prices)
        );
        assert!(first.price(&prices) > 0);
    }
}

#[cfg(test)]
mod setup_tests {
    use super::*;

    /// Layers bottom first from the car's slots, an empty colour slot the
    /// default customisation's; a unique clears the other three.
    #[test]
    fn a_setup_lists_its_layers_bottom_first() {
        let defaults = default_colours();
        let part = |slot: u16| match slot {
            64 => Some(0xAAAA),
            66 => Some(0xBBBB),
            // Layer 2's first colour chosen, the others empty.
            85 => Some(0x1234),
            _ => None,
        };
        let layers = layers_of(&part);
        assert_eq!(
            layers,
            vec![
                (0xAAAA, defaults.map(Some)),
                (0xBBBB, [Some(0x1234), Some(defaults[1]), Some(defaults[2])]),
            ]
        );
        assert_eq!(colour_slots(0), [77, 78, 79]);
        assert_eq!(colour_slots(3), [89, 90, 91]);
        assert_eq!(cleared_by_unique(1), vec![64, 66, 67]);
        assert_eq!(stock_colour(77), Some(default_colours()[0]));
        assert_eq!(stock_colour(91), Some(default_colours()[2]));
        assert_eq!(stock_colour(92), None);
        assert_eq!(stock_colour(64), None);
    }
}
